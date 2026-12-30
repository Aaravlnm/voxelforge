-- Migration file: YYYYMMDDHHMMSS_replace_inventory_schema.sql

-- 1. Drop the old table to remove all old data
DROP TABLE IF EXISTS player_card_inventory;


-- 2. Create the new slot-based inventory table
CREATE TABLE player_inventory_slots (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,

    -- The inventory slot. e.g., 0-6 = hotbar, 7+ = backpack
    slot_index INT NOT NULL,

    card_type_id VARCHAR(50) NOT NULL REFERENCES card_definitions(card_type_id) ON DELETE RESTRICT,
    quantity INT NOT NULL DEFAULT 1,

    -- A user can only have one item stack per slot
    PRIMARY KEY (user_id, slot_index),

    -- Sanity checks
    CHECK (quantity > 0),
    CHECK (slot_index >= 0)
);

-- Create an index for faster lookups of a user's whole inventory
CREATE INDEX idx_player_inventory_user_id ON player_inventory_slots(user_id);