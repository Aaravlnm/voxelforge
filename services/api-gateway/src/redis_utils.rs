use redis::{Client as RedisClient, RedisError}; // Use specific types
use std::env;
use tracing::info;

pub const WORLD_TIME_CHANNEL: &str = "world-time-update";

pub async fn create_redis_client() -> Result<RedisClient, RedisError> {
    let url = env::var("REDIS_URL").expect("REDIS_URL must be set in .env");
    info!("Connecting to Redis at {}", url);
    let client = RedisClient::open(url)?;
    // Test connection
    let mut conn = client.get_multiplexed_async_connection().await?;
    let _: () = redis::cmd("PING").query_async(&mut conn).await?;
    info!("Connected to Redis");
    Ok(client)
}