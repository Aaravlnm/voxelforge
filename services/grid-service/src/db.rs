pub(crate) use sqlx::{postgres::PgPoolOptions, PgPool};
use std::env;
use time::OffsetDateTime; // <-- ADD THIS
use tracing::{info, error};

pub async fn create_pool() -> Result<PgPool, sqlx::Error> {
    // Corrected env var name based on previous steps
    let database_url = env::var("GRID_DATABASE_URL")
        .expect("GRID_DATABASE_URL must be set in .env");
    info!("Connecting to Database at {}", database_url);
    let pool = PgPoolOptions::new()
        .max_connections(10) // Adjust as needed
        .connect(&database_url)
        .await?;
    info!("Database connection pool established.");
    Ok(pool)
}

/// Fetches the world's "birthday" from the database.
pub async fn get_world_start_time(db_pool: &PgPool) -> Result<OffsetDateTime, sqlx::Error> {
    match sqlx::query!(
        "SELECT world_start_time FROM world_state WHERE id = 1"
    )
        .fetch_one(db_pool)
        .await {
        Ok(record) => Ok(record.world_start_time),
        Err(e) => {
            error!("CRITICAL: Failed to read 'world_start_time' from 'world_state' table. {}", e);
            Err(e)
        }
    }
}