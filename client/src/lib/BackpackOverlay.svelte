<script lang="ts">
    import { inventoryStore, updateInventorySlots } from './InventoryStore';
    import { authStore } from './AuthStore';
    import { get } from 'svelte/store';
    import { toastStore } from './toastStore';
    import Modal from '$lib/Modal.svelte';
    import type { InventorySlot } from '$lib/types';

    let { onClose } = $props<{ onClose: () => void }>();

    // Svelte 5 state for drag-and-drop
    let draggedItem = $state<InventorySlot | null>(null);
    let dragSourceSlot = $state<number | null>(null);

    // Constants for our inventory layout
    const hotbarSize = 7;
    const backpackSize = 28; // 4 rows of 7
    const totalSlots = hotbarSize + backpackSize;

    // A derived array of all slots (hotbar + backpack)
    const allSlots = $derived(() => {
        const slots: (InventorySlot | null)[] = new Array(totalSlots).fill(null);
        for (const [index, slot] of $inventoryStore.entries()) {
            if (index >= 0 && index < totalSlots) {
                slots[index] = slot;
            }
        }
        return slots;
    });

    // Derived arrays for just the backpack and hotbar
    const backpackSlots = $derived(allSlots().slice(hotbarSize));
    const hotbarSlots = $derived(allSlots().slice(0, hotbarSize));

    function getIconPath(cardType: string): string {
        const lower = cardType.toLowerCase();
        const named = lower.replace(/ /g, '_');
        return `/assets/icons/cards/${named}.png`;
    }
    // --- Drag-and-Drop Logic ---

    function handleDragStart(slot: InventorySlot) {
        draggedItem = slot;
        dragSourceSlot = slot.slot_index;
    }

    function handleSlotKeydown(e: KeyboardEvent, toSlotIndex: number) {
        if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            handleDrop(toSlotIndex);
        }
    }

    function handleDrop(toSlotIndex: number) {
        if (!draggedItem || dragSourceSlot === null) return;

        const fromSlotIndex = dragSourceSlot;

        // Clear drag state immediately
        draggedItem = null;
        dragSourceSlot = null;

        // Don't do anything if dropping in the same slot
        if (fromSlotIndex === toSlotIndex) return;

        // Send the swap request to the backend
        moveItem(fromSlotIndex, toSlotIndex);
    }

    async function moveItem(fromSlot: number, toSlot: number) {
        const authToken = get(authStore).token;
        if (!authToken) return;

        try {
            const response = await fetch('/api/inventory/move', {
                method: 'POST',
                headers: {
                    'Authorization': `Bearer ${authToken}`,
                    'Content-Type': 'application/json'
                },
                body: JSON.stringify({ from_slot: fromSlot, to_slot: toSlot })
            });

            const data = await response.json();
            if (!data.success) {
                throw new Error(data.error || 'Failed to move item');
            }

            // Update our local store with the *two* slots the server returned
            updateInventorySlots(data.updated_slots, fromSlot, toSlot);
        } catch (err: any) {
            toastStore.add(err.message, 'error');
        }
    }
</script>

<Modal {onClose} size="large">
    <div class="backpack-header">
        <h2>Backpack</h2>
    </div>

    <div class="slot-grid backpack">
        {#each backpackSlots as slot, index (index)}
            {@const slotIndex = index + hotbarSize}
            <div
                    class="inventory-slot"
                    role="button"
                    tabindex="0"
                    aria-label={slot ? `Move item to backpack slot ${index + 1}` : `Backpack slot ${index + 1}`}
                    ondragover={(e) => e.preventDefault()}
                    ondrop={() => handleDrop(slotIndex)}
                    onkeydown={(e) => handleSlotKeydown(e, slotIndex)}
            >
                {#if slot}
                    <div
                            class="item"
                            draggable="true"
                            ondragstart={() => handleDragStart(slot)}
                            role="button" tabindex="0" aria-label={`Drag ${slot.card_type_id}`}
                    >
                        <img src={getIconPath(slot.card_type_id)} alt={slot.card_type_id} class="item-icon" />
                        <span class="item-quantity">x{slot.quantity}</span>
                    </div>
                {:else}
                    <div class="empty-slot"></div>
                {/if}
            </div>
        {/each}
    </div>

    <div class="divider"></div>

    <div class="slot-grid hotbar">
        {#each hotbarSlots as slot, slotIndex (slotIndex)}
            <div
                    class="inventory-slot"
                    role="button"
                    tabindex="0"
                    aria-label={slot ? `Move item to hotbar slot ${slotIndex + 1}` : `Hotbar slot ${slotIndex + 1}`}
                    ondragover={(e) => e.preventDefault()}
                    ondrop={() => handleDrop(slotIndex)}
                    onkeydown={(e) => handleSlotKeydown(e, slotIndex)}
            >
                {#if slot}
                    <div
                            class="item"
                            draggable="true"
                            ondragstart={() => handleDragStart(slot)}
                            role="button" tabindex="0" aria-label={`Drag ${slot.card_type_id}`}
                    >
                        <img src={getIconPath(slot.card_type_id)} alt={slot.card_type_id} class="item-icon" />
                        <span class="item-quantity">x{slot.quantity}</span>
                    </div>
                {:else}
                    <div class="empty-slot"></div>
                {/if}
                <span class="hotbar-key">{slotIndex + 1}</span>
            </div>
        {/each}
    </div>
</Modal>
<style>
    .backpack-header {
        border-bottom: 1px solid var(--color-ui-border);
        padding-bottom: 1em;
        margin-bottom: 1.5em;
    }
    .backpack-header h2 {
        color: var(--color-ui-text);
        margin: 0;
    }

    .slot-grid {
        display: grid;
        gap: 8px;
    }
    .backpack {
        /* 4 rows of 7 = 28 slots */
        grid-template-columns: repeat(7, 1fr);
    }
    .hotbar {
        grid-template-columns: repeat(7, 1fr);
    }

    .divider {
        height: 1px;
        background: var(--color-ui-border);
        margin: 1.5em 0;
    }

    .inventory-slot {
        width: 100%;
        aspect-ratio: 1 / 1;
        background: var(--color-ui-inset);
        border-radius: var(--border-radius-small);
        border: 1px solid var(--color-ui-border);
        box-shadow: inset 0 2px 4px rgba(0,0,0,0.1);
        position: relative;
    }

    .empty-slot {
        width: 100%;
        height: 100%;
    }

    .hotbar-key {
        position: absolute;
        top: 4px;
        left: 4px;
        font-size: 0.75rem;
        font-weight: 600;
        color: var(--color-ui-text);
        opacity: 0.5;
    }

    .item {
        width: 100%;
        height: 100%;
        display: grid;
        place-items: center;
        padding: 8px;
        box-sizing: border-box;
        cursor: grab;
    }
    .item:active {
        cursor: grabbing;
    }

    .item-icon {
        width: 100%;
        height: 100%;
        object-fit: contain;
        image-rendering: pixelated;
        /* Prevents the icon itself from being dragged */
        pointer-events: none;
    }

    .item-quantity {
        position: absolute;
        bottom: 4px;
        right: 6px;
        font-size: 0.9rem;
        font-weight: 600;
        color: var(--color-ui-text);
        text-shadow: 0 1px 1px rgba(255, 255, 255, 0.7);
        pointer-events: none;
    }
</style>