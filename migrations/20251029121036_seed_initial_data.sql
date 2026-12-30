-- Migration file: YYYYMMDDHHMMSS_seed_initial_data.sql

-- Seed currency definitions
INSERT INTO currency_definitions (currency_type, probability_weight, reward_amount) VALUES
    ('common', 350000, 10),
    ('rare', 300000, 8),
    ('epic', 250000, 5),
    ('mythic', 75000, 3),
    ('legendary', 24000, 2),
    ('god', 2, 1);

-- Seed card definitions from CSV
-- Adjust the path 'seeds/card_definitions.csv' if your directory structure is different
-- This path is relative to the project root where you run `sqlx migrate run`.
COPY card_definitions(card_type_id, rarity, cost_currency_type, cost_amount)
FROM '/seeds/card_definitions.csv'
DELIMITER ','
CSV HEADER;