use time::OffsetDateTime; // Keep necessary imports

#[derive(sqlx::FromRow, Debug, Clone)] // Add Debug, Clone
pub struct DbUser {
    pub id: sqlx::types::Uuid,
    pub username: String,
    pub hashed_password: Option<String>,

    pub home_spawn_x: i32,
    pub home_spawn_z: i32,
}

#[derive(sqlx::FromRow, Debug, Clone)]
pub struct DbInventorySlot {
    pub slot_index: i32,
    pub card_type_id: String,
    pub quantity: i32,
}

#[derive(sqlx::FromRow, Debug, Clone)]
pub struct DbCurrencyItem {
    pub currency_type: String,
    pub amount: i32,
}

#[derive(sqlx::FromRow, Debug, Clone)]
pub struct DbUnclaimedReward {
    pub reward_id: sqlx::types::Uuid,
    pub currency_type: String,
    pub amount: i32,
    pub created_at: OffsetDateTime,
}

#[derive(sqlx::FromRow, Debug, Clone)]
pub struct DbCardDefinition {
    pub card_type_id: String,
    pub rarity: String,
    pub cost_currency_type: Option<String>,
    pub cost_amount: Option<i32>,
}

// Struct for ticker logic
#[derive(sqlx::FromRow, Debug, Clone)] // Also make this usable outside
pub struct CurrencyDefinition {
    pub currency_type: String,
    pub probability_weight: i32,
    pub reward_amount: i32,
}

