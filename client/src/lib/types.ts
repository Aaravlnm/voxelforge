// Matches proto UnclaimedReward
export interface UnclaimedReward {
    reward_id: string;
    currency_type: string;
    amount: number;
    created_at: string;
}

// Matches proto InventorySlot
export interface InventorySlot {
    slot_index: number;
    card_type_id: string;
    quantity: number;
}

// Matches proto WorldTime
export interface WorldTime {
    game_day: string; // Proto int64 comes as string
    game_hour: number;
    game_minute: number;
}