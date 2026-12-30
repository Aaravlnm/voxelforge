import { writable, type Writable } from 'svelte/store';
import { browser } from '$app/environment';

// Matches proto CurrencyItem
export interface CurrencyItem {
    currency_type: string;
    amount: number;
}

// Store will be a Map: "common" -> 110
export const currencyStore: Writable<Map<string, number>> = writable(new Map());
//
// /**
//  * Fetches currency inventory from the API and populates the store.
//  */
// export async function fetchCurrency(token: string): Promise<string | null> {
//     if (!browser) return "Cannot fetch on server";
//     try {
//         const response = await fetch('/api/currency', {
//             headers: {
//                 Authorization: `Bearer ${token}`,
//             },
//         });
//
//         if (!response.ok) {
//             const errorText = await response.text();
//             throw new Error(errorText || 'Failed to fetch currency');
//         }
//
//         const data: { currencies: CurrencyItem[] } = await response.json();
//
//         const newCurrency = new Map<string, number>();
//         for (const item of data.currencies) {
//             newCurrency.set(item.currency_type, item.amount);
//         }
//
//         currencyStore.set(newCurrency);
//         return null; // No error
//
//     } catch (err: any) {
//         console.error('Fetch currency error:', err);
//         return err.message || 'An unknown error occurred';
//     }
// }

/**
 * Updates the store after claiming rewards.
 */
export function updateCurrency(claimedTotals: CurrencyItem[]) {
    currencyStore.update(currentCurrency => {
        for (const claimed of claimedTotals) {
            const currentAmount = currentCurrency.get(claimed.currency_type) || 0;
            currentCurrency.set(claimed.currency_type, currentAmount + claimed.amount);
        }
        return new Map(currentCurrency); // Return new map to trigger update
    });
}

export function setCurrencyAmount(currencyItem: CurrencyItem) {
    currencyStore.update(currentCurrency => {
        if (currencyItem.amount >= 0) { // Ensure non-negative
            currentCurrency.set(currencyItem.currency_type, currencyItem.amount);
        } else {
            // Handle potential error case? Or just set to 0?
            currentCurrency.set(currencyItem.currency_type, 0);
        }
        return new Map(currentCurrency);
    });
}

export function setCurrency(currencies: CurrencyItem[]) {
    const newCurrency = new Map<string, number>();
    for (const item of currencies) {
        newCurrency.set(item.currency_type, item.amount);
    }
    currencyStore.set(newCurrency);
}