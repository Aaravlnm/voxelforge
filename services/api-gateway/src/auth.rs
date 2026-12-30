use jsonwebtoken::{decode, DecodingKey, Validation};
use once_cell::sync::Lazy;
use serde::Deserialize; // Keep Deserialize
use std::env;

// --- JWT Config ---
static JWT_SECRET: Lazy<String> =
    Lazy::new(|| env::var("JWT_SECRET").expect("JWT_SECRET must be set in .env"));

#[derive(Debug, Deserialize, Clone)] // Add Debug
pub struct TokenClaims {
    pub sub: String, // user_id
    pub exp: i64,
    // iat is not strictly needed for validation but must be in struct if present in token
}

// --- Auth Helpers ---
pub fn validate_token(token: &str) -> Result<String, String> {
    let key = DecodingKey::from_secret(JWT_SECRET.as_bytes());
    // Use default validation for now (checks expiration `exp`)
    let validation = Validation::default();

    match decode::<TokenClaims>(token, &key, &validation) {
        Ok(token_data) => Ok(token_data.claims.sub), // Return the user_id (subject)
        Err(e) => Err(format!("Token validation error: {}", e)),
    }
}

// Struct for WebSocket query param
#[derive(Debug, Deserialize)]
pub struct AuthQuery {
    pub token: String,
}