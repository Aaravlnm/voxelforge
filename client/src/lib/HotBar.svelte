<script lang="ts">
    import { inventoryStore } from './InventoryStore';
    import type { InventorySlot } from '$lib/types';

    // We get the selected card and the onSelect callback from the parent page
    let {
        selectedSlot, // We now track the *slot index*
        onSelectSlot,
        onOpenInventory
    } = $props<{
        selectedSlot: number | null;
        onSelectSlot: (slotIndex: number) => void;
        onOpenInventory: () => void;
    }>();

    const hotbarSize = 7;

    const hotbarSlots = $derived(() => {
        const slots: (InventorySlot | null)[] = new Array(hotbarSize).fill(null);
        for (const [index, slot] of $inventoryStore.entries()) {
            if (index >= 0 && index < hotbarSize) {
                slots[index] = slot;
            }
        }
        return slots;
    });

    /**
     * Helper to correctly format the icon URL,
     * handling spaces or special characters.
     */
    function getIconPath(cardType: string): string {
        const lower = cardType.toLowerCase();
        const named = lower.replace(/ /g, '_');
        return `/assets/icons/cards/${named}.png`;
    }
</script>

<div class="hotbar-tray">
    <div class="slots-container">
        {#each hotbarSlots() as slot, index (index)}
            <div class="slot-wrapper">
                <button
                        class="hotbar-slot"
                        class:selected={selectedSlot === index}
                        class:empty={!slot}
                        onclick={() => onSelectSlot(index)}
                        title={slot?.card_type_id ?? 'Empty'}
                        disabled={!slot}
                >
                    {#if slot}
                        <img
                                src={getIconPath(slot.card_type_id)}
                                alt={slot.card_type_id}
                                class="slot-icon"
                        />
                        <div class="slot-quantity">x{slot.quantity}</div>
                    {/if}
                    <div class="slot-keybind">{index + 1}</div>
                </button>
            </div>
        {/each}
    </div>

    <div class="divider"></div>

    <button class="icon-button" onclick={onOpenInventory} aria-label="Open Inventory">
        <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="1 6 1 22 8 18 16 22 23 18 23 2 16 6 8 2 1 6"></polygon><line x1="8" y1="2" x2="8" y2="18"></line><line x1="16" y1="6" x2="16" y2="22"></line></svg>
    </button>
</div>

<style>
    .hotbar-tray {
        display: flex;
        align-items: center;
        gap: 8px;
        background: var(--color-ui-base);
        color: var(--color-ui-text);
        padding: 10px;
        border-radius: var(--border-radius-large);
        box-shadow:
                inset 0 1px 1px rgba(255, 255, 255, 0.7),
                0 5px 15px rgba(0, 0, 0, 0.3);
        border: 1px solid var(--color-ui-border);
    }
    .slots-container {
        display: flex;
        gap: 8px;
    }
    .slot-wrapper {
        position: relative;
    }
    .hotbar-slot {
        width: 64px;
        height: 64px;
        background: var(--color-ui-inset);
        box-shadow: inset 0 2px 4px rgba(0, 0, 0, 0.2);
        border-radius: var(--border-radius-small);
        border: 1px solid var(--color-ui-border);
        transition: all 0.2s ease;
        position: relative;
        padding: 4px;
        box-sizing: border-box;
    }
    .hotbar-slot.empty {
        opacity: 0.6;
        cursor: default;
    }
    .hotbar-slot:not(.empty):hover {
        border-color: #333;
    }
    .hotbar-slot.selected {
        border-color: var(--color-accent-jade);
        box-shadow:
                inset 0 2px 4px rgba(0, 0, 0, 0.2),
                0 0 12px 0px var(--color-accent-jade);
    }
    .slot-icon {
        width: 100%;
        height: 100%;
        object-fit: contain;
        image-rendering: pixelated;
    }
    .slot-quantity {
        position: absolute;
        bottom: 4px;
        right: 6px;
        font-size: 0.9rem;
        font-weight: 600;
        color: var(--color-ui-text);
        text-shadow: 0 1px 1px rgba(255, 255, 255, 0.7);
    }
    .slot-keybind {
        position: absolute;
        top: 4px;
        left: 4px;
        background: rgba(0, 0, 0, 0.5);
        color: var(--color-text-primary);
        font-size: 0.75rem;
        padding: 2px 5px;
        border-radius: 4px;
    }
    .icon-button {
        padding: 8px;
        border-radius: var(--border-radius-small);
        background: var(--color-ui-base);
        border: 1px solid var(--color-ui-border);
        color: var(--color-ui-text);
        transition: all 0.2s ease;
    }
    .icon-button:hover {
        background: var(--color-ui-inset);
        border-color: #333;
    }
    .divider {
        width: 1px;
        height: 48px;
        background: var(--color-ui-border);
        margin: 0 4px;
    }
</style>