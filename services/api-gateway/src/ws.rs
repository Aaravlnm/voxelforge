use crate::state::AppState; // Use AppState
use crate::auth::{AuthQuery}; // Use auth module
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Query, State, WebSocketUpgrade,
    },
    http::StatusCode,
    response::IntoResponse,
};
use futures_util::{sink::SinkExt, stream::StreamExt};
use proto::grid::GetWorldStateRequest; // Keep needed proto imports
use tokio::{sync::mpsc, time::{timeout, Duration}};
use tracing::{error, info, warn};
use crate::auth::validate_token;
use crate::redis_utils;
// Keep tracing

// --- Message Enums ---
#[derive(serde::Serialize)]
#[serde(tag = "type")]
pub enum ServerMessage { // Make pub
    #[serde(rename = "world_update")]
    WorldUpdate(proto::grid::WorldUpdate),
    #[serde(rename = "action_success")]
    ActionSuccess(proto::grid::PlaceCardSuccess),
    #[serde(rename = "error")]
    Error { message: String },
    #[serde(rename = "time_update")]
    TimeUpdate(proto::common::WorldTime)
}

#[derive(serde::Deserialize)]
#[serde(tag = "action")]
pub enum ClientMessage { // Make pub
    #[serde(rename = "place_card")]
    PlaceCard {
        card_type: String,

        logical_pos: proto::common::Position, // We can deserialize directly into the proto type
        offset: [f32; 3], // [x, y, z]
        rotation: f32,
        slot_index: i32,
    },
}

// --- WebSocket Handlers ---

pub async fn websocket_handler( // Make pub
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Query(query): Query<AuthQuery>,
) -> impl IntoResponse {
    info!("New WebSocket connection attempt");
    // --- Authenticate the token ---
    let user_id = match validate_token(&query.token) {
        Ok(id) => {
            info!("WebSocket token validated for user_id: {}", id);
            id
        }
        Err(err_msg) => {
            warn!("WebSocket auth failed: {}", err_msg);
            // Return a 401 Unauthorized response *instead* of upgrading
            return (StatusCode::UNAUTHORIZED, err_msg).into_response();
        }
    };
    // `on_upgrade` is required to finalize the handshake
    ws.on_upgrade(move |socket| handle_socket(socket, state, user_id))
}

// Keep handle_socket private to this module
async fn handle_socket(mut socket: WebSocket, state: AppState, user_id: String) {
    info!("WebSocket connection established for user: {}", user_id);
    let (tx, mut rx) = mpsc::channel::<Message>(100);

    // --- Redis Pub/Sub to Client ---
    let redis_client = state.redis_client.clone();
    let redis_tx = tx.clone();
    let world_task = tokio::spawn(async move {
        let mut pubsub_conn = redis_client
            .get_async_pubsub()
            .await
            .expect("Failed to get Redis Pub/Sub connection");

        pubsub_conn.subscribe("world-updates").await.unwrap();
        let mut pubsub_stream = pubsub_conn.on_message();

        while let Some(msg) = pubsub_stream.next().await {
            let payload: String = msg.get_payload().unwrap_or_default();
            info!("Redis Pub/Sub: Got world update: {}", payload);

            // Attempt to parse the payload from Redis
            match serde_json::from_str::<proto::grid::WorldUpdate>(&payload) {
                Ok(world_update) => {
                    // Wrap it in our ServerMessage
                    let server_msg = ServerMessage::WorldUpdate(world_update);
                    // Re-serialize for the client
                    let json_payload = serde_json::to_string(&server_msg).unwrap();

                    if redis_tx.send(Message::Text(json_payload.into())).await.is_err() {
                        warn!("Client disconnected. Closing Redis task.");
                        break;
                    }
                }
                Err(e) => {
                    warn!("Redis: Failed to parse WorldUpdate JSON: {}", e);
                }
            }
        }
    });

    let redis_client_time = state.redis_client.clone();
    let time_tx = tx.clone();
    let time_task = tokio::spawn(async move {
        let mut pubsub_conn = redis_client_time
            .get_async_pubsub()
            .await
            .expect("Failed to get Redis Pub/Sub connection for time");

        // Subscribe to the new channel from grid-service
        pubsub_conn.subscribe(redis_utils::WORLD_TIME_CHANNEL).await.unwrap();
        let mut pubsub_stream = pubsub_conn.on_message();

        while let Some(msg) = pubsub_stream.next().await {
            let payload: String = msg.get_payload().unwrap_or_default();
            match serde_json::from_str::<proto::common::WorldTime>(&payload) {
                Ok(world_time) => {
                    let server_msg = ServerMessage::TimeUpdate(world_time);
                    let json_payload = serde_json::to_string(&server_msg).unwrap();
                    if time_tx.send(Message::Text(json_payload.into())).await.is_err() {
                        warn!("Client disconnected. Closing Time task.");
                        break;
                    }
                }
                Err(e) => warn!("Redis: Failed to parse WorldTime JSON: {}", e),
            }
        }
    });

    // --- Load Initial World State ---
    let mut grid_client_load = state.grid_service_client.clone();
    let load_tx = tx.clone();
    let snapshot_task = tokio::spawn(async move {
        info!("Requesting world state...");
        let request = tonic::Request::new(GetWorldStateRequest {});
        match grid_client_load.get_world_state(request).await {
            Ok(response) => {
                let mut stream = response.into_inner();
                while let Some(world_update_result) = stream.next().await {
                    match world_update_result {
                        Ok(world_update) => {
                            let server_msg = ServerMessage::WorldUpdate(world_update);
                            match serde_json::to_string(&server_msg) {
                                Ok(json) => if load_tx.send(Message::Text(json.into())).await.is_err() { break; },
                                Err(e) => error!("Failed to serialize WorldUpdate: {}", e),
                            }
                        }
                        Err(e) => error!("Error in world state stream: {}", e),
                    }
                }
            }
            Err(e) => error!("Failed to get world state: {}", e),
        }
    });

    // Own both directions of the socket in one loop. In particular, a
    // received close frame must be flushed before the transport is dropped.
    let grid_client_place = state.grid_service_client.clone();
    let response_tx = tx.clone();
    let io_timeout = Duration::from_secs(5);
    loop {
        let msg = tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(msg)) => msg,
                _ => break,
            },
            outgoing = rx.recv() => {
                let Some(msg) = outgoing else { break; };
                if !matches!(timeout(io_timeout, socket.send(msg)).await, Ok(Ok(()))) {
                    break;
                }
                continue;
            }
        };
        match msg {
            Message::Text(text) => {
                match serde_json::from_str::<ClientMessage>(&text) {
                    Ok(ClientMessage::PlaceCard { logical_pos, card_type, offset, rotation, slot_index }) => {
                        let request = tonic::Request::new(proto::grid::PlaceCardRequest {
                            user_id: user_id.clone(),
                            card: Some(proto::common::CardType { type_name: card_type }),
                            logical_pos: Some(logical_pos),
                            offset_x: offset[0],
                            offset_y: offset[1],
                            offset_z: offset[2],
                            rotation_y: rotation,
                            slot_index,
                        });
                        let mut client = grid_client_place.clone();
                        let tx = response_tx.clone();
                        tokio::spawn(async move {
                            match client.place_card(request).await {
                                Ok(response) => {
                                    let res = response.into_inner();
                                    let server_msg = if res.success {
                                        res.result.and_then(|r| match r {
                                            proto::grid::place_card_response::Result::SuccessData(d) => Some(ServerMessage::ActionSuccess(d)),
                                            _ => None,
                                        })
                                    } else {
                                        res.result.and_then(|r| match r {
                                            proto::grid::place_card_response::Result::Error(e) => Some(ServerMessage::Error{message: e}),
                                            _ => None,
                                        })
                                    };
                                    if let Some(msg) = server_msg {
                                        let json = serde_json::to_string(&msg).unwrap(); // Handle error
                                        let _ = tx.send(Message::Text(json.into())).await;
                                    }
                                }
                                Err(_e) => {
                                    let server_msg = ServerMessage::Error{message: "Internal server error".to_string()};
                                    let json = serde_json::to_string(&server_msg).unwrap(); // Handle error
                                    let _ = tx.send(Message::Text(json.into())).await;
                                }
                            }
                        });
                    }
                    Err(e) => warn!("Failed to parse client message: {}", e),
                }
            }
            Message::Close(_) => {
                // Tungstenite queues the close reply on read; flushing sends
                // it before we drop the connection.
                let _ = timeout(io_timeout, socket.flush()).await;
                break;
            }
            Message::Ping(_) => {
                // The protocol implementation queues the automatic pong.
                if !matches!(timeout(io_timeout, socket.flush()).await, Ok(Ok(()))) {
                    break;
                }
            }
            _ => {}
        }
    }

    // Redis subscriptions can otherwise keep a channel and socket alive
    // indefinitely after disconnect. Cancel and join connection-local tasks.
    world_task.abort();
    time_task.abort();
    snapshot_task.abort();
    let _ = tokio::join!(world_task, time_task, snapshot_task);
    info!("Closing client connection handling for user: {}", user_id);
}