use crate::models::CurrencyDefinition; // Use the model from models.rs
use sqlx::PgPool;
use time::{OffsetDateTime, Duration as TimeDuration};
use rand::prelude::*;
use std::time::Duration as StdDuration;
use tokio::time::sleep;
use tracing::{error, info};

// Constants remain here
const REWARD_TICKER_INTERVAL_SECONDS: u64 = 60;
const PLAYER_REWARD_COOLDOWN_MINUTES: i64 = 60;

/** Make the main ticker function public */
pub async fn run_reward_ticker(db_pool: PgPool) {
    info!("Reward Ticker started");

    let definitions = match load_currency_definitions(&db_pool).await {
        Ok(defs) => defs,
        Err(e) => {
            error!("Failed to load currency definitions: {}. Ticker is stopping.", e);
            return;
        }
    };
    if definitions.is_empty() {
        error!("No currency definitions found in DB. Ticker is stopping.");
        return;
    }
    let total_weight: i32 = definitions.iter().map(|d| d.probability_weight).sum();
    if total_weight <= 0 {
        error!("Total probability weight is zero or negative. Ticker is stopping.");
        return;
    }

    loop {
        info!("Ticker: Checking for players eligible for rewards...");

        let eligible_players = match get_eligible_players(&db_pool).await {
            Ok(players) => players,
            Err(e) => {
                error!("Ticker: Failed to get eligible players: {}", e);
                sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
                continue;
            }
        };

        if eligible_players.is_empty() {
            info!("Ticker: No players eligible.");
            sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
            continue;
        }

        info!("Ticker: Found {} eligible players. Generating rewards...", eligible_players.len());
        let mut new_reward_count = 0;

        // Use a transaction for better error handling
        let mut tx = match db_pool.begin().await {
            Ok(t) => t,
            Err(e) => {
                error!("Ticker: Failed to start transaction: {}", e);
                sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
                continue;
            }
        };

        let next_time = OffsetDateTime::now_utc() + TimeDuration::minutes(PLAYER_REWARD_COOLDOWN_MINUTES);

        for user_id in eligible_players {
            let reward = generate_random_reward(&definitions, total_weight);

            // Insert reward
            match sqlx::query!(
                "INSERT INTO unclaimed_rewards (user_id, currency_type, amount) VALUES ($1, $2, $3)",
                user_id,
                reward.currency_type,
                reward.reward_amount
            )
                .execute(&mut *tx)
                .await {
                Ok(_) => (),
                Err(e) => {
                    error!("Ticker: Failed to insert reward for user {}: {}", user_id, e);
                    // Decide: continue or rollback? Let's continue for other users.
                    continue;
                }
            }


            // Update user cooldown
            match sqlx::query!(
                "UPDATE users SET next_reward_at = $1 WHERE id = $2",
                next_time,
                user_id
            )
                .execute(&mut *tx)
                .await {
                Ok(_) => new_reward_count += 1,
                Err(e) => {
                    error!("Ticker: Failed to update cooldown for user {}: {}", user_id, e);
                    // This user might get another reward too soon, but let's continue.
                }
            }
        }

        // Commit transaction
        if let Err(e) = tx.commit().await {
            error!("Ticker: Failed to commit rewards transaction: {}", e);
        } else {
            info!("Ticker: Successfully generated {} new rewards.", new_reward_count);
        }

        sleep(StdDuration::from_secs(REWARD_TICKER_INTERVAL_SECONDS)).await;
    }
}

// Keep helper functions private to this module
async fn load_currency_definitions(db_pool: &PgPool) -> Result<Vec<CurrencyDefinition>, sqlx::Error> {
    sqlx::query_as!(
        CurrencyDefinition, // Use the struct from models
        "SELECT currency_type, probability_weight, reward_amount FROM currency_definitions"
    )
        .fetch_all(db_pool)
        .await
}

async fn get_eligible_players(db_pool: &PgPool) -> Result<Vec<sqlx::types::Uuid>, sqlx::Error> {
    let now = OffsetDateTime::now_utc();
    let players = sqlx::query!(
        "SELECT id FROM users WHERE next_reward_at <= $1",
        now
    )
        .fetch_all(db_pool)
        .await?
        .into_iter()
        .map(|rec| rec.id)
        .collect();

    Ok(players)
}

fn generate_random_reward(definitions: &[CurrencyDefinition], total_weight: i32) -> &CurrencyDefinition {
    let mut rng = rand::rng(); // Use thread_rng instead of rng()
    let mut roll = rng.random_range(1..=total_weight); // gen_range is inclusive

    for def in definitions {
        if roll <= def.probability_weight {
            return def;
        }
        roll -= def.probability_weight;
    }
    // Fallback to the first definition if something went wrong (shouldn't happen)
    definitions.first().unwrap()
}