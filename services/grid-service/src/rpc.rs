use crate::db::{PgPool, get_world_start_time}; // Use PgPool from db module
use crate::redis_utils::{self, Client as RedisClient}; // Use items from redis_utils
use proto::user::user_service_client::UserServiceClient; // Use client type
use tonic::{transport::Channel, Request, Response, Status};
use redis::{AsyncCommands, Value}; // Keep redis imports needed here
use std::pin::Pin;
use tokio::sync::mpsc;
use tokio_stream::{wrappers::ReceiverStream, StreamExt};
use futures_core::Stream;
use tracing::{error, info};
// Keep tracing

// Import necessary proto messages
use proto::user::UseCardRequest;
use proto::grid::grid_service_server::GridService;
use proto::common::{Position, WorldTime};
use proto::grid::{GetSafeSpawnPositionRequest, place_card_response::Result as PlaceCardResult,
                  GetWorldStateRequest, PlaceCardRequest, PlaceCardResponse, WorldUpdate,
                  PlaceCardSuccess, GetWorldClockRequest
};
use time::OffsetDateTime;

const SPAWN_Y_CEILING: i32 = 51;

const REAL_SECONDS_PER_GAME_MINUTE: i64 = 10;
const GAME_MINUTES_PER_DAY: i64 = 1440; // (60 * 24)
const GAME_MINUTES_PER_HOUR: i64 = 60;

// Service struct definition
#[derive(Clone)]
pub struct MyGridService {
    pub redis_client: RedisClient, // Make fields public
    pub db_pool: PgPool,
    pub user_service: UserServiceClient<Channel>,
}

/// Calculates the current game time based on the world start time.
/// This logic is shared by the RPC and the clock ticker.
pub fn calculate_world_time(world_start_time: OffsetDateTime) -> WorldTime {
    let now = OffsetDateTime::now_utc();
    let real_seconds_elapsed = now.unix_timestamp() - world_start_time.unix_timestamp();

    // Convert real-world seconds to game minutes
    let game_minutes_elapsed = real_seconds_elapsed / REAL_SECONDS_PER_GAME_MINUTE;

    let game_day = game_minutes_elapsed / GAME_MINUTES_PER_DAY;
    let game_hour = (game_minutes_elapsed / GAME_MINUTES_PER_HOUR) % 24;
    let game_minute = game_minutes_elapsed % GAME_MINUTES_PER_HOUR;

    WorldTime {
        game_day,
        game_hour: game_hour as i32,
        game_minute: game_minute as i32,
    }
}

// gRPC implementation
#[tonic::async_trait]
impl GridService for MyGridService {
    // This function implements the `PlaceCard` rpc
    async fn place_card(
        &self,
        request: Request<PlaceCardRequest>,
    ) -> Result<Response<PlaceCardResponse>, Status> {

        let req = request.into_inner();
        let pos = req.logical_pos.clone().unwrap_or_default(); // Get position
        let card_type = req.card.clone().unwrap_or_default().type_name;
        let user_id = &req.user_id;
        let offset_x = req.offset_x;
        let offset_y = req.offset_y;
        let offset_z = req.offset_z;
        let rotation_y = req.rotation_y;
        let slot_index = req.slot_index;

        info!(
            user_id = %req.user_id,
            card = %card_type,
            slot = %slot_index,
            pos = ?pos,
            "Processing PlaceCard request"
        );

        // --- Check Cooldown ---
        let mut redis_conn = self.redis_client.get_multiplexed_async_connection().await
            .map_err(|e| Status::internal(format!("Redis connection failed: {}", e)))?;
        let cooldown_key = redis_utils::get_cooldown_key(user_id);
        let redis_result: Value = redis_conn.exists(&cooldown_key).await.map_err(|e| {
            error!("Redis EXISTS failed: {}", e);
            Status::internal("Cache error")
        })?;

        if redis_result == Value::Int(1) {
            info!("User {} is on cooldown", user_id);
            // Send a *successful* gRPC response, but with the `error` field set
            return Ok(Response::new(PlaceCardResponse {
                success: false,
                result: Some(PlaceCardResult::Error("On cooldown".to_string())),
            }));
        }

        // --- Check Inventory ---
        // We must clone the gRPC client to use it
        let mut user_service_client = self.user_service.clone();
        let use_card_req = Request::new(UseCardRequest {
            user_id: user_id.clone(),
            slot_index,
        });

        let updated_slot = match user_service_client.use_card(use_card_req).await {
            Ok(response) => {
                let res = response.into_inner();
                if !res.success {
                    // This means user had 0 cards
                    let err_msg = res.error.unwrap_or("Not enough cards".to_string());
                    info!("UseCard failed for user {}: {}", user_id, err_msg);
                    return Ok(Response::new(PlaceCardResponse {
                        success: false,
                        result: Some(PlaceCardResult::Error(err_msg)),
                    }));
                }
                // If success, we continue...
                info!("Inventory check passed for user {}", user_id);
                res.updated_slot
            }
            Err(e) => {
                // This is a gRPC or internal DB error in the user-service
                error!("gRPC call to user-service failed: {}", e);
                return Err(Status::internal("Failed to verify inventory"));
            }
        };

        // --- 1. Save to Database ---
        // We use `ON CONFLICT` to perform an "upsert":
        // If a tile at (x, y, z) exists, UPDATE it.
        // If not, INSERT it.
        let db_result = sqlx::query!(
            r#"
            INSERT INTO world_tiles (x, y, z, element_type, last_updated, offset_x, offset_y, offset_z, rotation_y)
            VALUES ($1, $2, $3, $4, NOW(), $5, $6, $7, $8)
            ON CONFLICT (x, y, z) DO UPDATE
            SET element_type = $4, last_updated = NOW(),
                offset_x = $5, offset_y = $6, offset_z = $7, rotation_y = $8
            "#,
            pos.x,
            pos.y,
            pos.z,
            card_type,
            offset_x,
            offset_y,
            offset_z,
            rotation_y
        )
            .execute(&self.db_pool)
            .await;

        if let Err(e) = db_result {
            error!("Failed to save tile to database: {}", e);
            return Err(Status::internal("Failed to save world state"));
        }

        info!("Successfully saved tile to database");

        // --- Set Cooldown in Redis ---
        // `SETEX` sets the key with an expiration in seconds
        let _: () = redis_conn
            .set_ex(&cooldown_key, "true", redis_utils::COOLDOWN_SECONDS as u64)
            .await
            .map_err(|e| {
                error!("Redis SETEX failed: {}", e);
                Status::internal("Cache error")
            })?;
        info!("Set cooldown for user {}", user_id);

        // Create the update message
        let world_update = WorldUpdate {
            logical_pos: Some(Position { x: pos.x, y: pos.y, z: pos.z }), // Renamed
            new_element: card_type.clone(),
            offset_x, // New field
            offset_y, // New field
            offset_z, // New field
            rotation_y, // New field
        };

        if let Err(e) = redis_utils::publish_world_update(&self.redis_client, world_update).await {
            error!("Failed to publish world update: {}", e);
            // Even if publish fails, the action *succeeded*, but we should log it
            return Err(Status::internal("Failed to publish real-time update"));
        }

        // Publish to Redis
        info!("Successfully processed PlaceCard for user {}", user_id);
        Ok(Response::new(PlaceCardResponse {
            success: true,
            result: Some(PlaceCardResult::SuccessData(PlaceCardSuccess {
                message: format!("Placed {} at [{}, {}, {}]", card_type, pos.x, pos.y, pos.z),
                cooldown_duration: redis_utils::COOLDOWN_SECONDS as i32,
                updated_slot,
            })),
        }))
    }

    // --- This type alias is required for gRPC streaming ---
    type GetWorldStateStream =
        Pin<Box<dyn Stream<Item = Result<WorldUpdate, Status>> + Send + Sync + 'static>>;
    // Implement the GetWorldState RPC
    async fn get_world_state(
        &self,
        _request: Request<GetWorldStateRequest>,
    ) -> Result<Response<Self::GetWorldStateStream>, Status> {
        info!("Client requested entire world state");

        // Create an in-memory channel to bridge our database query
        // with the gRPC response stream.
        let (tx, rx) = mpsc::channel(128);

        // Get a clone of the pool to move into the async task
        let db_pool = self.db_pool.clone();

        tokio::spawn(async move {
            // Fetch all tiles from the database.
            // .fetch() returns a stream of results.
            let mut stream = sqlx::query!(
                "SELECT x, y, z, element_type, offset_x, offset_y, offset_z, rotation_y FROM world_tiles"
            )
                .fetch(&db_pool);

            // Loop over the stream
            while let Some(row_result) = stream.next().await {
                match row_result {
                    Ok(row) => {
                        // Convert the DB row into a WorldUpdate message
                        let world_update = WorldUpdate {
                            logical_pos: Some(Position {
                                x: row.x,
                                y: row.y,
                                z: row.z,
                            }),
                            new_element: row.element_type,
                            offset_x: row.offset_x,
                            offset_y: row.offset_y,
                            offset_z: row.offset_z,
                            rotation_y: row.rotation_y,
                        };

                        // Send the message into the gRPC stream
                        if tx.send(Ok(world_update)).await.is_err() {
                            // Client disconnected, stop streaming
                            info!("Client disconnected, stopping world state stream");
                            break;
                        }
                    }
                    Err(e) => {
                        error!("Failed to fetch row from database: {}", e);
                        // Send an error into the stream
                        if tx.send(Err(Status::internal("Database query error"))).await.is_err() {
                            break; // Client disconnected
                        }
                    }
                }
            }
            info!("World state stream finished");
        });

        // Return the *receiving* end of the channel as the response.
        // The server will stream messages as they are sent to `tx`.
        let output_stream = ReceiverStream::new(rx.into());
        Ok(Response::new(Box::pin(output_stream)))
    }

    async fn get_safe_spawn_position(
        &self,
        request: Request<GetSafeSpawnPositionRequest>,
    ) -> Result<Response<Position>, Status> {

        let req = request.into_inner();
        info!(
            "Providing sky spawn for ({}, {}). Spawning at ({}, {}, {})",
            req.logical_x, req.logical_z, req.logical_x, SPAWN_Y_CEILING, req.logical_z
        );

        Ok(Response::new(Position {
            x: req.logical_x,
            y: SPAWN_Y_CEILING, // Spawn in the sky
            z: req.logical_z,
        }))
    }

    async fn get_world_clock(
        &self,
        _request: Request<GetWorldClockRequest>,
    ) -> Result<Response<WorldTime>, Status> {
        info!("RPC: GetWorldClock requested");

        // Fetch the start time from the DB
        let start_time = get_world_start_time(&self.db_pool)
            .await
            .map_err(|e| Status::internal(format!("Failed to read world state: {}", e)))?;

        // Calculate the current time
        let world_time = calculate_world_time(start_time);

        Ok(Response::new(world_time))
    }
}