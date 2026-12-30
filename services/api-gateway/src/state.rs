use proto::{
    grid::grid_service_client::GridServiceClient,
    user::user_service_client::UserServiceClient,
};
use redis::Client as RedisClient; // Alias for clarity
use tonic::transport::Channel;

#[derive(Clone)]
pub struct AppState {
    pub user_service_client: UserServiceClient<Channel>, // Make fields public
    pub grid_service_client: GridServiceClient<Channel>,
    pub redis_client: RedisClient,
}