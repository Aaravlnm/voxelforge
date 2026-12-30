use std::env;
use std::sync::Arc;
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use time::{OffsetDateTime, Duration as TimeDuration};
use jsonwebtoken::{encode, decode, EncodingKey, DecodingKey, Header, Validation};
use once_cell::sync::Lazy;
use serde::{Serialize, Deserialize};
use tonic::Status; // For returning errors

// --- JWT Config ---

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TokenClaims {
    pub sub: String, // Subject (user_id)
    pub exp: i64,    // Expiration timestamp
    pub iat: i64,    // Issued at timestamp
}

static JWT_SECRET: Lazy<String> =
    Lazy::new(|| env::var("JWT_SECRET").expect("JWT_SECRET must be set in .env"));

pub fn create_jwt(user_id: String) -> Result<String, jsonwebtoken::errors::Error> {
    let now = OffsetDateTime::now_utc();
    let claims = TokenClaims {
        sub: user_id,
        iat: now.unix_timestamp(),
        exp: (now + TimeDuration::days(7)).unix_timestamp(),
    };
    let header = Header::default();
    let key = EncodingKey::from_secret(JWT_SECRET.as_bytes());
    encode(&header, &claims, &key)
}

// --- Password Hashing ---

pub async fn hash_password(argon: Arc<Argon2<'static>>, password: String) -> Result<String, Status> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        argon
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
    })
        .await
        .map_err(|e| Status::internal(format!("Hashing task failed: {}", e)))?
        .map_err(|e| Status::internal(format!("Password hashing failed: {}", e)))
}

pub async fn verify_password(
    argon: Arc<Argon2<'static>>,
    hashed_password: String,
    password_to_verify: String,
) -> Result<bool, Status> {
    let res = tokio::task::spawn_blocking(move || {
        let parsed_hash = match PasswordHash::new(&hashed_password) {
            Ok(h) => h,
            Err(_) => return Ok(false), // Consider hash invalid if parsing fails
        };
        Ok(argon
            .verify_password(password_to_verify.as_bytes(), &parsed_hash)
            .is_ok())
    })
        .await
        .map_err(|e| Status::internal(format!("Verify task failed: {}", e)))?;

    res
}