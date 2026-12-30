import { writable, type Writable } from 'svelte/store';
import { browser } from '$app/environment';

// Matches proto CardDefinition
export interface CardDefinition {
    card_type_id: string;
    rarity: string;
    cost_currency_type?: string; // Optional
    cost_amount?: number;      // Optional
}

// Store holds the list of definitions
export const cardDefinitionsStore: Writable<CardDefinition[]> = writable([]);

/**
 * Fetches card definitions from the API.
 */
export async function fetchCardDefinitions(token: string): Promise<string | null> {
    if (!browser) return "Cannot fetch on server";
    try {
        const response = await fetch('/api/cards', {
            headers: {
                Authorization: `Bearer ${token}`, // Assuming definitions might be protected later
            },
        });

        if (!response.ok) {
            throw new Error(await response.text() || 'Failed to fetch card definitions');
        }

        const data: { definitions: CardDefinition[] } = await response.json();
        cardDefinitionsStore.set(data.definitions);
        return null; // No error

    } catch (err: any) {
        console.error('Fetch card definitions error:', err);
        return err.message || 'An unknown error occurred';
    }
}