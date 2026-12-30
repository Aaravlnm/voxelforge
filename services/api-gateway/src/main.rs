use std::net::SocketAddr;
use axum::{routing::{get, post}, Router};
use dotenvy::dotenv;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

// Declare modules
mod state;
mod auth;
mod grpc_clients;
mod redis_utils;
mod handlers;
mod ws;

// Import necessary items from modules
use state::AppState;
use grpc_clients::{create_user_service_client, create_grid_service_client};
use redis_utils::create_redis_client;
use handlers::*; // Import all handlers
use ws::websocket_handler; // Import WS handler

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> { // Use Box<dyn Error>
    dotenv().ok();
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // --- Initialize Resources ---
    let user_service_client = create_user_service_client().await?;
    let grid_service_client = create_grid_service_client().await?;
    let redis_client = create_redis_client().await?;

    // --- Create State ---
    let app_state = AppState {
        user_service_client,
        grid_service_client,
        redis_client,
    };

    // --- Build Router ---
    let app = Router::new()
        .route("/", get(health_check))
        .route("/ws", get(websocket_handler))
        .route("/api/register", post(register_handler))
        .route("/api/login", post(login_handler))
        .route("/api/rewards/claim", post(claim_rewards_handler))
        .route("/api/cards", get(get_cards_handler))
        .route("/api/shop/buy", post(buy_card_handler))
        .route("/api/game-state", get(get_initial_game_state_handler))
        .route("/api/inventory/move", post(move_inventory_item_handler))
        .route("/api/position", post(update_position_handler))
        .route("/api/spawn", get(get_spawn_handler))
        .with_state(app_state); // Apply state

    // --- Run Server ---
    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    info!("API Gateway listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

// use std::env;
// use std::net::SocketAddr;
// use tokio::sync::mpsc;
// use axum::{extract::{
//         ws::{Message, WebSocket},
//         State, WebSocketUpgrade, Query,
//     },
//     http::StatusCode, response::IntoResponse, routing::{get, post}, Json, Router
// };
// use axum_extra::TypedHeader;
// use axum_extra::headers::{Authorization, authorization::Bearer};
// use dotenvy::dotenv;
// use futures_util::{SinkExt, StreamExt};
// use jsonwebtoken::{decode, DecodingKey, Validation};
// use once_cell::sync::Lazy;
// use proto::{
//     grid::grid_service_client::GridServiceClient,
//     grid::GetWorldStateRequest,
//     user::user_service_client::UserServiceClient,
//     user::{GetCardInventoryRequest, LoginRequest, RegisterRequest, ClaimRewardsRequest,
//            GetCurrencyInventoryRequest, GetUnclaimedRewardsRequest, BuyCardRequest, GetCardDefinitionsRequest,
//     },
// };
//
// use tonic::transport::Channel;
// use tracing::{error, info, warn, Level};
// use tracing_subscriber::FmtSubscriber;
//
//
// // --- Define Server-to-Client Messages ---
// // We will wrap all messages to the client in this enum
// // so the client can easily parse them.
// #[derive(serde::Serialize)]
// #[serde(tag = "type")] // e.g., {"type": "world_update", ...} or {"type": "error", ...}
// enum ServerMessage<'a> {
//     #[serde(rename = "world_update")]
//     WorldUpdate(&'a proto::grid::WorldUpdate),
//
//     #[serde(rename = "action_success")]
//     ActionSuccess(&'a proto::grid::PlaceCardSuccess),
//
//     #[serde(rename = "error")]
//     Error { message: String },
// }
//
// #[derive(serde::Deserialize)]
// struct BuyCardBody {
//     card_type_id: String,
//     quantity: i32,
// }
//
// // --- 1. JWT & Auth Structs ---
//
// static JWT_SECRET: Lazy<String> =
//     Lazy::new(|| env::var("JWT_SECRET").expect("JWT_SECRET must be set in .env"));
//
// // This struct *must* match the one in user-service
// #[derive(serde::Deserialize, Clone)]
// struct TokenClaims {
//     sub: String, // This is the user_id
//     exp: i64,
// }
//
// // Struct to deserialize the ws:// query parameter
// #[derive(serde::Deserialize)]
// struct AuthQuery {
//     token: String,
// }
//
// // --- 2. Client-Facing Messages ---
//
// #[derive(serde::Deserialize)]
// #[serde(tag = "action")] // e.g., {"action": "place_card", ...}
// enum ClientMessage {
//     #[serde(rename = "place_card")]
//     PlaceCard {
//         card_type: String,
//         x: i32,
//         y: i32,
//         z: i32,
//     },
//     // We can add more actions here later, like "chat", "move"
// }
//
// // Structs for our HTTP API request bodies
// #[derive(serde::Deserialize)]
// struct RegisterBody {
//     username: String,
//     password: String,
// }
//
// #[derive(serde::Deserialize)]
// struct LoginBody {
//     username: String,
//     password: String,
// }
//
// // --- 2. Define our Application State ---
// #[derive(Clone)]
// struct AppState {
//     user_service_client: UserServiceClient<Channel>,
//     grid_service_client: GridServiceClient<Channel>,
//     redis_client: redis::Client,
// }
//
// // --- 3. The `main` function ---
// #[tokio::main]
// async fn main() -> anyhow::Result<()> {
//     // --- Boilerplate Setup ---
//     dotenv().ok();
//     let subscriber = FmtSubscriber::builder()
//         .with_max_level(Level::INFO)
//         .finish();
//     tracing::subscriber::set_global_default(subscriber)?;
//
//     // --- Service Connections ---
//
//     // User Service gRPC Client
//     let user_service_url = env::var("USER_SERVICE_URL")?;
//     info!("Connecting to User Service at {}", user_service_url);
//     let user_service_client =
//         UserServiceClient::connect(format!("http://{}", user_service_url)).await?;
//     info!("Connected to User Service");
//
//     // Grid Service gRPC Client
//     let grid_service_url = env::var("GRID_SERVICE_URL")?;
//     info!("Connecting to Grid Service at {}", grid_service_url);
//     let grid_service_client =
//         GridServiceClient::connect(format!("http://{}", grid_service_url)).await?;
//     info!("Connected to Grid Service");
//
//     // Redis Client
//     let redis_url = env::var("REDIS_URL")?;
//     info!("Connecting to Redis at {}", redis_url);
//     let redis_client = redis::Client::open(redis_url)?;
//     // Test connection
//     let mut conn = redis_client
//         .get_multiplexed_async_connection()
//         .await?;
//     let _: () = redis::cmd("PING").query_async(&mut conn).await?;
//     info!("Connected to Redis");
//
//     // --- State and Router ---
//     let app_state = AppState {
//         user_service_client,
//         grid_service_client,
//         redis_client,
//     };
//
//     let app = Router::new()
//         .route("/", get(health_check))
//         .route("/ws", get(websocket_handler)) // Our WebSocket endpoint
//         .route("/api/register", post(register_handler))
//         .route("/api/inventory", get(get_inventory_handler))
//         .route("/api/login", post(login_handler))
//         .route("/api/currency", get(get_currency_handler))
//         .route("/api/rewards", get(get_rewards_handler))
//         .route("/api/rewards/claim", post(claim_rewards_handler))
//         .route("/api/cards", get(get_cards_handler)) // List cards for shop
//         .route("/api/shop/buy", post(buy_card_handler))
//         .with_state(app_state);
//
//     let addr: SocketAddr = "0.0.0.0:8080".parse()?;
//     info!("API Gateway listening on {}", addr);
//
//     let listener = tokio::net::TcpListener::bind(addr).await?;
//     axum::serve(listener, app.into_make_service()).await?;
//
//     Ok(())
// }
//
// // --- 4. HTTP Route Handlers ---
//
// async fn register_handler(
//     State(state): State<AppState>,
//     Json(body): Json<RegisterBody>,
// ) -> impl IntoResponse {
//     info!("HTTP: Register request for {}", body.username);
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(RegisterRequest {
//         username: body.username,
//         password: body.password,
//     });
//
//     match client.register(request).await {
//         Ok(response) => (StatusCode::CREATED, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC Register error: {}", status.message());
//             let http_status = match status.code() {
//                 tonic::Code::AlreadyExists => StatusCode::CONFLICT,
//                 _ => StatusCode::INTERNAL_SERVER_ERROR,
//             };
//             (http_status, status.message().to_string()).into_response()
//         }
//     }
// }
//
// async fn login_handler(
//     State(state): State<AppState>,
//     Json(body): Json<LoginBody>,
// ) -> impl IntoResponse {
//     info!("HTTP: Login request for {}", body.username);
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(LoginRequest {
//         username: body.username,
//         password: body.password,
//     });
//
//     match client.login(request).await {
//         Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC Login error: {}", status.message());
//             let http_status = match status.code() {
//                 tonic::Code::NotFound | tonic::Code::Unauthenticated => StatusCode::UNAUTHORIZED,
//                 tonic::Code::InvalidArgument => StatusCode::BAD_REQUEST,
//                 _ => StatusCode::INTERNAL_SERVER_ERROR,
//             };
//             (http_status, status.message().to_string()).into_response()
//         }
//     }
// }
//
// /**
//  * Gets the player's "wallet" (e.g., Common: 100)
//  */
// async fn get_currency_handler(
//     State(state): State<AppState>,
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
// ) -> impl IntoResponse {
//     let user_id = match validate_token(auth.token()) {
//         Ok(id) => id,
//         Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
//     };
//     info!("HTTP: GetCurrency request for user: {}", user_id);
//
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(GetCurrencyInventoryRequest { user_id });
//
//     match client.get_currency_inventory(request).await {
//         Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC GetCurrency error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }
//
// /**
//  * Gets a list of rewards the player has not claimed yet.
//  */
// async fn get_rewards_handler(
//     State(state): State<AppState>,
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
// ) -> impl IntoResponse {
//     let user_id = match validate_token(auth.token()) {
//         Ok(id) => id,
//         Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
//     };
//     info!("HTTP: GetRewards request for user: {}", user_id);
//
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(GetUnclaimedRewardsRequest { user_id });
//
//     match client.get_unclaimed_rewards(request).await {
//         Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC GetRewards error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }
//
// /**
//  * Claims all available rewards for the player.
//  */
// async fn claim_rewards_handler(
//     State(state): State<AppState>,
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
// ) -> impl IntoResponse {
//     let user_id = match validate_token(auth.token()) {
//         Ok(id) => id,
//         Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
//     };
//     info!("HTTP: ClaimRewards request for user: {}", user_id);
//
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(ClaimRewardsRequest { user_id });
//
//     match client.claim_rewards(request).await {
//         Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC ClaimRewards error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }
//
// async fn get_inventory_handler(
//     State(state): State<AppState>,
//     // This axum extractor automatically finds the `Authorization: Bearer <token>`
//     // header and gives us an error if it's missing or malformed.
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
// ) -> impl IntoResponse {
//
//     // 1. Validate the token (reusing our existing function)
//     let user_id = match validate_token(auth.token()) {
//         Ok(id) => id,
//         Err(err_msg) => {
//             warn!("HTTP /api/inventory auth failed: {}", err_msg);
//             return (StatusCode::UNAUTHORIZED, err_msg).into_response();
//         }
//     };
//
//     info!("HTTP: GetInventory request for user: {}", user_id);
//
//     // 2. Call the gRPC service
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(GetCardInventoryRequest {
//         user_id, // Pass the validated user_id
//     });
//
//     match client.get_card_inventory(request).await {
//         Ok(response) => {
//             // Return the list of {card_type_id, quantity} as JSON
//             (StatusCode::OK, Json(response.into_inner())).into_response()
//         }
//         Err(status) => {
//             error!("gRPC GetInventory error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }
//
// async fn health_check() -> (StatusCode, &'static str) {
//     (StatusCode::OK, "API Gateway is running")
// }
//
// async fn websocket_handler(
//     ws: WebSocketUpgrade,
//     State(state): State<AppState>,
//     Query(query): Query<AuthQuery>,
// ) -> impl IntoResponse {
//     info!("New WebSocket connection attempt");
//     // --- Authenticate the token ---
//     let user_id = match validate_token(&query.token) {
//         Ok(id) => {
//             info!("WebSocket token validated for user_id: {}", id);
//             id
//         }
//         Err(err_msg) => {
//             warn!("WebSocket auth failed: {}", err_msg);
//             // Return a 401 Unauthorized response *instead* of upgrading
//             return (StatusCode::UNAUTHORIZED, err_msg).into_response();
//         }
//     };
//     // `on_upgrade` is required to finalize the handshake
//     ws.on_upgrade(move |socket| handle_socket(socket, state, user_id))
// }
//
// fn validate_token(token: &str) -> Result<String, String> {
//     let key = DecodingKey::from_secret(JWT_SECRET.as_bytes());
//     let validation = Validation::default();
//
//     match decode::<TokenClaims>(token, &key, &validation) {
//         Ok(token_data) => Ok(token_data.claims.sub), // Return the user_id
//         Err(e) => Err(format!("Token validation error: {}", e)),
//     }
// }
//
// // --- 5. The Core WebSocket Logic ---
// async fn handle_socket(socket: WebSocket, state: AppState, user_id: String) {
//     info!("WebSocket connection established");
//
//     // Split the socket into a sender and receiver
//     let (ws_sender, mut ws_receiver) = socket.split();
//
//     // Create an in-memory channel to safely share the WebSocket sender
//     // across multiple tasks (Redis task, gRPC load task, etc.)
//     let (tx, mut rx) = mpsc::channel::<Message>(100);
//
//     // --- Task 1: WebSocket Sender ---
//     // This task just reads from the in-memory channel and sends
//     // messages down the WebSocket.
//     tokio::spawn(async move {
//         // We wrap the sender in an Option to `take` it once,
//         // preventing multiple tasks from trying to send simultaneously.
//         let mut sender = Some(ws_sender);
//         while let Some(msg) = rx.recv().await {
//             if let Some(s) = sender.as_mut() {
//                 if s.send(msg).await.is_err() {
//                     // Client disconnected
//                     warn!("Client disconnected. Closing sender task.");
//                     sender.take(); // `take` marks it as None
//                     break;
//                 }
//             } else {
//                 break; // Sender was already closed
//             }
//         }
//     });
//
//     // --- Task 2: Redis Pub/Sub to Client ---
//     // (Unchanged, but now sends to the `tx` channel instead of directly)
//     let redis_client = state.redis_client.clone();
//     let redis_tx = tx.clone(); // Clone channel transmitter
//     tokio::spawn(async move {
//         let mut pubsub_conn = redis_client
//             .get_async_pubsub()
//             .await
//             .expect("Failed to get Redis Pub/Sub connection");
//
//         pubsub_conn.subscribe("world-updates").await.unwrap();
//         let mut pubsub_stream = pubsub_conn.on_message();
//
//         while let Some(msg) = pubsub_stream.next().await {
//             let payload: String = msg.get_payload().unwrap_or_default();
//             info!("Redis Pub/Sub: Got world update: {}", payload);
//
//             // Attempt to parse the payload from Redis
//             match serde_json::from_str::<proto::grid::WorldUpdate>(&payload) {
//                 Ok(world_update) => {
//                     // Wrap it in our ServerMessage
//                     let server_msg = ServerMessage::WorldUpdate(&world_update);
//                     // Re-serialize for the client
//                     let json_payload = serde_json::to_string(&server_msg).unwrap();
//
//                     if redis_tx.send(Message::Text(json_payload.into())).await.is_err() {
//                         warn!("Client disconnected. Closing Redis task.");
//                         break;
//                     }
//                 }
//                 Err(e) => {
//                     warn!("Redis: Failed to parse WorldUpdate JSON: {}", e);
//                 }
//             }
//         }
//     });
//
//     // --- Task 3: Load Initial World State ---
//     let mut grid_client_load = state.grid_service_client.clone();
//     let load_tx = tx.clone();
//     tokio::spawn(async move {
//         info!("Requesting world state from grid-service...");
//         let request = tonic::Request::new(GetWorldStateRequest {});
//
//         // Call the gRPC stream
//         match grid_client_load.get_world_state(request).await {
//             Ok(response) => {
//                 let mut stream = response.into_inner();
//                 info!("Receiving world state stream...");
//
//                 // Loop over the stream
//                 while let Some(world_update_result) = stream.next().await {
//                     match world_update_result {
//                         Ok(world_update) => {
//                             // Wrap it in our ServerMessage
//                             let server_msg = ServerMessage::WorldUpdate(&world_update);
//
//                             match serde_json::to_string(&server_msg) {
//                                 Ok(json_payload) => {
//                                     // Send this tile to the client
//                                     if load_tx.send(Message::Text(json_payload.into())).await.is_err() {
//                                         warn!("Client disconnected during world state load.");
//                                         break; // Stop streaming
//                                     }
//                                 }
//                                 Err(e) => error!("Failed to serialize WorldUpdate: {}", e),
//                             }
//                         }
//                         Err(e) => error!("Error in world state stream: {}", e),
//                     }
//                 }
//                 info!("World state stream finished.");
//             }
//             Err(e) => {
//                 error!("Failed to get world state: {}", e);
//                 // Tell the client something went wrong (optional)
//                 let _ = load_tx.send(Message::Text(
//                     r#"{"error": "Failed to load world state"}"#.to_string().into()
//                 )).await;
//             }
//         }
//     });
//
//     // --- Task 4: Client to gRPC  ---
//     // (This task listens for INCOMING messages from the client)
//     let mut grid_client_place = state.grid_service_client.clone();
//     let response_tx = tx.clone(); // Channel to send responses (like errors) back
//     while let Some(Ok(msg)) = ws_receiver.next().await {
//         match msg {
//             Message::Text(text) => {
//                 info!("Client WS: Received message: {}", text);
//                 match serde_json::from_str::<ClientMessage>(&text) {
//                     Ok(client_msg) => match client_msg {
//                         ClientMessage::PlaceCard { card_type, x, y, z } => {
//                             let request = tonic::Request::new(proto::grid::PlaceCardRequest {
//                                 user_id: user_id.clone(),
//                                 card: Some(proto::grid::CardType { type_name: card_type }),
//                                 pos: Some(proto::grid::Position { x, y, z }),
//                             });
//                             // We need to clone these for the async task
//                             let mut client = grid_client_place.clone();
//                             let tx = response_tx.clone();
//
//                             // Spawn a new task to handle this one request
//                             tokio::spawn(async move {
//                                 match client.place_card(request).await {
//                                     Ok(response) => {
//                                         let res = response.into_inner();
//                                         // Check if the grid-service reported an error
//                                         if res.success {
//                                             if let Some(proto::grid::place_card_response::Result::SuccessData(success_data)) = res.result {
//                                                 // Send this error back to *this* client
//                                                 let server_msg = ServerMessage::ActionSuccess(&success_data);
//                                                 let json_payload = serde_json::to_string(&server_msg).unwrap();
//                                                 if tx.send(Message::Text(json_payload.into())).await.is_err() {
//                                                     warn!("Client disconnected before error could be sent.");
//                                                 }
//                                             }
//                                         } else {
//                                             if let Some(proto::grid::place_card_response::Result::Error(err_msg)) = res.result {
//                                                 info!("Grid-service error: {}", err_msg);
//                                                 let server_msg = ServerMessage::Error { message: err_msg };
//                                                 let json_payload = serde_json::to_string(&server_msg).unwrap();
//                                                 if tx.send(Message::Text(json_payload.into())).await.is_err() {
//                                                     warn!("Client disconnected before error could be sent.");
//                                                 }
//                                             }
//                                         }
//                                         // If it was a success, we don't do anything.
//                                         // The success will be broadcast to everyone via Redis.
//                                     }
//                                     Err(e) => {
//                                         error!("gRPC call to grid-service failed: {}", e);
//                                         // Send a generic error back to *this* client
//                                         let server_msg = ServerMessage::Error { message: "Internal server error".to_string() };
//                                         let json_payload = serde_json::to_string(&server_msg).unwrap();
//                                         let _ = tx.send(Message::Text(json_payload.into())).await;
//                                     }
//                                 }
//                             });
//                         }
//                     },
//                     Err(e) => warn!("Failed to parse client message: {}", e),
//                 }
//             }
//             Message::Close(_) => {
//                 info!("Client disconnected (received Close frame)");
//                 break;
//             }
//             _ => {}
//         }
//     }
//
//     info!("Closing client connection handling.");
// }
//
// /**
//  * Gets the list of all defined cards (for the shop UI)
//  */
// async fn get_cards_handler(State(state): State<AppState>) -> impl IntoResponse {
//     info!("HTTP: GetCards request");
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(GetCardDefinitionsRequest {});
//
//     match client.get_card_definitions(request).await {
//         Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
//         Err(status) => {
//             error!("gRPC GetCardDefinitions error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }
//
// /**
//  * Handles a player buying a card from the shop.
//  */
// async fn buy_card_handler(
//     State(state): State<AppState>,
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
//     Json(body): Json<BuyCardBody>,
// ) -> impl IntoResponse {
//     let user_id = match validate_token(auth.token()) {
//         Ok(id) => id,
//         Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
//     };
//     info!("HTTP: BuyCard request from user {}: {}x {}", user_id, body.quantity, body.card_type_id);
//
//     let mut client = state.user_service_client.clone();
//     let request = tonic::Request::new(BuyCardRequest {
//         user_id,
//         card_type_id: body.card_type_id,
//         quantity: body.quantity,
//     });
//
//     match client.buy_card(request).await {
//         Ok(response) => {
//             let res = response.into_inner();
//             if !res.success {
//                 // Specific error from user-service (e.g., "Not enough currency")
//                 (StatusCode::BAD_REQUEST, Json(res)).into_response()
//             } else {
//                 // Success
//                 (StatusCode::OK, Json(res)).into_response()
//             }
//         }
//         Err(status) => {
//             // Internal gRPC or DB error
//             error!("gRPC BuyCard error: {}", status.message());
//             (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
//         }
//     }
// }