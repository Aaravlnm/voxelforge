-- Migration file: YYYYMMDDHHMMSS_initial_schema.sql

-- === USER SERVICE TABLES ===
CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username VARCHAR(50) UNIQUE NOT NULL,
    hashed_password TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    next_reward_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE currency_definitions (
    currency_type VARCHAR(20) PRIMARY KEY,
    probability_weight INT NOT NULL,
    reward_amount INT NOT NULL
);

CREATE TABLE card_definitions (
    card_type_id VARCHAR(50) PRIMARY KEY,
    rarity VARCHAR(20) NOT NULL DEFAULT 'common',
    cost_currency_type VARCHAR(20) REFERENCES currency_definitions(currency_type),
    cost_amount INT CHECK (cost_amount >= 0)
);

CREATE TABLE player_card_inventory (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    card_type_id VARCHAR(50) NOT NULL REFERENCES card_definitions(card_type_id) ON DELETE RESTRICT,
    quantity INT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, card_type_id),
    CHECK (quantity >= 0)
);

CREATE TABLE player_currency_inventory (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency_type VARCHAR(20) NOT NULL REFERENCES currency_definitions(currency_type) ON DELETE RESTRICT,
    amount INT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, currency_type),
    CHECK (amount >= 0)
);

CREATE TABLE unclaimed_rewards (
    reward_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency_type VARCHAR(20) NOT NULL REFERENCES currency_definitions(currency_type),
    amount INT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Indexes
CREATE INDEX idx_unclaimed_rewards_user_id ON unclaimed_rewards(user_id);
CREATE INDEX idx_users_next_reward_at ON users(next_reward_at);

-- === GRID SERVICE TABLES ===
CREATE TABLE world_tiles (
    x INT NOT NULL,
    y INT NOT NULL,
    z INT NOT NULL,
    element_type VARCHAR(50) NOT NULL,
    last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY(x, y, z)
);