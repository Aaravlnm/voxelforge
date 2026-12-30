import { writable, type Writable } from 'svelte/store';
import type { InventorySlot } from './types';

// The store is now a Map of slot_index -> Slot Data
export const inventoryStore: Writable<Map<number, InventorySlot>> = writable(new Map());

/**
 * Populates the entire inventory from the game state.
 */
export function setInventory(slots: InventorySlot[]) {
    const newInventory = new Map<number, InventorySlot>();
    for (const slot of slots) {
        newInventory.set(slot.slot_index, slot);
    }
    inventoryStore.set(newInventory);
}

/**
 * Updates a single slot in the store.
 * This is called from the WebSocket `onActionSuccess`.
 */
export function updateInventorySlot(slot: InventorySlot) {
    inventoryStore.update(currentInventory => {
        if (slot.quantity > 0) {
            currentInventory.set(slot.slot_index, slot);
        } else {
            // Remove item if quantity is 0
            currentInventory.delete(slot.slot_index);
        }
        return new Map(currentInventory);
    });
}

/**
 * Updates multiple slots at once.
 * This is called after a successful drag-and-drop.
 */
export function updateInventorySlots(
    slots: InventorySlot[],
    fromSlotIndex: number, // We need to know where the drag started
    toSlotIndex: number
) {
    inventoryStore.update(currentInventory => {
        currentInventory.delete(fromSlotIndex);
        currentInventory.delete(toSlotIndex);
        for (const slot of slots) {
            if (slot.quantity > 0) {
                currentInventory.set(slot.slot_index, slot);
            }
        }
        return new Map(currentInventory);
    });
}
