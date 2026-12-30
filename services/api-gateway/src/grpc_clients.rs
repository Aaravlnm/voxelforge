use proto::{
    grid::grid_service_client::GridServiceClient,
    user::user_service_client::UserServiceClient,
};
use std::env;
use tonic::transport::{Channel, Error}; // Use Error type
use tracing::{info}; // Keep tracing

pub async fn create_user_service_client() -> Result<UserServiceClient<Channel>, Error> {
    let url = env::var("USER_SERVICE_URL")
        .expect("USER_SERVICE_URL must be set in .env");
    info!("Connecting to User Service at {}", url);
    let client = UserServiceClient::connect(format!("http://{}", url)).await?;
    info!("Connected to User Service");
    Ok(client)
}

pub async fn create_grid_service_client() -> Result<GridServiceClient<Channel>, Error> {
    let url = env::var("GRID_SERVICE_URL")
        .expect("GRID_SERVICE_URL must be set in .env");
    info!("Connecting to Grid Service at {}", url);
    let client = GridServiceClient::connect(format!("http://{}", url)).await?;
    info!("Connected to Grid Service");
    Ok(client)
}