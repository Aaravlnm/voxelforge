pub(crate) use redis::{Client, AsyncCommands, RedisError}; // Add AsyncCommands, RedisError
use std::env;
use tracing::{info, error}; // Add error
use anyhow::Result; // Use anyhow for publish result
use proto::grid::WorldUpdate; // Import WorldUpdate

// Constants related to Redis can go here
pub const COOLDOWN_SECONDS: i64 = 5;
pub const WORLD_TIME_CHANNEL: &str = "world-time-update";

pub fn get_cooldown_key(user_id: &str) -> String {
    format!("cooldown:{}", user_id)
}

pub async fn create_redis_client() -> Result<Client, RedisError> {
    let redis_url = env::var("GRID_REDIS_URL")
        .expect("GRID_REDIS_URL must be set in .env");
    info!("Connecting to Redis at {}", redis_url);
    let client = Client::open(redis_url)?;

    // Test connection
    let mut conn = client.get_multiplexed_async_connection().await?;
    let _: () = redis::cmd("PING").query_async(&mut conn).await?;
    info!("Connected to Redis");
    Ok(client)
}

/// Helper function to publish a WorldUpdate to Redis
pub async fn publish_world_update(redis_client: &Client, update: WorldUpdate) -> Result<()> {
    // Serialize WorldUpdate into a JSON string.
    let payload = match serde_json::to_string(&update) {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to serialize WorldUpdate for Redis publish: {}", e);
            // Depending on requirements, might return error or just log
            return Err(anyhow::anyhow!("Serialization failed: {}", e));
        }
    };

    // Get a connection
    let mut conn = redis_client.get_multiplexed_async_connection().await?;

    // Publish asynchronously
    conn.publish::<_, _, ()>("world-updates", payload).await?;
    Ok(())
}