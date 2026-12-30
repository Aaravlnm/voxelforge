-- === USER SERVICE TABLES ===

CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username VARCHAR(50) UNIQUE NOT NULL,
    hashed_password TEXT, -- Optional for Google/future auth
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    -- When the player is eligible for their next reward.
    -- We set it to NOW() on creation so they can get one immediately.
    next_reward_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Definitions for our currency
CREATE TABLE currency_definitions (
    currency_type VARCHAR(20) PRIMARY KEY,
    -- Storing probabilities as integers (e.g., 3500 for 35.00%) is safer
    probability_weight INT NOT NULL,
    -- The amount to grant for this currency type
    reward_amount INT NOT NULL
);

-- Master list of cards (unchanged, but let's rename inventory table)
CREATE TABLE card_definitions (
    card_type_id VARCHAR(50) PRIMARY KEY,
    rarity VARCHAR(20) NOT NULL DEFAULT 'common',
    cost_currency_type VARCHAR(20) REFERENCES currency_definitions(currency_type),
    cost_amount INT CHECK (cost_amount >= 0)
);

-- Renamed from player_inventories
CREATE TABLE player_card_inventory (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    card_type_id VARCHAR(50) NOT NULL REFERENCES card_definitions(card_type_id) ON DELETE RESTRICT,
    quantity INT NOT NULL DEFAULT 0,

    PRIMARY KEY (user_id, card_type_id),
    CHECK (quantity >= 0)
);

-- Stores the player's "wallet"
CREATE TABLE player_currency_inventory (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency_type VARCHAR(20) NOT NULL REFERENCES currency_definitions(currency_type) ON DELETE RESTRICT,
    amount INT NOT NULL DEFAULT 0,

    PRIMARY KEY (user_id, currency_type),
    CHECK (amount >= 0)
);

-- Stores rewards the user has not yet claimed
CREATE TABLE unclaimed_rewards (
    reward_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency_type VARCHAR(20) NOT NULL REFERENCES currency_definitions(currency_type),
    amount INT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Create indexes for faster lookups
CREATE INDEX idx_unclaimed_rewards_user_id ON unclaimed_rewards(user_id);
CREATE INDEX idx_users_next_reward_at ON users(next_reward_at);

-- === SEED DATA ===

-- Seed the currency definitions based on your probabilities
-- Probabilities are weighted (e.g., 35% -> 35000)
-- 0.00002% is 2. We'll use a total weight of 1,000,000.
-- 35% = 350,000
-- 30% = 300,000
-- 25% = 250,000
-- 7.5% = 75,000
-- 2.4% = 24,000
-- 0.00002% = 2
-- Sum = 999,002. We'll just use these as weights.
INSERT INTO currency_definitions (currency_type, probability_weight, reward_amount) VALUES
    ('common', 350000, 100),
    ('rare', 300000, 50),
    ('epic', 250000, 25),
    ('mythic', 75000, 15),
    ('legendary', 24000, 5),
    ('god', 2, 1);

-- === GRID SERVICE TABLES ===

CREATE TABLE world_tiles (
    x INT NOT NULL,
    y INT NOT NULL,
    z INT NOT NULL,
    element_type VARCHAR(50) NOT NULL,
    last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    PRIMARY KEY(x, y, z)
);