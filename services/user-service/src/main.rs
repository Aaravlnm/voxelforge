use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use argon2::Argon2;
use dotenvy::dotenv;
use tonic::transport::{Channel, Server};
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

// Declare modules
mod auth;
mod db;
mod models;
mod rpc;
mod ticker;

// Import necessary items
use db::{create_pool, create_ticker_pool};
use rpc::MyUserService;
use ticker::run_reward_ticker;
use proto::grid::grid_service_client::GridServiceClient;
use proto::user::user_service_server::UserServiceServer; // Import the server trait

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenv().ok();
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // --- Database Connections ---
    let main_db_pool = create_pool().await?;
    let ticker_db_pool = create_ticker_pool().await?;

    let grid_service_url = env::var("GRID_SERVICE_URL")
        .expect("GRID_SERVICE_URL must be set in .env (e.g., localhost:50052)");
    info!("User-service WILL connect lazily to Grid-service at {}", grid_service_url);

    let channel = Channel::from_shared(format!("http://{}", grid_service_url))?
        .connect_lazy(); // .connect_lazy() is the key. It returns a Channel immediately.

    // GridServiceClient::new() is cheap. It just wraps the channel.
    let grid_service_client = GridServiceClient::new(channel);
    info!("User-service client created (will connect on first use).");

    // --- Spawn Ticker ---
    tokio::spawn(run_reward_ticker(ticker_db_pool));

    // --- gRPC Server Setup ---
    let addr: SocketAddr = "0.0.0.0:50051".parse()?;
    let user_service = MyUserService {
        db_pool: main_db_pool,
        argon_context: Arc::new(Argon2::default()),
        grid_service_client
    };

    let svc = UserServiceServer::new(user_service);
    info!("User Service listening on {}", addr);
    Server::builder().add_service(svc).serve(addr).await?;

    Ok(())
}

// use std::env;
// use std::net::SocketAddr;
// use std::sync::Arc;
// use argon2::{
//     password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
//     Argon2,
// };
// use time::{OffsetDateTime, Duration as TimeDuration};
// use dotenvy::dotenv;
// use jsonwebtoken::{encode, EncodingKey, Header};
// use once_cell::sync::Lazy;
// use sqlx::postgres::PgPoolOptions;
// use sqlx::PgPool;
// use tonic::{transport::Server, Request, Response, Status};
// use tracing::{error, info, Level};
// use tracing_subscriber::FmtSubscriber;
// use serde;
// use rand::prelude::*;
// use std::time::Duration as StdDuration;
// use rand::rng;
// use tokio::time::sleep;
//
// // Import our generated gRPC definitions from the `proto` crate
// use proto::user::user_service_server::{UserService, UserServiceServer};
// use proto::user::{
//     AuthResponse, CardInventoryItem, ClaimRewardsRequest, ClaimRewardsResponse, CurrencyItem,
//     GetCardInventoryRequest, GetCardInventoryResponse, GetCurrencyInventoryRequest,
//     GetCurrencyInventoryResponse, GetUnclaimedRewardsRequest, GetUnclaimedRewardsResponse,
//     GetUserRequest, GetUserResponse, LoginRequest, RegisterRequest, UnclaimedReward, UseCardRequest,
//     BuyCardRequest, BuyCardResponse, CardDefinition, GetCardDefinitionsRequest, GetCardDefinitionsResponse,
//     UseCardResponse, User,
// };
//
// // --- 1. JWT & Hashing Configuration ---
//
// // This struct will be the "claims" in our JWT
// #[derive(serde::Serialize, serde::Deserialize)]
// struct TokenClaims {
//     sub: String, // Subject (the user_id)
//     exp: i64,    // Expiration timestamp
//     iat: i64,    // Issued at timestamp
// }
//
// #[derive(sqlx::FromRow)]
// struct DbCardDefinition {
//     card_type_id: String,
//     rarity: String,
//     cost_currency_type: Option<String>,
//     cost_amount: Option<i32>,
// }
//
// // Load the JWT secret from .env.
// // `Lazy` ensures this is loaded only once.
// static JWT_SECRET: Lazy<String> =
//     Lazy::new(|| env::var("JWT_SECRET").expect("JWT_SECRET must be set in .env"));
//
// // --- 2. Define our Service Struct ---
// #[derive(Clone)]
// pub struct MyUserService {
//     db_pool: PgPool,
//     argon_context: Arc<Argon2<'static>>, // For password hashing
// }
//
// #[derive(sqlx::FromRow)]
// struct DbUser {
//     id: sqlx::types::Uuid,
//     username: String,
//     hashed_password: Option<String>, // Make this optional for Google Auth later
// }
//
// #[derive(sqlx::FromRow)]
// struct DbCardInventoryItem { // Renamed
//     card_type_id: String,
//     quantity: i32,
// }
// // --- NEW DB Structs ---
// #[derive(sqlx::FromRow)]
// struct DbCurrencyItem {
//     currency_type: String,
//     amount: i32,
// }
// #[derive(sqlx::FromRow)]
// struct DbUnclaimedReward {
//     reward_id: sqlx::types::Uuid,
//     currency_type: String,
//     amount: i32,
//     created_at: OffsetDateTime,
// }
//
//
// // --- 2. Implement the gRPC Trait for our Struct ---
// // This is where we write the actual logic for our API.
//
// // This struct maps to our currency_definitions table
// struct CurrencyDefinition {
//     currency_type: String,
//     probability_weight: i32,
//     reward_amount: i32,
// }
//
// // How often the ticker checks for new rewards
// const REWARD_TICKER_INTERVAL_SECONDS: u64 = 60;
// // How long a player must wait between rewards
// const PLAYER_REWARD_COOLDOWN_MINUTES: i64 = 60;
//
// /**
//  * This is the background task that runs 24/7.
//  */
// async fn run_reward_ticker(db_pool: PgPool) {
//     info!("Reward Ticker started");
//
//     // Load currency definitions from DB into memory
//     let definitions = match load_currency_definitions(&db_pool).await {
//         Ok(defs) => defs,
//         Err(e) => {
//             error!("Failed to load currency definitions: {}. Ticker is stopping.", e);
//             return;
//         }
//     };
//     let total_weight = definitions.iter().map(|d| d.probability_weight).sum();
//
//     loop {
//         info!("Ticker: Checking for players eligible for rewards...");
//
//         // 1. Get all players whose cooldown has expired
//         let eligible_players = match get_eligible_players(&db_pool).await {
//             Ok(players) => players,
//             Err(e) => {
//                 error!("Ticker: Failed to get eligible players: {}", e);
//                 sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
//                 continue; // Skip this tick
//             }
//         };
//
//         if eligible_players.is_empty() {
//             info!("Ticker: No players eligible.");
//             sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
//             continue;
//         }
//
//         info!("Ticker: Found {} eligible players. Generating rewards...", eligible_players.len());
//         let mut new_reward_count = 0;
//         let mut tx = db_pool.begin().await.unwrap(); // Start transaction
//
//         for user_id in eligible_players {
//             // 2. Generate a random reward
//             let reward = generate_random_reward(&definitions, total_weight);
//
//             // 3. Add reward to `unclaimed_rewards`
//             sqlx::query!(
//                 "INSERT INTO unclaimed_rewards (user_id, currency_type, amount) VALUES ($1, $2, $3)",
//                 user_id,
//                 reward.currency_type,
//                 reward.reward_amount
//             )
//                 .execute(&mut *tx)
//                 .await
//                 .unwrap();
//
//             // 4. Update the user's next reward time
//             let next_time = OffsetDateTime::now_utc() + TimeDuration::minutes(PLAYER_REWARD_COOLDOWN_MINUTES);
//             sqlx::query!(
//                 "UPDATE users SET next_reward_at = $1 WHERE id = $2",
//                 next_time,
//                 user_id
//             )
//                 .execute(&mut *tx)
//                 .await
//                 .unwrap();
//
//             new_reward_count += 1;
//         }
//
//         // 5. Commit transaction
//         if let Err(e) = tx.commit().await {
//             error!("Ticker: Failed to commit rewards transaction: {}", e);
//         } else {
//             info!("Ticker: Successfully generated {} new rewards.", new_reward_count);
//         }
//
//         sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
//     }
// }
//
// async fn load_currency_definitions(db_pool: &PgPool) -> Result<Vec<CurrencyDefinition>, sqlx::Error> {
//     sqlx::query_as!(
//         CurrencyDefinition,
//         "SELECT currency_type, probability_weight, reward_amount FROM currency_definitions"
//     )
//         .fetch_all(db_pool)
//         .await
// }
//
// async fn get_eligible_players(db_pool: &PgPool) -> Result<Vec<sqlx::types::Uuid>, sqlx::Error> {
//     let now = OffsetDateTime::now_utc();
//     let players = sqlx::query!(
//         "SELECT id FROM users WHERE next_reward_at <= $1",
//         now
//     )
//         .fetch_all(db_pool)
//         .await?
//         .into_iter()
//         .map(|rec| rec.id)
//         .collect();
//
//     Ok(players)
// }
//
// fn generate_random_reward(definitions: &[CurrencyDefinition], total_weight: i32) -> &CurrencyDefinition {
//     let mut rng = rng();
//     let mut roll = rng.random_range(1..=total_weight);
//
//     for def in definitions {
//         if roll <= def.probability_weight {
//             return def;
//         }
//         roll -= def.probability_weight;
//     }
//
//     unreachable!("Failed to generate reward, roll exceeded total weight. This should not happen.");
// }
//
// #[tonic::async_trait]
// impl UserService for MyUserService {
//     /// --- Register RPC ---
//     async fn register(
//         &self,
//         request: Request<RegisterRequest>,
//     ) -> Result<Response<AuthResponse>, Status> {
//         let req = request.into_inner();
//         info!("Registering new user: {}", req.username);
//
//         // --- Hash Password (CPU-intensive) ---
//         // We use `spawn_blocking` to move this off the async runtime
//         let argon = self.argon_context.clone();
//         let password = req.password.clone();
//         let hashed_password = tokio::task::spawn_blocking(move || {
//             let salt = SaltString::generate(&mut OsRng);
//             argon
//                 .hash_password(password.as_bytes(), &salt)
//                 .map(|hash| hash.to_string())
//         })
//             .await
//             .map_err(|e| Status::internal(format!("Hashing task failed: {}", e)))?
//             .map_err(|e| Status::internal(format!("Password hashing failed: {}", e)))?;
//
//         // --- Save to Database (using a Transaction) ---
//         let mut tx = self
//             .db_pool
//             .begin()
//             .await
//             .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;
//
//         let db_user = match sqlx::query_as!(
//             DbUser,
//             "INSERT INTO users (username, hashed_password) VALUES ($1, $2) RETURNING id, username, hashed_password",
//             req.username.to_lowercase(),
//             hashed_password
//         )
//             .fetch_one(&mut *tx)
//             .await {
//             Ok(user) => user,
//             Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
//                 return Err(Status::already_exists("Username already taken"));
//             }
//             Err(e) => {
//                 error!("Failed to register user: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         // 2. Grant starter cards
//         let user_id = db_user.id;
//         sqlx::query!(
//             r#"
//             INSERT INTO player_currency_inventory (user_id, currency_type, amount)
//             VALUES ($1, 'common', 100)
//             "#,
//             user_id
//         )
//             .execute(&mut *tx) // Use the transaction
//             .await
//             .map_err(|e| {
//                 error!("Failed to grant starter cards: {}", e);
//                 Status::internal("Failed to create inventory")
//             })?;
//
//         // 3. Commit the transaction
//         tx.commit()
//             .await
//             .map_err(|e| Status::internal(format!("Failed to commit transaction: {}", e)))?;
//
//         info!("Successfully created user and inventory");
//
//         // --- Generate JWT ---
//         let token = create_jwt(db_user.id.to_string())
//             .map_err(|e| Status::internal(format!("Failed to create token: {}", e)))?;
//
//         Ok(Response::new(AuthResponse {
//             token,
//             user: Some(User {
//                 user_id: db_user.id.to_string(),
//                 username: db_user.username,
//             }),
//         }))
//     }
//
//     /// --- Login RPC ---
//     async fn login(
//         &self,
//         request: Request<LoginRequest>,
//     ) -> Result<Response<AuthResponse>, Status> {
//         let req = request.into_inner();
//         info!("Login attempt for: {}", req.username);
//
//         // --- Find User ---
//         let db_user = match sqlx::query_as!(
//             DbUser,
//             "SELECT id, username, hashed_password FROM users WHERE username = $1",
//             req.username.to_lowercase()
//         )
//             .fetch_optional(&self.db_pool)
//             .await
//             .map_err(|e| Status::internal(format!("Database error: {}", e)))?
//         {
//             Some(user) => user,
//             None => return Err(Status::not_found("Invalid username or password")),
//         };
//
//         // Check if user has a password (they might be a Google-only user)
//         let hashed_password = match db_user.hashed_password {
//             Some(pass) => pass,
//             None => return Err(Status::invalid_argument("Use Google to sign in")),
//         };
//
//         // --- Verify Password (CPU-intensive) ---
//         let argon = self.argon_context.clone();
//         let password_matches = tokio::task::spawn_blocking(move || {
//             let parsed_hash = PasswordHash::new(&hashed_password).unwrap();
//             argon
//                 .verify_password(req.password.as_bytes(), &parsed_hash)
//                 .is_ok()
//         })
//             .await
//             .map_err(|e| Status::internal(format!("Verify task failed: {}", e)))?;
//
//         if !password_matches {
//             return Err(Status::unauthenticated("Invalid username or password"));
//         }
//
//         // --- Generate JWT ---
//         let token = create_jwt(db_user.id.to_string())
//             .map_err(|e| Status::internal(format!("Failed to create token: {}", e)))?;
//
//         Ok(Response::new(AuthResponse {
//             token,
//             user: Some(User {
//                 user_id: db_user.id.to_string(),
//                 username: db_user.username,
//             }),
//         }))
//     }
//
//     // This function implements the `GetUser` rpc we defined in user.proto
//     async fn get_user(
//         &self,
//         request: Request<GetUserRequest>,
//     ) -> Result<Response<GetUserResponse>, Status> {
//
//         let user_id_str = &request.get_ref().user_id;
//         info!("Attempting to fetch user: {}", user_id_str);
//
//         // Parse the UUID
//         let user_id = match sqlx::types::Uuid::parse_str(user_id_str) {
//             Ok(id) => id,
//             Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
//         };
//
//         // --- Real Database Query ---
//         // For our spike, this query will fail (no data), but it proves the connection.
//         // We use `query_as!` to map the result directly to our `DbUser` struct.
//         let query_result = sqlx::query_as!(
//             DbUser,
//             "SELECT id, username, hashed_password FROM users WHERE id = $1",
//             user_id
//         )
//             .fetch_one(&self.db_pool)
//             .await;
//
//         // Handle the query result
//         match query_result {
//             Ok(db_user) => {
//                 info!("Found user in DB: {}", db_user.username);
//                 let response = GetUserResponse {
//                     user: Some(User {
//                         user_id: db_user.id.to_string(),
//                         username: db_user.username,
//                     }),
//                 };
//                 Ok(Response::new(response))
//             }
//             Err(sqlx::Error::RowNotFound) => {
//                 info!("User {} not found", user_id);
//                 Err(Status::not_found(format!("User {} not found", user_id)))
//             }
//             Err(e) => {
//                 error!("Database error: {}", e);
//                 Err(Status::internal("Database error"))
//             }
//         }
//
//         /*
//         // --- MOCK RESPONSE (Use this if you want to test without a real query) ---
//         info!("Successfully processed request for user: {}", user_id);
//         let mock_user = User {
//             user_id: user_id.to_string(),
//             username: "mock_user_from_service".to_string(),
//         };
//         let response = GetUserResponse {
//             user: Some(mock_user),
//         };
//         Ok(Response::new(response))
//         */
//     }
//
//     // --- GetCardInventory ---
//     async fn get_card_inventory(
//         &self,
//         request: Request<GetCardInventoryRequest>,
//     ) -> Result<Response<GetCardInventoryResponse>, Status> {
//         let user_id_str = &request.get_ref().user_id;
//         info!("GetInventory for user: {}", user_id_str);
//         let user_uuid = match sqlx::types::Uuid::parse_str(user_id_str) {
//             Ok(id) => id,
//             Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
//         };
//
//         let items = match sqlx::query_as!(
//             DbCardInventoryItem,
//             "SELECT card_type_id, quantity FROM player_card_inventory WHERE user_id = $1 AND quantity > 0",
//             user_uuid
//         )
//             .fetch_all(&self.db_pool)
//             .await {
//             Ok(items) => items,
//             Err(e) => {
//                 error!("Failed to fetch inventory: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         // Convert DB structs to Proto structs
//         let proto_items = items
//             .into_iter()
//             .map(|item| CardInventoryItem {
//                 card_type_id: item.card_type_id,
//                 quantity: item.quantity,
//             })
//             .collect();
//
//         Ok(Response::new(GetCardInventoryResponse { items: proto_items }))
//     }
//
//     // --- UseCard ---
//     async fn use_card(
//         &self,
//         request: Request<UseCardRequest>,
//     ) -> Result<Response<UseCardResponse>, Status> {
//         let req = request.into_inner();
//         let user_id = match sqlx::types::Uuid::parse_str(&req.user_id) {
//             Ok(id) => id,
//             Err(_) => return Err(Status::invalid_argument("Invalid UUID format")),
//         };
//         let card_type = req.card_type_id;
//
//         info!("UseCard attempt for user {}: {}", user_id, card_type);
//
//         // This query atomically decrements the quantity *only if* it's > 0
//         // and returns the new quantity.
//         let result = sqlx::query!(
//             r#"
//             UPDATE player_card_inventory
//             SET quantity = quantity - 1
//             WHERE user_id = $1 AND card_type_id = $2 AND quantity > 0
//             RETURNING quantity
//             "#,
//             user_id,
//             card_type
//         )
//             .fetch_optional(&self.db_pool)
//             .await
//             .map_err(|e| {
//                 error!("UseCard DB error: {}", e);
//                 Status::internal("Database error")
//             })?;
//
//         match result {
//             Some(record) => {
//                 // Success!
//                 info!("Successfully used card. New quantity: {}", record.quantity);
//                 Ok(Response::new(UseCardResponse {
//                     success: true,
//                     error: None,
//                     updated_item: Some(CardInventoryItem {
//                         card_type_id: card_type,
//                         quantity: record.quantity,
//                     }),
//                 }))
//             }
//             None => {
//                 // This means no row was updated, either because the
//                 // item doesn't exist or quantity was 0.
//                 info!("UseCard failed: Not enough cards");
//                 Ok(Response::new(UseCardResponse {
//                     success: false,
//                     error: Some("Not enough cards".to_string()),
//                     updated_item: None,
//                 }))
//             }
//         }
//     }
//
//     // --- GetCurrencyInventory ---
//     async fn get_currency_inventory(
//         &self,
//         request: Request<GetCurrencyInventoryRequest>,
//     ) -> Result<Response<GetCurrencyInventoryResponse>, Status> {
//         let user_id_str = &request.get_ref().user_id;
//         info!("GetCurrencyInventory for user: {}", user_id_str);
//
//         let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//             .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//         let currencies = match sqlx::query_as!(
//             DbCurrencyItem,
//             "SELECT currency_type, amount FROM player_currency_inventory WHERE user_id = $1 AND amount > 0",
//             user_uuid
//         )
//             .fetch_all(&self.db_pool)
//             .await {
//             Ok(items) => items,
//             Err(e) => {
//                 error!("Failed to fetch currency inventory: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         let proto_currencies = currencies
//             .into_iter()
//             .map(|item| CurrencyItem {
//                 currency_type: item.currency_type,
//                 amount: item.amount,
//             })
//             .collect();
//
//         Ok(Response::new(GetCurrencyInventoryResponse { currencies: proto_currencies }))
//     }
//
//     // --- GetUnclaimedRewards ---
//     async fn get_unclaimed_rewards(
//         &self,
//         request: Request<GetUnclaimedRewardsRequest>,
//     ) -> Result<Response<GetUnclaimedRewardsResponse>, Status> {
//         let user_id_str = &request.get_ref().user_id;
//         info!("GetUnclaimedRewards for user: {}", user_id_str);
//
//         let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//             .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//         let rewards = match sqlx::query_as!(
//             DbUnclaimedReward,
//             "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1",
//             user_uuid
//         )
//             .fetch_all(&self.db_pool)
//             .await {
//             Ok(items) => items,
//             Err(e) => {
//                 error!("Failed to fetch unclaimed rewards: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         let proto_rewards = rewards
//             .into_iter()
//             .map(|r| UnclaimedReward {
//                 reward_id: r.reward_id.to_string(),
//                 currency_type: r.currency_type,
//                 amount: r.amount,
//                 created_at: r.created_at.format(&time::format_description::well_known::Rfc3339).unwrap() // Convert timestamp
//             })
//             .collect();
//
//         Ok(Response::new(GetUnclaimedRewardsResponse { rewards: proto_rewards }))
//     }
//
//     // --- ClaimRewards ---
//     async fn claim_rewards(
//         &self,
//         request: Request<ClaimRewardsRequest>,
//     ) -> Result<Response<ClaimRewardsResponse>, Status> {
//         let user_id_str = &request.get_ref().user_id;
//         info!("ClaimRewards for user: {}", user_id_str);
//
//         let user_uuid = sqlx::types::Uuid::parse_str(user_id_str)
//             .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//
//         // Start a transaction
//         let mut tx = self.db_pool.begin().await
//             .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;
//
//         // 1. Get all unclaimed rewards for the user
//         let rewards = match sqlx::query_as!(
//             DbUnclaimedReward,
//             "SELECT reward_id, currency_type, amount, created_at FROM unclaimed_rewards WHERE user_id = $1",
//             user_uuid
//         )
//             .fetch_all(&mut *tx) // Use transaction
//             .await {
//             Ok(items) => items,
//             Err(e) => {
//                 error!("Failed to fetch rewards for claim: {}", e);
//                 tx.rollback().await.ok(); // Attempt to rollback
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         if rewards.is_empty() {
//             info!("No rewards to claim for user {}", user_uuid);
//             tx.rollback().await.ok(); // Nothing to do
//             return Ok(Response::new(ClaimRewardsResponse { claimed_totals: vec![] }));
//         }
//
//         // 2. Add rewards to player_currency_inventory
//         // We use `ON CONFLICT` to atomically update or insert
//         for reward in &rewards {
//             if let Err(e) = sqlx::query!(
//                 r#"
//                 INSERT INTO player_currency_inventory (user_id, currency_type, amount)
//                 VALUES ($1, $2, $3)
//                 ON CONFLICT (user_id, currency_type) DO UPDATE
//                 SET amount = player_currency_inventory.amount + $3
//                 "#,
//                 user_uuid,
//                 reward.currency_type,
//                 reward.amount
//             )
//                 .execute(&mut *tx) // Use transaction
//                 .await
//             {
//                 error!("Failed to update currency inventory: {}", e);
//                 tx.rollback().await.ok();
//                 return Err(Status::internal("Failed to claim reward"));
//             }
//         }
//
//         // 3. Delete from unclaimed_rewards
//         if let Err(e) = sqlx::query!(
//             "DELETE FROM unclaimed_rewards WHERE user_id = $1",
//             user_uuid
//         )
//             .execute(&mut *tx) // Use transaction
//             .await
//         {
//             error!("Failed to delete claimed rewards: {}", e);
//             tx.rollback().await.ok();
//             return Err(Status::internal("Failed to finalize claim"));
//         }
//
//         // 4. Commit transaction
//         tx.commit().await
//             .map_err(|e| Status::internal(format!("Failed to commit claim: {}", e)))?;
//
//         info!("Successfully claimed {} rewards for user {}", rewards.len(), user_uuid);
//
//         // --- 5. Aggregate and return the claimed totals (a bit complex) ---
//         // We'll just return the raw rewards list for now.
//         // A better way would be to aggregate them, but this is fine.
//         let claimed_totals = rewards
//             .into_iter()
//             .map(|r| CurrencyItem {
//                 currency_type: r.currency_type,
//                 amount: r.amount,
//             })
//             .collect();
//
//         Ok(Response::new(ClaimRewardsResponse { claimed_totals }))
//     }
//
//     // --- GetCardDefinitions ---
//     async fn get_card_definitions(
//         &self,
//         _request: Request<GetCardDefinitionsRequest>,
//     ) -> Result<Response<GetCardDefinitionsResponse>, Status> {
//         info!("GetCardDefinitions requested");
//
//         let definitions = match sqlx::query_as!(
//             DbCardDefinition,
//             "SELECT card_type_id, rarity, cost_currency_type, cost_amount FROM card_definitions"
//         )
//             .fetch_all(&self.db_pool)
//             .await
//         {
//             Ok(defs) => defs,
//             Err(e) => {
//                 error!("Failed to fetch card definitions: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         let proto_defs = definitions
//             .into_iter()
//             .map(|def| CardDefinition {
//                 card_type_id: def.card_type_id,
//                 rarity: def.rarity,
//                 cost_currency_type: def.cost_currency_type,
//                 cost_amount: def.cost_amount,
//             })
//             .collect();
//
//         Ok(Response::new(GetCardDefinitionsResponse { definitions: proto_defs }))
//     }
//
//     // --- BuyCard ---
//     async fn buy_card(
//         &self,
//         request: Request<BuyCardRequest>,
//     ) -> Result<Response<BuyCardResponse>, Status> {
//         let req = request.into_inner();
//         let user_id = sqlx::types::Uuid::parse_str(&req.user_id)
//             .map_err(|_| Status::invalid_argument("Invalid UUID format"))?;
//         let card_type_id = req.card_type_id;
//         let quantity_to_buy = req.quantity;
//
//         if quantity_to_buy <= 0 {
//             return Err(Status::invalid_argument("Quantity must be positive"));
//         }
//
//         info!("BuyCard attempt by user {}: {}x {}", user_id, quantity_to_buy, card_type_id);
//
//         // --- Use a Transaction ---
//         let mut tx = self.db_pool.begin().await
//             .map_err(|e| Status::internal(format!("Failed to start transaction: {}", e)))?;
//
//         // 1. Get card definition (cost)
//         let card_def = match sqlx::query_as!(
//             DbCardDefinition,
//             "SELECT card_type_id, rarity, cost_currency_type, cost_amount FROM card_definitions WHERE card_type_id = $1",
//             &card_type_id
//         )
//             .fetch_optional(&mut *tx)
//             .await
//         {
//             Ok(Some(def)) => def,
//             Ok(None) => return Err(Status::not_found("Card type not found")),
//             Err(e) => {
//                 error!("BuyCard: Failed to fetch card def: {}", e);
//                 return Err(Status::internal("Database error"));
//             }
//         };
//
//         // Check if buyable and get cost
//         let (cost_currency, cost_per_item) = match (card_def.cost_currency_type, card_def.cost_amount) {
//             (Some(cur), Some(amount)) if amount > 0 => (cur, amount),
//             _ => return Err(Status::invalid_argument("Card cannot be purchased")),
//         };
//         let total_cost = cost_per_item * quantity_to_buy;
//
//         // 2. Check and deduct currency
//         // This query atomically checks if amount >= total_cost and deducts if true.
//         let currency_update_result = sqlx::query!(
//             r#"
//             UPDATE player_currency_inventory
//             SET amount = amount - $3
//             WHERE user_id = $1 AND currency_type = $2 AND amount >= $3
//             RETURNING amount
//             "#,
//             user_id,
//             &cost_currency,
//             total_cost
//         )
//             .fetch_optional(&mut *tx)
//             .await
//             .map_err(|e| {
//                 error!("BuyCard: Failed to update currency: {}", e);
//                 Status::internal("Currency update failed")
//             })?;
//
//         let remaining_currency = match currency_update_result {
//             Some(record) => record.amount,
//             None => {
//                 // Update failed - not enough currency
//                 info!("BuyCard failed for user {}: Not enough {}", user_id, cost_currency);
//                 // Return success=false, but OK status
//                 return Ok(Response::new(BuyCardResponse {
//                     success: false,
//                     error: Some(format!("Not enough {} currency", cost_currency)),
//                     updated_card_item: None,
//                     updated_currency_item: None,
//                 }));
//             }
//         };
//
//         // 3. Add card to inventory
//         // Use ON CONFLICT to add or update quantity
//         let card_update_result = sqlx::query!(
//              r#"
//             INSERT INTO player_card_inventory (user_id, card_type_id, quantity)
//             VALUES ($1, $2, $3)
//             ON CONFLICT (user_id, card_type_id) DO UPDATE
//             SET quantity = player_card_inventory.quantity + $3
//             RETURNING quantity
//             "#,
//             user_id,
//             &card_type_id,
//             quantity_to_buy
//         )
//             .fetch_one(&mut *tx)
//             .await
//             .map_err(|e| {
//                 error!("BuyCard: Failed to update card inventory: {}", e);
//                 Status::internal("Card inventory update failed")
//             })?;
//         let new_card_quantity = card_update_result.quantity;
//
//         // 4. Commit transaction
//         tx.commit().await.map_err(|e| Status::internal(format!("Failed to commit buy transaction: {}", e)))?;
//
//         info!("BuyCard success for user {}: {}x {}", user_id, quantity_to_buy, card_type_id);
//
//         // 5. Return success response
//         Ok(Response::new(BuyCardResponse {
//             success: true,
//             error: None,
//             updated_card_item: Some(CardInventoryItem {
//                 card_type_id: card_type_id.clone(),
//                 quantity: new_card_quantity,
//             }),
//             updated_currency_item: Some(CurrencyItem {
//                 currency_type: cost_currency.clone(),
//                 amount: remaining_currency,
//             }),
//         }))
//     }
// }
//
// fn create_jwt(user_id: String) -> Result<String, jsonwebtoken::errors::Error> {
//     let now = OffsetDateTime::now_utc();
//     let claims = TokenClaims {
//         sub: user_id,
//         iat: now.unix_timestamp(),
//         exp: (now + TimeDuration::days(7)).unix_timestamp(), // Token expires in 7 days
//     };
//     let header = Header::default();
//     let key = EncodingKey::from_secret(JWT_SECRET.as_bytes());
//     encode(&header, &claims, &key)
// }
//
// // --- 3. The `main` function to run the server ---
// #[tokio::main]
// async fn main() -> Result<(), Box<dyn std::error::Error>> {
//     // Load .env file
//     dotenv().ok();
//
//     // Initialize tracing (logging)
//     let subscriber = FmtSubscriber::builder()
//         .with_max_level(Level::INFO)
//         .finish();
//     tracing::subscriber::set_global_default(subscriber)
//         .expect("Failed to set tracing subscriber");
//
//     // --- Database Connection ---
//     let key = "DATABASE_URL";
//     let database_url = env::var(key)
//         .expect("DATABASE_URL must be set in .env. Did you create the .env file?");
//
//     info!("Connecting to database...");
//
//     let db_pool = PgPoolOptions::new()
//         .max_connections(10)
//         .connect(&database_url)
//         .await
//         .expect("Failed to connect to Postgres. Is the docker container running?");
//
//     info!("Database connection pool established.");
//
//     // Create a separate pool for the background ticker
//     let ticker_db_pool = PgPoolOptions::new()
//         .max_connections(5) // Smaller pool for the ticker
//         .connect(&database_url)
//         .await?;
//     info!("Ticker database pool established.");
//
//     // Spawn the reward ticker as a background task
//     tokio::spawn(run_reward_ticker(ticker_db_pool));
//
//     // --- gRPC Server Setup ---
//     let addr: SocketAddr = "0.0.0.0:50051".parse()?; // 50051 is a common gRPC port
//     let user_service = MyUserService {
//         db_pool,
//         argon_context: Arc::new(Argon2::default())
//     };
//
//     let svc = UserServiceServer::new(user_service);
//
//     info!("User Service listening on {}", addr);
//
//     Server::builder()
//         .add_service(svc)
//         .serve(addr)
//         .await?;
//
//     Ok(())
// }