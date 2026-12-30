use sqlx::{postgres::PgPoolOptions, PgPool};
use std::env;
use tracing::info;

// Creates the main connection pool for the gRPC service
pub async fn create_pool() -> Result<PgPool, sqlx::Error> {
    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set in .env");
    info!("Connecting to database for gRPC service...");
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;
    info!("gRPC Database connection pool established.");
    Ok(pool)
}

// Creates a separate pool for the background ticker
pub async fn create_ticker_pool() -> Result<PgPool, sqlx::Error> {
    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set in .env");
    info!("Connecting to database for ticker service...");
    let pool = PgPoolOptions::new()
        .max_connections(5) // Smaller pool
        .connect(&database_url)
        .await?;
    info!("Ticker database pool established.");
    Ok(pool)
}