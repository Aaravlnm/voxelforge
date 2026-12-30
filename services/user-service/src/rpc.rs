use crate::auth::{create_jwt, hash_password, verify_password}; // Import from auth module
use crate::models::{
    DbUser, DbCurrencyItem, DbUnclaimedReward,
    DbCardDefinition, DbInventorySlot
};
use sqlx::{PgPool, Postgres, Executor};
use std::sync::Arc;
use argon2::Argon2;
use sqlx::types::Uuid;
use tonic::{Request, Response, Status};
use proto::grid::grid_service_client::GridServiceClient;
use proto::grid::{GetSafeSpawnPositionRequest, GetWorldClockRequest};
use proto::common::{Position, WorldTime};
use tonic::transport::Channel;

// Import proto messages (keep necessary ones)
use proto::user::user_service_server::UserService;
use proto::user::{
    AuthResponse, BuyCardRequest, BuyCardResponse, CardDefinition,
    ClaimRewardsRequest, ClaimRewardsResponse, CurrencyItem, GetCardDefinitionsRequest,
    GetCardDefinitionsResponse, GetUserRequest, GetUserResponse, LoginRequest, RegisterRequest,
    UnclaimedReward, UpdateUserPositionRequest, UpdateUserPositionResponse, UseCardRequest,
    UseCardResponse, User, GetUserPositionRequest, GetInitialGameStateRequest,
    GetInitialGameStateResponse, InventorySlot, MoveItemRequest, MoveItemResponse
};
use tracing::{error, info};
use tracing::log::warn;

#[derive(Clone)]
pub struct MyUserService {
    pub(crate) db_pool: PgPool,
    pub(crate) argon_context: Arc<Argon2<'static>>,
    pub grid_service_client: GridServiceClient<Channel>
}

fn get_fallback_spawn() -> Position {
    warn!("Falling back to default (0,0,0) spawn.");
    Position { x: 0, y: 0, z: 0 }
}

// --- Helper function for MoveInventoryItem ---
async fn get_slot_internal<'a, E>(
    exec: E,
    user_id: Uuid,
    slot_index: i32,
) -> Result<Option<DbInventorySlot>, sqlx::Error>
where
    E: Executor<'a, Database = Postgres>,
 {
    sqlx::query_as::<_, DbInventorySlot>(
        r#"
        SELECT slot_index, card_type_id, quantity
        FROM player_inventory_slots
        WHERE user_id = $1 AND slot_index = $2
        FOR UPDATE
    "#
    )
        .bind(user_id)
        .bind(slot_index)
        .fetch_optional(exec)
        .await
}

#[tonic::async_trait]
impl UserService for MyUserService {
    /// --- Register RPC ---
    async fn register(
        &self,
        request: Request<RegisterRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let req = request.into_inner();
        info!("Registering new user: {}", req.username);

        let hashed_password = hash_password(self.argon_context.clone(), req.password).await?;

        let mut grid_client = self.grid_service_client.clone();
        let safe_spawn_pos = match grid_client
            .get_safe_spawn_position(GetSafeSpawnPositionRequest {
                logical_x: 0,
                logical_z: 0,
            })
            .await
        {
            Ok(response) => response.into_inner(),
            Err(e) => {
                error!("Failed to get safe spawn from grid-service: {}", e);
                get_fallback_spawn() // Use (0,0,0)
            }
        };

        // --- Save to Database (using a Transaction) ---
        let mut tx = self
            .db_pool
            .begin()
            .await
            .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;

        let db_user = match sqlx::query_as!(
            DbUser,
            r#"
            INSERT INTO users (username, hashed_password, home_spawn_x, home_spawn_z)
            VALUES ($1, $2, $3, $4)
            RETURNING id, username, hashed_password, home_spawn_x, home_spawn_z
            "#,
            req.username.to_lowercase(),
            hashed_password,
            safe_spawn_pos.x,
            safe_spawn_pos.z
        )
            .fetch_one(&mut *tx)
            .await {
            Ok(user) => user,
            Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
                return Err(Status::already_exists("Username already taken"));
            }
            Err(e) => {
                error!("Failed to register user: {}", e);
                return Err(Status::internal("Database error"));
            }
        };

        // 2. Grant starter cards
        let user_id = db_user.id;
        sqlx::query!(
            r#"
            INSERT INTO player_currency_inventory (user_id, currency_type, amount)
            VALUES ($1, 'common', 100)
            "#,
            user_id
        )
            .execute(&mut *tx) // Use the transaction
            .await
            .map_err(|e| {
                error!("Failed to grant starter cards: {}", e);
                Status::internal("Failed to create inventory")
            })?;

        // 3. Commit the transaction
        tx.commit()
            .await
            .map_err(|e| Status::internal(format!("Failed to commit transaction: {}", e)))?;

        info!("Successfully created user and inventory");

        // --- Generate JWT ---
        let token = create_jwt(db_user.id.to_string())
            .map_err(|e| Status::internal(format!("Failed to create token: {}", e)))?;

        Ok(Response::new(AuthResponse {
            token,
            user: Some(User {
                user_id: db_user.id.to_string(),
                username: db_user.username,
                last_position: Some(Position {
                    x: db_user.home_spawn_x,
                    y: 0, // We only store x/z, y is dynamic
                    z: db_user.home_spawn_z,
                }),
            }),
            spawn_position: Some(safe_spawn_pos),
        }))
    }

    /// --- Login RPC ---
    async fn login(
        &self,
        request: Request<LoginRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let req = request.into_inner();
        info!("Login attempt for: {}", req.username);

        // --- Find User ---
        let db_user = match sqlx::query_as!(
            DbUser,
            "SELECT id, username, hashed_password, home_spawn_x, home_spawn_z FROM users WHERE username = $1",
            req.username.to_lowercase()
        )
            .fetch_optional(&self.db_pool)
            .await
            .map_err(|e| Status::internal(format!("Database error: {}", e)))?
        {
            Some(user) => user,
            None => return Err(Status::not_found("Invalid username or password")),
        };

        // Check if user has a password (they might be a Google-only user)
        let hashed_password = match db_user.hashed_password {
            Some(pass) => pass,
            None => return Err(Status::invalid_argument("Use Google to sign in")),
        };

        let password_matches = verify_password(self.argon_context.clone(), hashed_password, req.password).await?;

        if !password_matches {
            return Err(Status::unauthenticated("Invalid username or password"));
        }

        let mut grid_client = self.grid_service_client.clone();
        let spawn_pos = match grid_client
            .get_safe_spawn_position(GetSafeSpawnPositionRequest {
                // --- MODIFIED: Use the loaded user data ---
                logical_x: db_user.home_spawn_x,
                logical_z: db_user.home_spawn_z,
            })
            .await
        {
            Ok(response) => response.into_inner(),
            Err(e) => {
                error!("Failed to get safe spawn from grid-service: {}", e);
                get_fallback_spawn()
            }
        };

        // --- Generate JWT ---
        let token = create_jwt(db_user.id.to_string())
            .map_err(|e| Status::internal(format!("Failed to create token: {}", e)))?;

        Ok(Response::new(AuthResponse {
            token,
            user: Some(User {
                user_id: db_user.id.to_string(),
                username: db_user.username,
                last_position: Some(Position {
                    x: db_user.home_spawn_x,
                    y: 0, // We only store x/z, y is dynamic
                    z: db_user.home_spawn_z,
                }),
            }),
            spawn_position: Some(spawn_pos)
        }))
    }

    // This function implements the `GetUser` rpc we defined in user.proto
    async fn get_user(
        &self,
        request: Request<GetUserRequest>,
    ) -> Result<Response<GetUserResponse>, Status> {

        let user_id_str = &request.get_ref().user_id;
        info!("Attempting to fetch user: {}", user_id_str);

        // Parse the UUID
        let user_id = match sqlx::types::Uuid::parse_str(user_id_str) {
            Ok(id) => id,
            Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
        };

        // --- Real Database Query ---
        // For our spike, this query will fail (no data), but it proves the connection.
        // We use `query_as!` to map the result directly to our `DbUser` struct.
        let query_result = sqlx::query_as!(
            DbUser,
            r#"
            SELECT id, username, hashed_password, home_spawn_x, home_spawn_z
            FROM users WHERE id = $1
            "#,
            user_id
        )
            .fetch_one(&self.db_pool)
            .await;

        // Handle the query result
        match query_result {
            Ok(db_user) => {
                info!("Found user in DB: {}", db_user.username);
                let response = GetUserResponse {
                    user: Some(User {
                        user_id: db_user.id.to_string(),
                        username: db_user.username,
                        last_position: Some(Position {
                            x: db_user.home_spawn_x,
                            y: 0, // We only store x/z, y is dynamic
                            z: db_user.home_spawn_z,
                        }),
                    }),
                };
                Ok(Response::new(response))
            }
            Err(sqlx::Error::RowNotFound) => {
                info!("User {} not found", user_id);
                Err(Status::not_found(format!("User {} not found", user_id)))
            }
            Err(e) => {
                error!("Database error: {}", e);
                Err(Status::internal("Database error"))
            }
        }

        /*
        // --- MOCK RESPONSE (Use this if you want to test without a real query) ---
        info!("Successfully processed request for user: {}", user_id);
        let mock_user = User {
            user_id: user_id.to_string(),
            username: "mock_user_from_service".to_string(),
        };
        let response = GetUserResponse {
            user: Some(mock_user),
        };
        Ok(Response::new(response))
        */
    }

    // --- UseCard ---
    async fn use_card(
        &self,
        request: Request<UseCardRequest>,
    ) -> Result<Response<UseCardResponse>, Status> {
        let req = request.into_inner();
        let user_id = match sqlx::types::Uuid::parse_str(&req.user_id) {
            Ok(id) => id,
            Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
        };
        info!("UseCard attempt for user {}: slot: {}", user_id, req.slot_index);

        // This query atomically decrements the quantity *only if* it's > 0
        // and returns the new quantity.
        let update_result = sqlx::query_as!(
            DbInventorySlot,
            r#"
            UPDATE player_inventory_slots
            SET quantity = quantity - 1
            WHERE user_id = $1 AND slot_index = $2 AND quantity > 1
            RETURNING slot_index, card_type_id, quantity
            "#,
            user_id,
            req.slot_index
        )
            .fetch_optional(&self.db_pool)
            .await
            .map_err(|e| {
                error!("UseCard DB error: {}", e);
                Status::internal("Database error")
            })?;

        if let Some(slot) = update_result {
            return Ok(Response::new(UseCardResponse {
                success: true,
                error: None,
                updated_slot: Some(InventorySlot { // <-- Manual conversion
                    slot_index: slot.slot_index,
                    card_type_id: slot.card_type_id,
                    quantity: slot.quantity,
                }),
            }));
        }

        let delete_result = sqlx::query!(
            r#"
            DELETE FROM player_inventory_slots
            WHERE user_id = $1 AND slot_index = $2 AND quantity = 1
            RETURNING card_type_id, slot_index
            "#,
            user_id,
            req.slot_index
        )
            .fetch_optional(&self.db_pool)
            .await
            .map_err(|e| Status::internal(format!("DB error: {}", e)))?;

        match delete_result {
            Some(record) => {
                // Success: We used the last item
                Ok(Response::new(UseCardResponse {
                    success: true,
                    error: None,
                    updated_slot: Some(InventorySlot {
                        slot_index: record.slot_index,
                        card_type_id: record.card_type_id,
                        quantity: 0, // Return quantity 0 to signal client to clear slot
                    }),
                }))
            }
            None => {
                // Failure: Slot was empty
                Ok(Response::new(UseCardResponse {
                    success: false,
                    error: Some("Not enough cards".to_string()),
                    updated_slot: None,
                }))
            }
        }
    }

    async fn get_initial_game_state(
        &self,
        request: Request<GetInitialGameStateRequest>,
    ) -> Result<Response<GetInitialGameStateResponse>, Status> {
        let req = request.into_inner();
        let user_id = match sqlx::types::Uuid::parse_str(&req.user_id) {
            Ok(id) => id,
            Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
        };
        info!("GetInitialGameState for user: {}", user_id);

        let pool = &self.db_pool;
        let mut grid_client_for_spawn = self.grid_service_client.clone();
        let mut grid_client_for_clock = self.grid_service_client.clone();

        let db_user = sqlx::query_as!(
            DbUser,
            "SELECT id, username, hashed_password, home_spawn_x, home_spawn_z FROM users WHERE id = $1",
            user_id
        )
            .fetch_one(pool)
            .await
            .map_err(|e| Status::internal(format!("Failed to get user: {}", e)))?;

        // --- Run all data fetches in parallel ---
        let (
            spawn_result,
            clock_result,
            inventory_result,
            currency_result,
            rewards_result
        ) = tokio::join!(
            // Use the user's *actual* last position
            grid_client_for_spawn.get_safe_spawn_position(GetSafeSpawnPositionRequest {
                logical_x: db_user.home_spawn_x,
                logical_z: db_user.home_spawn_z
            }),
            grid_client_for_clock.get_world_clock(GetWorldClockRequest {}),
            sqlx::query_as!(DbInventorySlot, "SELECT slot_index, card_type_id, quantity FROM player_inventory_slots WHERE user_id = $1", user_id).fetch_all(pool),
            sqlx::query_as!(DbCurrencyItem, "SELECT currency_type, amount FROM player_currency_inventory WHERE user_id = $1 AND amount > 0", user_id).fetch_all(pool),
            sqlx::query_as!(DbUnclaimedReward, "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1", user_id).fetch_all(pool)
        );

        let spawn_position = match spawn_result {
            Ok(resp) => resp.into_inner(),
            Err(e) => {
                error!("Failed to get spawn pos: {}", e);
                get_fallback_spawn()
            }
        };

        let user = User {
            user_id: db_user.id.to_string(),
            username: db_user.username,
            last_position: Some(Position { x: db_user.home_spawn_x, y: spawn_position.y, z: db_user.home_spawn_z }),
        };

        // --- 2. Process World Time ---
        let world_time = match clock_result {
            Ok(resp) => resp.into_inner(),
            Err(e) => {
                error!("Failed to get world time: {}", e);
                WorldTime { game_day: 0, game_hour: 12, game_minute: 0 } // Failsafe time
            }
        };

        // --- 3. Process Inventory ---
        let inventory_slots = inventory_result.unwrap_or_default()
            .into_iter()
            .map(|row| InventorySlot {
                slot_index: row.slot_index,
                card_type_id: row.card_type_id,
                quantity: row.quantity,
            })
            .collect();

        // --- 4. Process Currency ---
        let currency_inventory = currency_result.unwrap_or_default()
            .into_iter()
            .map(|row| CurrencyItem { currency_type: row.currency_type, amount: row.amount })
            .collect();

        // --- 5. Process Rewards ---
        let unclaimed_rewards = rewards_result.unwrap_or_default()
            .into_iter()
            .map(|row| UnclaimedReward {
                reward_id: row.reward_id.to_string(),
                currency_type: row.currency_type,
                amount: row.amount,
                created_at: row.created_at.format(&time::format_description::well_known::Rfc3339).unwrap(),
            })
            .collect();

        Ok(Response::new(GetInitialGameStateResponse {
            user: Some(user),
            spawn_position: Some(spawn_position),
            inventory_slots,
            currency_inventory,
            unclaimed_rewards,
            world_time: Some(world_time),
        }))
    }

    // --- GetCardInventory ---
    // async fn get_card_inventory(
    //     &self,
    //     request: Request<GetCardInventoryRequest>,
    // ) -> Result<Response<GetCardInventoryResponse>, Status> {
    //     let user_id_str = &request.get_ref().user_id;
    //     info!("GetInventory for user: {}", user_id_str);
    //     let user_uuid = match sqlx::types::Uuid::parse_str(user_id_str) {
    //         Ok(id) => id,
    //         Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
    //     };
    //
    //     let items = match sqlx::query_as!(
    //         DbCardInventoryItem,
    //         "SELECT card_type_id, quantity FROM player_card_inventory WHERE user_id = $1 AND quantity > 0",
    //         user_uuid
    //     )
    //         .fetch_all(&self.db_pool)
    //         .await {
    //         Ok(items) => items,
    //         Err(e) => {
    //             error!("Failed to fetch inventory: {}", e);
    //             return Err(Status::internal("Database error"));
    //         }
    //     };
    //
    //     // Convert DB structs to Proto structs
    //     let proto_items = items
    //         .into_iter()
    //         .map(|item| CardInventoryItem {
    //             card_type_id: item.card_type_id,
    //             quantity: item.quantity,
    //         })
    //         .collect();
    //
    //     Ok(Response::new(GetCardInventoryResponse { items: proto_items }))
    // }

    async fn move_inventory_item(
        &self,
        request: Request<MoveItemRequest>,
    ) -> Result<Response<MoveItemResponse>, Status> {
        let req = request.into_inner();
        let user_id = Uuid::parse_str(&req.user_id)
            .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;

        if req.from_slot == req.to_slot {
            return Ok(Response::new(MoveItemResponse { success: false, updated_slots: vec![], error: Some("Cannot move to same slot".to_string())}));
        }

        let mut tx = self.db_pool.begin().await
            .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;

        // 1. Lock and get both slots
        let from_item = get_slot_internal(&mut *tx, user_id, req.from_slot).await.map_err(|e| Status::internal(e.to_string()))?;
        let to_item = get_slot_internal(&mut *tx, user_id, req.to_slot).await.map_err(|e| Status::internal(e.to_string()))?;

        // 2. Perform the swap/move logic
        match (from_item, to_item) {
            (Some(from), None) => {
                // --- Case 1: Move item to empty slot ---
                sqlx::query!(
                    "UPDATE player_inventory_slots SET slot_index = $1 WHERE user_id = $2 AND slot_index = $3",
                    req.to_slot, user_id, req.from_slot
                )
                    .execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;
            }
            (None, Some(to)) => {
                // --- Case 2: Move (empty) to item slot (swap) ---
                sqlx::query!(
                    "UPDATE player_inventory_slots SET slot_index = $1 WHERE user_id = $2 AND slot_index = $3",
                    req.from_slot, user_id, req.to_slot
                )
                    .execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;
            }
            (Some(from), Some(to)) => {
                if from.card_type_id == to.card_type_id {
                    // MERGE: Add `from` quantity to `to`, then delete `from`
                    let new_quantity = from.quantity + to.quantity;
                    sqlx::query!(
                        "UPDATE player_inventory_slots SET quantity = $1 WHERE user_id = $2 AND slot_index = $3",
                        new_quantity, user_id, to.slot_index
                    ).execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

                    sqlx::query!(
                        "DELETE FROM player_inventory_slots WHERE user_id = $1 AND slot_index = $2",
                        user_id, from.slot_index
                    ).execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

                } else {
                    // SWAP: Use the 3-way swap logic (this was correct)
                    sqlx::query!(
                        "UPDATE player_inventory_slots SET slot_index = -1 WHERE user_id = $1 AND slot_index = $2",
                        user_id, from.slot_index
                    ).execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

                    sqlx::query!(
                        "UPDATE player_inventory_slots SET slot_index = $1 WHERE user_id = $2 AND slot_index = $3",
                        from.slot_index, user_id, to.slot_index
                    ).execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

                    sqlx::query!(
                        "UPDATE player_inventory_slots SET slot_index = $1 WHERE user_id = $2 AND slot_index = -1",
                        to.slot_index, user_id
                    ).execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;
                }
            }
            (None, None) => {
                // --- Case 4: Move empty to empty (do nothing) ---
            }
        }

        tx.commit().await.map_err(|e| Status::internal(format!("Failed to commit swap: {}", e)))?;

        // 3. Get the final state of the two affected slots
        let final_from_slot = sqlx::query_as!(
            DbInventorySlot,
            "SELECT slot_index, card_type_id, quantity FROM player_inventory_slots WHERE user_id = $1 AND slot_index = $2",
            user_id, req.from_slot
        ).fetch_optional(&self.db_pool).await.map_err(|e| Status::internal(e.to_string()))?;

        let final_to_slot = sqlx::query_as!(
            DbInventorySlot,
            "SELECT slot_index, card_type_id, quantity FROM player_inventory_slots WHERE user_id = $1 AND slot_index = $2",
            user_id, req.to_slot
        ).fetch_optional(&self.db_pool).await.map_err(|e| Status::internal(e.to_string()))?;

        let mut updated_slots = vec![];
        if let Some(slot) = final_from_slot {
            updated_slots.push(InventorySlot { // <-- Manual conversion
                slot_index: slot.slot_index,
                card_type_id: slot.card_type_id,
                quantity: slot.quantity,
            });
        }
        if let Some(slot) = final_to_slot {
            updated_slots.push(InventorySlot { // <-- Manual conversion
                slot_index: slot.slot_index,
                card_type_id: slot.card_type_id,
                quantity: slot.quantity,
            });
        }

        Ok(Response::new(MoveItemResponse {
            success: true,
            updated_slots,
            error: None
        }))
    }

    async fn claim_rewards(
        &self,
        request: Request<ClaimRewardsRequest>,
    ) -> Result<Response<ClaimRewardsResponse>, Status> {
        let user_id_str = &request.get_ref().user_id;
        info!("ClaimRewards for user: {}", user_id_str);

        let user_uuid = Uuid::parse_str(user_id_str)
            .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;

        // Start a transaction
        let mut tx = self.db_pool.begin().await
            .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;

        // 1. Get all unclaimed rewards for the user
        let rewards = match sqlx::query_as!(
            DbUnclaimedReward,
            "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1",
            user_uuid
        )
            .fetch_all(&mut *tx) // Use transaction
            .await {
            Ok(items) => items,
            Err(e) => {
                error!("Failed to fetch rewards for claim: {}", e);
                tx.rollback().await.ok(); // Attempt to rollback
                return Err(Status::internal("Database error"));
            }
        };

        if rewards.is_empty() {
            info!("No rewards to claim for user {}", user_uuid);
            tx.rollback().await.ok(); // Nothing to do
            return Ok(Response::new(ClaimRewardsResponse { claimed_totals: vec![] }));
        }

        // 2. Add rewards to player_currency_inventory
        for reward in &rewards {
            if let Err(e) = sqlx::query!(
                r#"
                INSERT INTO player_currency_inventory (user_id, currency_type, amount)
                VALUES ($1, $2, $3)
                ON CONFLICT (user_id, currency_type) DO UPDATE
                SET amount = player_currency_inventory.amount + $3
                "#,
                user_uuid,
                reward.currency_type,
                reward.amount
            )
                .execute(&mut *tx) // Use transaction
                .await
            {
                error!("Failed to update currency inventory: {}", e);
                tx.rollback().await.ok();
                return Err(Status::internal("Failed to claim reward"));
            }
        }

        // 3. Delete from unclaimed_rewards
        if let Err(e) = sqlx::query!(
            "DELETE FROM unclaimed_rewards WHERE user_id = $1",
            user_uuid
        )
            .execute(&mut *tx) // Use transaction
            .await
        {
            error!("Failed to delete claimed rewards: {}", e);
            tx.rollback().await.ok();
            return Err(Status::internal("Failed to finalize claim"));
        }

        // 4. Commit transaction
        tx.commit().await
            .map_err(|e| Status::internal(format!("Failed to commit claim: {}", e)))?;

        info!("Successfully claimed {} rewards for user {}", rewards.len(), user_uuid);

        // 5. Aggregate and return the claimed totals
        let claimed_totals = rewards
            .into_iter()
            .map(|r| CurrencyItem {
                currency_type: r.currency_type,
                amount: r.amount,
            })
            .collect();

        Ok(Response::new(ClaimRewardsResponse { claimed_totals }))
    }

    // --- GetCardDefinitions ---
    async fn get_card_definitions(
        &self,
        _request: Request<GetCardDefinitionsRequest>,
    ) -> Result<Response<GetCardDefinitionsResponse>, Status> {
        info!("GetCardDefinitions requested");

        let definitions = match sqlx::query_as!(
            DbCardDefinition,
            "SELECT card_type_id, rarity, cost_currency_type, cost_amount FROM card_definitions"
        )
            .fetch_all(&self.db_pool)
            .await
        {
            Ok(defs) => defs,
            Err(e) => {
                error!("Failed to fetch card definitions: {}", e);
                return Err(Status::internal("Database error"));
            }
        };

        let proto_defs = definitions
            .into_iter()
            .map(|def| CardDefinition {
                card_type_id: def.card_type_id,
                rarity: def.rarity,
                cost_currency_type: def.cost_currency_type,
                cost_amount: def.cost_amount,
            })
            .collect();

        Ok(Response::new(GetCardDefinitionsResponse { definitions: proto_defs }))
    }

    // --- BuyCard ---
    async fn buy_card(
        &self,
        request: Request<BuyCardRequest>,
    ) -> Result<Response<BuyCardResponse>, Status> {
        let req = request.into_inner();
        let user_id = sqlx::types::Uuid::parse_str(&req.user_id)
            .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
        let card_type_id = req.card_type_id.clone();
        let quantity_to_buy = req.quantity;

        if quantity_to_buy <= 0 {
            return Err(Status::invalid_argument("Quantity must be positive"));
        }

        info!("BuyCard attempt by user {}: {}x {}", user_id, quantity_to_buy, card_type_id);

        // --- Use a Transaction ---
        let mut tx = self.db_pool.begin().await
            .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;

        // 1. Get card definition (cost)
        let card_def = match sqlx::query_as!(
            DbCardDefinition,
            "SELECT card_type_id, rarity, cost_currency_type, cost_amount FROM card_definitions WHERE card_type_id = $1",
            &card_type_id
        )
            .fetch_optional(&mut *tx)
            .await
        {
            Ok(Some(def)) => def,
            Ok(None) => return Err(Status::not_found("Card type not found")),
            Err(e) => {
                error!("BuyCard: Failed to fetch card def: {}", e);
                return Err(Status::internal("Database error"));
            }
        };

        // Check if buyable and get cost
        let (cost_currency, cost_per_item) = match (card_def.cost_currency_type, card_def.cost_amount) {
            (Some(cur), Some(amount)) if amount > 0 => (cur, amount),
            _ => return Err(Status::invalid_argument("Card cannot be purchased")),
        };
        let total_cost = cost_per_item * quantity_to_buy;

        // 2. Check and deduct currency
        // This query atomically checks if amount >= total_cost and deducts if true.
        let currency_update_result = sqlx::query!(
            r#"
            UPDATE player_currency_inventory
            SET amount = amount - $3
            WHERE user_id = $1 AND currency_type = $2 AND amount >= $3
            RETURNING amount
            "#,
            user_id,
            &cost_currency,
            total_cost
        )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| {
                error!("BuyCard: Failed to update currency: {}", e);
                Status::internal("Currency update failed")
            })?;

        let remaining_currency = match currency_update_result {
            Some(record) => record.amount,
            None => {
                // Update failed - not enough currency
                info!("BuyCard failed for user {}: Not enough {}", user_id, cost_currency);
                // Return success=false, but OK status
                return Ok(Response::new(BuyCardResponse {
                    success: false,
                    error: Some(format!("Not enough {} currency", cost_currency)),
                    updated_slot: None,
                    updated_currency_item: None,
                }));
            }
        };

        let existing_slot = sqlx::query_as!(
            DbInventorySlot,
            "SELECT slot_index, card_type_id, quantity FROM player_inventory_slots WHERE user_id = $1 AND card_type_id = $2 ORDER BY slot_index LIMIT 1",
            user_id, &req.card_type_id
        ).fetch_optional(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

        // 3. Add card to inventory
        // Use ON CONFLICT to add or update quantity
        let updated_slot = if let Some(slot) = existing_slot {
            // --- User has it, UPDATE quantity ---
            let new_quantity = slot.quantity + req.quantity;
            sqlx::query!(
                "UPDATE player_inventory_slots SET quantity = $1 WHERE user_id = $2 AND slot_index = $3",
                new_quantity, user_id, slot.slot_index
            )
                .execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

            Some(InventorySlot { // Using old proto for response, as per proto file
                slot_index: slot.slot_index,
                card_type_id: slot.card_type_id,
                quantity: new_quantity,
            })
        } else {
            // --- User doesn't have it, find first empty slot and INSERT ---
            // This is a simple (but not highly performant) way to find an empty slot.
            let next_slot_index = sqlx::query!(
                r#"
                SELECT COALESCE(MAX(slot_index), -1) + 1 as "next_slot"
                FROM player_inventory_slots
                WHERE user_id = $1
                "#,
                user_id
            )
                .fetch_one(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?
                .next_slot
                .unwrap_or(0); // Failsafe to slot 0

            sqlx::query!(
                "INSERT INTO player_inventory_slots (user_id, card_type_id, quantity, slot_index) VALUES ($1, $2, $3, $4)",
                user_id, &req.card_type_id, req.quantity, next_slot_index
            )
                .execute(&mut *tx).await.map_err(|e| Status::internal(e.to_string()))?;

            Some(InventorySlot {
                slot_index: next_slot_index,
                card_type_id: req.card_type_id.clone(),
                quantity: req.quantity,
            })
        };

        // 4. Commit transaction
        tx.commit().await.map_err(|e| Status::internal(format!("Failed to commit buy transaction: {}", e)))?;

        info!("BuyCard success for user {}: {}x {}", user_id, quantity_to_buy, card_type_id);

        // 5. Return success response
        Ok(Response::new(BuyCardResponse {
            success: true,
            error: None,
            updated_slot,
            updated_currency_item: Some(CurrencyItem {
                currency_type: cost_currency.clone(),
                amount: remaining_currency,
            }),
        }))
    }

    async fn update_user_position(
        &self,
        request: Request<UpdateUserPositionRequest>,
    ) -> Result<Response<UpdateUserPositionResponse>, Status> {
        let req = request.into_inner();
        info!("Updating position for user: {}", req.user_id);

        let user_id = match sqlx::types::Uuid::parse_str(&req.user_id) {
            Ok(id) => id,
            Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
        };

        // We only care about the logical (X, Z) coords for the *home* spawn.
        // The Y coordinate is dynamic and determined by the grid-service.
        let pos = req
            .new_position
            .ok_or_else(|| Status::invalid_argument("Missing position"))?;

        match sqlx::query!(
            r#"
            UPDATE users
            SET home_spawn_x = $1, home_spawn_z = $2
            WHERE id = $3
            "#,
            pos.x,
            pos.z,
            user_id
        )
            .execute(&self.db_pool)
            .await
        {
            Ok(result) if result.rows_affected() > 0 => {
                info!("Successfully updated spawn for user {}", user_id);
                Ok(Response::new(UpdateUserPositionResponse { success: true }))
            }
            Ok(_) => {
                warn!("User {} not found for position update.", user_id);
                Err(Status::not_found("User not found"))
            }
            Err(e) => {
                error!("Failed to update user position: {}", e);
                Err(Status::internal("Database error"))
            }
        }
    }

    async fn get_user_position(
        &self,
        request: Request<GetUserPositionRequest>,
    ) -> Result<Response<Position>, Status> {
        let user_id_str = &request.get_ref().user_id;
        info!("Fetching last position for user {}", user_id_str);

        let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
            .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;

        let result = sqlx::query!(
            "SELECT home_spawn_x AS x, home_spawn_z AS z FROM users WHERE id = $1",
            user_uuid
        )
            .fetch_one(&self.db_pool)
            .await
            .map_err(|e| {
                error!("Failed to fetch user position: {}", e);
                Status::internal("Database error")
            })?;

        Ok(Response::new(Position {
            x: result.x,
            y: 0, // y is determined by grid service
            z: result.z,
        }))
    }
}

impl From<DbInventorySlot> for InventorySlot {
    fn from(db_slot: DbInventorySlot) -> Self {
        InventorySlot {
            slot_index: db_slot.slot_index,
            card_type_id: db_slot.card_type_id,
            quantity: db_slot.quantity,
        }
    }
}

// --- GetCurrencyInventory ---
// async fn get_currency_inventory(
//     &self,
//     request: Request<GetCurrencyInventoryRequest>,
// ) -> Result<Response<GetCurrencyInventoryResponse>, Status> {
//     let user_id_str = &request.get_ref().user_id;
//     info!("GetCurrencyInventory for user: {}", user_id_str);
//
//     let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//         .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//     let currencies = match sqlx::query_as!(
//         DbCurrencyItem,
//         "SELECT currency_type, amount FROM player_currency_inventory WHERE user_id = $1 AND amount > 0",
//         user_uuid
//     )
//         .fetch_all(&self.db_pool)
//         .await {
//         Ok(items) => items,
//         Err(e) => {
//             error!("Failed to fetch currency inventory: {}", e);
//             return Err(Status::internal("Database error"));
//         }
//     };
//
//     let proto_currencies = currencies
//         .into_iter()
//         .map(|item| CurrencyItem {
//             currency_type: item.currency_type,
//             amount: item.amount,
//         })
//         .collect();
//
//     Ok(Response::new(GetCurrencyInventoryResponse { currencies: proto_currencies }))
// }
//
// // --- GetUnclaimedRewards ---
// async fn get_unclaimed_rewards(
//     &self,
//     request: Request<GetUnclaimedRewardsRequest>,
// ) -> Result<Response<GetUnclaimedRewardsResponse>, Status> {
//     let user_id_str = &request.get_ref().user_id;
//     info!("GetUnclaimedRewards for user: {}", user_id_str);
//
//     let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//         .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//     let rewards = match sqlx::query_as!(
//         DbUnclaimedReward,
//         "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1",
//         user_uuid
//     )
//         .fetch_all(&self.db_pool)
//         .await {
//         Ok(items) => items,
//         Err(e) => {
//             error!("Failed to fetch unclaimed rewards: {}", e);
//             return Err(Status::internal("Database error"));
//         }
//     };
//
//     let proto_rewards = rewards
//         .into_iter()
//         .map(|r| UnclaimedReward {
//             reward_id: r.reward_id.to_string(),
//             currency_type: r.currency_type,
//             amount: r.amount,
//             created_at: r.created_at.format(&time::format_description::well_known::Rfc3339).unwrap() // Convert timestamp
//         })
//         .collect();
//
//     Ok(Response::new(GetUnclaimedRewardsResponse { rewards: proto_rewards }))
// }
//
// // --- ClaimRewards ---
// async fn claim_rewards(
//     &self,
//     request: Request<ClaimRewardsRequest>,
// ) -> Result<Response<ClaimRewardsResponse>, Status> {
//     let user_id_str = &request.get_ref().user_id;
//     info!("ClaimRewards for user: {}", user_id_str);
//
//     let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//         .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//     // Start a transaction
//     let mut tx = self.db_pool.begin().await
//         .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;
//
//     // 1. Get all unclaimed rewards for the user
//     let rewards = match sqlx::query_as!(
//         DbUnclaimedReward,
//         "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1",
//         user_uuid
//     )
//         .fetch_all(&mut *tx) // Use transaction
//         .await {
//         Ok(items) => items,
//         Err(e) => {
//             error!("Failed to fetch rewards for claim: {}", e);
//             tx.rollback().await.ok(); // Attempt to rollback
//             return Err(Status::internal("Database error"));
//         }
//     };
//
//     if rewards.is_empty() {
//         info!("No rewards to claim for user {}", user_uuid);
//         tx.rollback().await.ok(); // Nothing to do
//         return Ok(Response::new(ClaimRewardsResponse { claimed_totals: vec![] }));
//     }
//
//     // 2. Add rewards to player_currency_inventory
//     // We use `ON CONFLICT` to atomically update or insert
//     for reward in &rewards {
//         if let Err(e) = sqlx::query!(
//             r#"
//             INSERT INTO player_currency_inventory (user_id, currency_type, amount)
//             VALUES ($1, $2, $3)
//             ON CONFLICT (user_id, currency_type) DO UPDATE
//             SET amount = player_currency_inventory.amount + $3
//             "#,
//             user_uuid,
//             reward.currency_type,
//             reward.amount
//         )
//             .execute(&mut *tx) // Use transaction
//             .await
//         {
//             error!("Failed to update currency inventory: {}", e);
//             tx.rollback().await.ok();
//             return Err(Status::internal("Failed to claim reward"));
//         }
//     }
//
//     // 3. Delete from unclaimed_rewards
//     if let Err(e) = sqlx::query!(
//         "DELETE FROM unclaimed_rewards WHERE user_id = $1",
//         user_uuid
//     )
//         .execute(&mut *tx) // Use transaction
//         .await
//     {
//         error!("Failed to delete claimed rewards: {}", e);
//         tx.rollback().await.ok();
//         return Err(Status::internal("Failed to finalize claim"));
//     }
//
//     // 4. Commit transaction
//     tx.commit().await
//         .map_err(|e| Status::internal(format!("Failed to commit claim: {}", e)))?;
//
//     info!("Successfully claimed {} rewards for user {}", rewards.len(), user_uuid);
//
//     // --- 5. Aggregate and return the claimed totals (a bit complex) ---
//     // We'll just return the raw rewards list for now.
//     // A better way would be to aggregate them, but this is fine.
//     let claimed_totals = rewards
//         .into_iter()
//         .map(|r| CurrencyItem {
//             currency_type: r.currency_type,
//             amount: r.amount,
//         })
//         .collect();
//
//     Ok(Response::new(ClaimRewardsResponse { claimed_totals }))
// }