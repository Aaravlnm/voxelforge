use crate::state::AppState; // Use AppState from state module
use crate::auth::validate_token; // Use auth module for validation
use axum::{
    extract::{State, Json, Query},
    http::StatusCode,
    response::{IntoResponse}
};
use axum_extra::TypedHeader;
use axum_extra::headers::{Authorization, authorization::Bearer};
use serde::Deserialize; // Keep Deserialize
use tracing::{info, error, warn}; // Keep tracing

// Import necessary proto messages
use proto::user::{
    RegisterRequest, LoginRequest, ClaimRewardsRequest, GetCardDefinitionsRequest, BuyCardRequest,
    UpdateUserPositionRequest, GetInitialGameStateRequest, MoveItemRequest,
};
use proto::grid::GetSafeSpawnPositionRequest;
use proto::common::Position;

// --- Request Body Structs ---
#[derive(Deserialize)]
pub struct RegisterBody {
    username: String,
    password: String,
}

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
}

#[derive(Deserialize)]
pub struct BuyCardBody {
    card_type_id: String,
    quantity: i32,
}

#[derive(Deserialize)]
pub struct MoveItemBody {
    from_slot: i32,
    to_slot: i32,
}

#[derive(Deserialize)]
pub struct UpdatePositionBody {
    x: i32,
    y: i32,
    z: i32,
}

#[derive(Deserialize)]
pub struct AuthTokenQuery {
    token: Option<String>,
}

// --- Route Handlers ---

pub async fn health_check() -> (StatusCode, &'static str) {
    (StatusCode::OK, "API Gateway is running")
}

// This handler replaces all the old inventory/currency/reward GETs
pub async fn get_initial_game_state_handler(
    State(state): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
) -> impl IntoResponse {
    let user_id = match validate_token(auth.token()) {
        Ok(id) => id,
        Err(err_msg) => {
            warn!("HTTP /api/game-state auth failed: {}", err_msg);
            return (StatusCode::UNAUTHORIZED, err_msg).into_response();
        }
    };
    info!("HTTP: GetInitialGameState request for user: {}", user_id);

    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(GetInitialGameStateRequest { user_id });

    match client.get_initial_game_state(request).await {
        Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC GetInitialGameState error: {}", status.message());
            (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
        }
    }
}

// --- 4. ADD the new `move_inventory_item` handler ---
pub async fn move_inventory_item_handler(
    State(state): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    Json(body): Json<MoveItemBody>,
) -> impl IntoResponse {
    let user_id = match validate_token(auth.token()) {
        Ok(id) => id,
        Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
    };

    info!("HTTP: MoveItem request for user {}: {} -> {}", user_id, body.from_slot, body.to_slot);

    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(MoveItemRequest {
        user_id,
        from_slot: body.from_slot,
        to_slot: body.to_slot,
    });

    match client.move_inventory_item(request).await {
        Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC MoveInventoryItem error: {}", status.message());
            (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
        }
    }
}

pub async fn get_spawn_handler(
    State(state): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
) -> impl IntoResponse {
    // 1. Validate token
    let user_id = match validate_token(auth.token()) {
        Ok(id) => id,
        Err(err_msg) => {
            warn!("HTTP /api/spawn auth failed: {}", err_msg);
            return (StatusCode::UNAUTHORIZED, err_msg).into_response();
        }
    };

    // 2. Ask user-service for last position
    let mut user_client = state.user_service_client.clone();
    let req = tonic::Request::new(proto::user::GetUserPositionRequest {
        user_id: user_id.clone(),
    });

    let user_pos = match user_client.get_user_position(req).await {
        Ok(resp) => resp.into_inner(),
        Err(e) => {
            error!("Failed to get user position: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to get position").into_response();
        }
    };

    // 3. Ask grid-service for safe spawn
    let mut grid_client = state.grid_service_client.clone();
    let grid_req = tonic::Request::new(GetSafeSpawnPositionRequest {
        logical_x: user_pos.x,
        logical_z: user_pos.z,
    });

    match grid_client.get_safe_spawn_position(grid_req).await {
        Ok(resp) => (StatusCode::OK, Json(resp.into_inner())).into_response(),
        Err(e) => {
            error!("Grid spawn fetch failed: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch spawn").into_response()
        }
    }
}

// ... (health_check, register_handler, login_handler, etc.) ...
pub async fn update_position_handler(
    State(state): State<AppState>,
    auth_header: Option<TypedHeader<Authorization<Bearer>>>, // <-- MAKE HEADER OPTIONAL
    Query(auth_query): Query<AuthTokenQuery>, // <-- Keep this
    Json(body): Json<UpdatePositionBody>,
) -> impl IntoResponse {

    // --- NEW: Robust token extraction ---
    let token_str = if let Some(token) = auth_query.token {
        // Priority 1: Token from query param (for sendBeacon)
        token
    } else if let Some(header) = auth_header {
        // Priority 2: Token from Authorization header (for periodic fetch)
        header.token().to_string()
    } else {
        // No token provided in either location
        warn!("HTTP /api/position auth failed: No token provided");
        return (StatusCode::UNAUTHORIZED, "No token provided").into_response();
    };

    let user_id = match validate_token(&token_str) {
        Ok(id) => id,
        Err(err_msg) => {
            warn!("HTTP /api/position auth failed: {}", err_msg);
            return (StatusCode::UNAUTHORIZED, err_msg).into_response();
        }
    };

    // --- (Rest of the function is the same as my previous implementation) ---

    let user_id_clone = user_id.clone();
    // We'll call the user-service.
    // This is a "fire-and-forget" call for the client.
    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(UpdateUserPositionRequest {
        user_id,
        new_position: Some(Position { x: body.x, y: body.y, z: body.z }),
    });

    // We spawn a task so the client doesn't wait for the gRPC call.
    tokio::spawn(async move {
        match client.update_user_position(request).await {
            // This log should now appear in your api-gateway console
            Ok(_) => info!("Saved position for user {}", user_id_clone),
            Err(e) => error!("Failed to save position for user: {}", e),
        }
    });

    // Return OK immediately.
    (StatusCode::ACCEPTED, "Position update received").into_response()
}

pub async fn register_handler(
    State(state): State<AppState>,
    Json(body): Json<RegisterBody>,
) -> impl IntoResponse {
    info!("HTTP: Register request for {}", body.username);
    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(RegisterRequest {
        username: body.username,
        password: body.password,
    });

    match client.register(request).await {
        Ok(response) => (StatusCode::CREATED, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC Register error: {}", status.message());
            let http_status = match status.code() {
                tonic::Code::AlreadyExists => StatusCode::CONFLICT,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (http_status, status.message().to_string()).into_response()
        }
    }
}
pub async fn login_handler(
    State(state): State<AppState>,
    Json(body): Json<LoginBody>,
) -> impl IntoResponse {
    info!("HTTP: Login request for {}", body.username);
    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(LoginRequest {
        username: body.username,
        password: body.password,
    });

    match client.login(request).await {
        Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC Login error: {}", status.message());
            let http_status = match status.code() {
                tonic::Code::NotFound | tonic::Code::Unauthenticated => StatusCode::UNAUTHORIZED,
                tonic::Code::InvalidArgument => StatusCode::BAD_REQUEST,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (http_status, status.message().to_string()).into_response()
        }
    }
}
//
// pub async fn get_inventory_handler(
//     State(state): State<AppState>,
//     TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
// ) -> impl IntoResponse {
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
// pub async fn get_currency_handler(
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
// pub async fn get_rewards_handler(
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

pub async fn claim_rewards_handler(
    State(state): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
) -> impl IntoResponse {
    let user_id = match validate_token(auth.token()) {
        Ok(id) => id,
        Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
    };
    info!("HTTP: ClaimRewards request for user: {}", user_id);

    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(ClaimRewardsRequest { user_id });

    match client.claim_rewards(request).await {
        Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC ClaimRewards error: {}", status.message());
            (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
        }
    }
}

pub async fn get_cards_handler(
    State(state): State<AppState>
) -> impl IntoResponse {
    info!("HTTP: GetCards request");
    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(GetCardDefinitionsRequest {});

    match client.get_card_definitions(request).await {
        Ok(response) => (StatusCode::OK, Json(response.into_inner())).into_response(),
        Err(status) => {
            error!("gRPC GetCardDefinitions error: {}", status.message());
            (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
        }
    }
}

pub async fn buy_card_handler(
    State(state): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    Json(body): Json<BuyCardBody>,
) -> impl IntoResponse {
    let user_id = match validate_token(auth.token()) {
        Ok(id) => id,
        Err(err_msg) => return (StatusCode::UNAUTHORIZED, err_msg).into_response(),
    };
    info!("HTTP: BuyCard request from user {}: {}x {}", user_id, body.quantity, body.card_type_id);

    let mut client = state.user_service_client.clone();
    let request = tonic::Request::new(BuyCardRequest {
        user_id,
        card_type_id: body.card_type_id,
        quantity: body.quantity,
    });

    match client.buy_card(request).await {
        Ok(response) => {
            let res = response.into_inner();
            if !res.success {
                // Specific error from user-service (e.g., "Not enough currency")
                (StatusCode::BAD_REQUEST, Json(res)).into_response()
            } else {
                // Success
                (StatusCode::OK, Json(res)).into_response()
            }
        }
        Err(status) => {
            // Internal gRPC or DB error
            error!("gRPC BuyCard error: {}", status.message());
            (StatusCode::INTERNAL_SERVER_ERROR, status.message().to_string()).into_response()
        }
    }
}