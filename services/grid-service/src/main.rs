use std::env;
use std::net::SocketAddr;
use dotenvy::dotenv;
use tonic::transport::{Server, Channel};
use tracing::{info, Level, error};
use tracing_subscriber::FmtSubscriber;
use std::time::Duration;
use tokio::time;

// Declare modules
mod db;
mod redis_utils;
mod rpc;

// Import necessary items
use db::{create_pool, get_world_start_time};
use redis::{AsyncCommands, Client as RedisClient};
use redis_utils::create_redis_client;
use rpc::{MyGridService, calculate_world_time};
use proto::grid::grid_service_server::GridServiceServer;
use proto::user::user_service_client::UserServiceClient;
// Import server trait

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> { // Use Box<dyn Error>
    dotenv().ok();
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // --- Initialize Resources ---
    let db_pool = create_pool().await?;
    let redis_client = create_redis_client().await?;

    let user_service_url = env::var("USER_SERVICE_URL")
        .expect("USER_SERVICE_URL must be set in .env (e.g., localhost:50051)");

    info!("Grid-service WILL connect lazily to User-service at {}", user_service_url);

    let channel = Channel::from_shared(format!("http://{}", user_service_url))?
        .connect_lazy();

    let user_service_client = UserServiceClient::new(channel);
    info!("Grid-service client created (will connect on first use).");

    tokio::spawn(run_clock_ticker(db_pool.clone(), redis_client.clone()));
    
    // --- gRPC Server Setup ---
    let addr: SocketAddr = "0.0.0.0:50052".parse()?;
    let grid_service = MyGridService {
        redis_client,
        db_pool,
        user_service: user_service_client, // Corrected variable name
    };

    let svc = GridServiceServer::new(grid_service);

    info!("Grid Service listening on {}", addr);
    Server::builder()
        .add_service(svc)
        .serve(addr)
        .await?;

    Ok(())
}

/// This task runs in the background, calculating and publishing the
/// game time to all services via Redis.
async fn run_clock_ticker(db_pool: db::PgPool, redis_client: RedisClient) {
    info!("Clock Ticker: Booting...");

    // 1. Get the world start time
    let world_start_time = match get_world_start_time(&db_pool).await {
        Ok(start_time) => {
            info!("Clock Ticker: World start time loaded: {}", start_time);
            start_time
        },
        Err(e) => {
            error!("Clock Ticker: CRITICAL: Could not load world start time. Ticker is shutting down. {}", e);
            return;
        }
    };

    // 2. Set up the 10-second interval
    let mut interval = time::interval(Duration::from_secs(10));
    let mut redis_conn = match redis_client.get_multiplexed_async_connection().await {
        Ok(conn) => conn,
        Err(e) => {
            error!("Clock Ticker: CRITICAL: Failed to get Redis connection. Ticker is shutting down. {}", e);
            return;
        }
    };

    info!("Clock Ticker: Started. Ticking every 10 seconds.");
    loop {
        interval.tick().await;

        // 3. Calculate new time
        let world_time = calculate_world_time(world_start_time);

        let payload = match serde_json::to_string(&world_time) {
            Ok(p) => p,
            Err(e) => {
                error!("Clock Ticker: Failed to serialize world time: {}", e);
                continue;
            }
        };

        // 4. Publish to Redis
        let channel = redis_utils::WORLD_TIME_CHANNEL;
        if let Err(e) = redis_conn.publish::<_, _, ()>(channel, payload).await {
            error!("Clock Ticker: Failed to publish world time to Redis: {}", e);
            // Don't crash, just log and try again next tick
        }
    }
}

//
// use std::env;
// use std::net::SocketAddr;
//
// use dotenvy::dotenv;
// use redis::{AsyncCommands, Value};
// use redis::Client;
// use tonic::{transport::Server, Request, Response, Status, transport::Channel};
// use tracing::{error, info, Level};
// use tracing_subscriber::FmtSubscriber;
//
// use std::pin::Pin;
// use tokio::sync::mpsc;
// use tokio_stream::{wrappers::ReceiverStream, StreamExt};
// use futures_core::Stream;
//
// // Import the user service client
// use proto::user::user_service_client::UserServiceClient;
// use proto::user::{UseCardRequest, CardInventoryItem};
//
// // Import our grid service definitions
// use proto::grid::grid_service_server::{GridService, GridServiceServer};
// use proto::grid::{
//     place_card_response::Result as PlaceCardResult, GetWorldStateRequest, PlaceCardRequest,
//     PlaceCardResponse, Position, WorldUpdate, PlaceCardSuccess
// };
//
// use sqlx::{postgres::PgPoolOptions, PgPool};
//
// // --- 1. Define our Service Struct ---
// // This holds our state, like the Redis connection.
// #[derive(Clone)]
// pub struct MyGridService {
//     redis_client: Client,
//     db_pool: PgPool,
//     user_service: UserServiceClient<Channel>,
// }
//
// const COOLDOWN_SECONDS: i64 = 5; // 5 second cooldown
// fn get_cooldown_key(user_id: &str) -> String {
//     format!("cooldown:{}", user_id)
// }
//
// // --- 2. Implement the gRPC Trait for our Struct ---
// #[tonic::async_trait]
// impl GridService for MyGridService {
//     // This function implements the `PlaceCard` rpc
//     async fn place_card(
//         &self,
//         request: Request<PlaceCardRequest>,
//     ) -> Result<Response<PlaceCardResponse>, Status> {
//
//         let req = request.into_inner();
//         let pos = req.pos.clone().unwrap_or_default(); // Get position
//         let card_type = req.card.clone().unwrap_or_default().type_name;
//         let user_id = &req.user_id;
//
//         info!(
//             user_id = %req.user_id,
//             card = %card_type,
//             pos = ?pos,
//             "Processing PlaceCard request"
//         );
//
//         // --- 1. Check Inventory ---
//         // We must clone the gRPC client to use it
//         let mut user_service_client = self.user_service.clone();
//         let use_card_req = tonic::Request::new(UseCardRequest {
//             user_id: user_id.clone(),
//             card_type_id: card_type.clone(),
//         });
//
//         let updated_item = match user_service_client.use_card(use_card_req).await {
//             Ok(response) => {
//                 let res = response.into_inner();
//                 if !res.success {
//                     // This means user had 0 cards
//                     let err_msg = res.error.unwrap_or("Not enough cards".to_string());
//                     info!("UseCard failed for user {}: {}", user_id, err_msg);
//                     return Ok(Response::new(PlaceCardResponse {
//                         success: false,
//                         result: Some(PlaceCardResult::Error(err_msg)),
//                     }));
//                 }
//                 // If success, we continue...
//                 info!("Inventory check passed for user {}", user_id);
//                 res.updated_item
//             }
//             Err(e) => {
//                 // This is a gRPC or internal DB error in the user-service
//                 error!("gRPC call to user-service failed: {}", e);
//                 return Err(Status::internal("Failed to verify inventory"));
//             }
//         };
//
//         let mut redis_conn = self
//             .redis_client
//             .get_multiplexed_async_connection()
//             .await
//             .map_err(|e| {
//                 error!("Failed to get Redis connection: {}", e);
//                 Status::internal("Failed to connect to cache")
//             })?;
//
//         // --- 1. Check Cooldown ---
//         let cooldown_key = get_cooldown_key(user_id);
//         let redis_result: Value = redis_conn.exists(&cooldown_key).await.map_err(|e| {
//             error!("Redis EXISTS failed: {}", e);
//             Status::internal("Cache error")
//         })?;
//
//         if redis_result == Value::Int(1) {
//             info!("User {} is on cooldown", user_id);
//             // Send a *successful* gRPC response, but with the `error` field set
//             return Ok(Response::new(PlaceCardResponse {
//                 success: false,
//                 result: Some(PlaceCardResult::Error("On cooldown".to_string())),
//             }));
//         }
//
//         // --- 1. Save to Database ---
//         // We use `ON CONFLICT` to perform an "upsert":
//         // If a tile at (x, y, z) exists, UPDATE it.
//         // If not, INSERT it.
//         let db_result = sqlx::query!(
//             r#"
//             INSERT INTO world_tiles (x, y, z, element_type, last_updated)
//             VALUES ($1, $2, $3, $4, NOW())
//             ON CONFLICT (x, y, z) DO UPDATE
//             SET element_type = $4, last_updated = NOW()
//             "#,
//             pos.x,
//             pos.y,
//             pos.z,
//             card_type
//         )
//             .execute(&self.db_pool)
//             .await;
//
//         if let Err(e) = db_result {
//             error!("Failed to save tile to database: {}", e);
//             return Err(Status::internal("Failed to save world state"));
//         }
//
//         info!("Successfully saved tile to database");
//
//         // --- 3. Set Cooldown in Redis ---
//         // `SETEX` sets the key with an expiration in seconds
//         let _: () = redis_conn
//             .set_ex(&cooldown_key, "true", COOLDOWN_SECONDS as u64)
//             .await
//             .map_err(|e| {
//                 error!("Redis SETEX failed: {}", e);
//                 Status::internal("Cache error")
//             })?;
//         info!("Set cooldown for user {}", user_id);
//
//         // 4. Create the update message
//         let world_update = WorldUpdate {
//             pos: Some(Position { x: pos.x, y: pos.y, z: pos.z }),
//             new_element: card_type.clone(),
//         };
//
//         if let Err(e) = self.publish_world_update(world_update).await {
//             error!("Failed to publish world update: {}", e);
//             // Even if publish fails, the action *succeeded*, but we should log it
//             return Err(Status::internal("Failed to publish real-time update"));
//         }
//
//         // 5. Publish to Redis
//         info!("Successfully processed PlaceCard for user {}", user_id);
//         Ok(Response::new(PlaceCardResponse {
//             success: true,
//             result: Some(PlaceCardResult::SuccessData(PlaceCardSuccess {
//                 message: format!("Placed {} at [{}, {}, {}]", card_type, pos.x, pos.y, pos.z),
//                 cooldown_duration: COOLDOWN_SECONDS as i32,
//                 updated_item,
//             })),
//         }))
//     }
//
//     // --- This type alias is required for gRPC streaming ---
//     type GetWorldStateStream =
//         Pin<Box<dyn Stream<Item = Result<WorldUpdate, Status>> + Send + Sync + 'static>>;
//
//     // Implement the GetWorldState RPC
//     async fn get_world_state(
//         &self,
//         _request: Request<GetWorldStateRequest>,
//     ) -> Result<Response<Self::GetWorldStateStream>, Status> {
//         info!("Client requested entire world state");
//
//         // Create an in-memory channel to bridge our database query
//         // with the gRPC response stream.
//         let (tx, rx) = mpsc::channel(128);
//
//         // Get a clone of the pool to move into the async task
//         let db_pool = self.db_pool.clone();
//
//         tokio::spawn(async move {
//             // Fetch all tiles from the database.
//             // .fetch() returns a stream of results.
//             let mut stream = sqlx::query!(
//                 "SELECT x, y, z, element_type FROM world_tiles"
//             )
//                 .fetch(&db_pool);
//
//             // Loop over the stream
//             while let Some(row_result) = stream.next().await {
//                 match row_result {
//                     Ok(row) => {
//                         // Convert the DB row into a WorldUpdate message
//                         let world_update = WorldUpdate {
//                             pos: Some(Position {
//                                 x: row.x,
//                                 y: row.y,
//                                 z: row.z,
//                             }),
//                             new_element: row.element_type,
//                         };
//
//                         // Send the message into the gRPC stream
//                         if tx.send(Ok(world_update)).await.is_err() {
//                             // Client disconnected, stop streaming
//                             info!("Client disconnected, stopping world state stream");
//                             break;
//                         }
//                     }
//                     Err(e) => {
//                         error!("Failed to fetch row from database: {}", e);
//                         // Send an error into the stream
//                         if tx.send(Err(Status::internal("Database query error"))).await.is_err() {
//                             break; // Client disconnected
//                         }
//                     }
//                 }
//             }
//             info!("World state stream finished");
//         });
//
//         // Return the *receiving* end of the channel as the response.
//         // The server will stream messages as they are sent to `tx`.
//         let output_stream = ReceiverStream::new(rx.into());
//         Ok(Response::new(Box::pin(output_stream)))
//     }
// }
//
// impl MyGridService {
//     /// Helper function to publish a WorldUpdate to Redis
//     async fn publish_world_update(&self, update: WorldUpdate) -> anyhow::Result<()> {
//         // Serialize our `WorldUpdate` (which is a proto struct) into a JSON string.
//         // The client will parse this JSON.
//         let payload = serde_json::to_string(&update)?;
//
//         // Get a connection from the client pool
//         let mut conn = self.redis_client.get_multiplexed_async_connection().await?;
//
//         // Publish asynchronously
//         conn.publish::<_, _, ()>("world-updates", payload).await?;
//
//
//         Ok(())
//     }
// }
//
// // --- 3. The `main` function to run the server ---
// #[tokio::main]
// async fn main() -> anyhow::Result<()> {
//     // Load .env file
//     dotenv().ok();
//
//     // Initialize tracing (logging)
//     let subscriber = FmtSubscriber::builder()
//         .with_max_level(Level::INFO)
//         .finish();
//     tracing::subscriber::set_global_default(subscriber)?;
//
//     // --- Database Connection
//     let database_url = env::var("DATABASE_URL")?;
//     info!("Connecting to Database at {}", database_url);
//     let db_pool = PgPoolOptions::new()
//         .max_connections(10)
//         .connect(&database_url)
//         .await?;
//     info!("Database connection pool established.");
//
//     // --- User Service gRPC Client Connection ---
//     let user_service_url = env::var("GRID_USER_SERVICE_URL")?;
//     info!("Connecting to User Service at {}", user_service_url);
//     let user_service =
//         UserServiceClient::connect(format!("http://{}", user_service_url)).await?;
//     info!("Connected to User Service");
//
//     // --- Redis Connection ---
//     let redis_url = env::var("GRID_REDIS_URL")
//         .expect("GRID_REDIS_URL must be set in .env");
//
//     info!("Connecting to Redis at {}", redis_url);
//     let redis_client = Client::open(redis_url)?;
//     // Test connection
//     let mut conn = redis_client
//         .get_multiplexed_async_connection()
//         .await?;
//     let _: () = redis::cmd("PING").query_async(&mut conn).await?;
//     info!("Connected to Redis");
//
//     // --- gRPC Server Setup ---
//     let addr: SocketAddr = "0.0.0.0:50052".parse()?; // Port 50052
//     let grid_service = MyGridService {
//         redis_client,
//         db_pool,
//         user_service,
//     };
//
//     let svc = GridServiceServer::new(grid_service);
//
//     info!("Grid Service listening on {}", addr);
//
//     Server::builder()
//         .add_service(svc)
//         .serve(addr)
//         .await?;
//
//     Ok(())
// }