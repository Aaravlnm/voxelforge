<script lang="ts">
    import { cardDefinitionsStore, type CardDefinition } from './ShopStore';
    import { authStore } from './AuthStore';
    import { currencyStore, type CurrencyItem, setCurrencyAmount} from './CurrencyStore';
    import { get } from 'svelte/store';
    import { toastStore } from './toastStore';
    import Modal from '$lib/Modal.svelte';
    import {updateInventorySlot} from "$lib/InventoryStore";
    import type {InventorySlot} from "$lib/types";

    let {
        onClose, // Callback to close the overlay
    } = $props<{
        onClose: () => void;
    }>();

    let buyingState = $state<{ [cardId: string]: boolean }>({}); // Track which item is being bought

    let definitions = $derived($cardDefinitionsStore);
    const currencies = $derived($currencyStore);

    function getIconPath(cardType: string): string {
        const lower = cardType.toLowerCase();
        const named = lower.replace(/ /g, '_');
        return `/assets/icons/cards/${named}.png`;
    }

    function getCurrencyIcon(currencyType: string): string {
        // Assuming currency names are simple (e.g., "common", "rare")
        return `/assets/icons/currency/${currencyType.toLowerCase()}_coin.png`;
    }

    async function handleBuy(card: CardDefinition) {
        const authToken = get(authStore).token;
        if (!authToken || buyingState[card.card_type_id] || !card.cost_currency_type || !card.cost_amount) {
            return; // Not buyable or already buying
        }

        buyingState[card.card_type_id] = true; // Set buying state
        try {
            const response = await fetch('/api/shop/buy', {
                method: 'POST',
                headers: {
                    Authorization: `Bearer ${authToken}`,
                    'Content-Type': 'application/json',
                },
                body: JSON.stringify({
                    card_type_id: card.card_type_id,
                    quantity: 1, // Buy one at a time for MVP
                }),
            });

            const data: {
                success: boolean;
                error?: string;
                updated_slot?: InventorySlot;
                updated_currency_item?: CurrencyItem;
            } = await response.json();

            if (!response.ok || !data.success) {
                throw new Error(data.error || 'Failed to buy card');
            }

            // Success! Update stores
            if (data.updated_slot) {
                updateInventorySlot(data.updated_slot);
            }
            if (data.updated_currency_item) {
                setCurrencyAmount(data.updated_currency_item);
            }
            // Optionally show a success message via showError (e.g., green color)
            toastStore.add(`Bought 1 ${card.card_type_id}!`, 'success');

        } catch (err: any) {
            toastStore.add(err.message || 'Failed to buy card', 'error');
        } finally {
            buyingState[card.card_type_id] = false; // Reset buying state
        }
    }
</script>

<Modal {onClose} size="large">
    <div class="shop-header">
        <h2>Shop</h2>
        <div class="currency-display">
            {#each Array.from(currencies.entries()) as [type, amount]}
        <span>
          {amount}
            <img src={getCurrencyIcon(type)} alt={type} class="currency-icon-small" />
        </span>
            {/each}
            {#if currencies.size === 0}
                <span>0 <span class="currency-type">currency</span></span>
            {/if}
        </div>
    </div>

    <div class="item-grid">
        {#if definitions.length === 0}
            <p>Loading shop...</p>
        {:else}
            {#each definitions as card}
                <div class="shop-card">
                    <div class="card-icon-area">
                        <img src={getIconPath(card.card_type_id)} alt={card.card_type_id} class="item-icon" />
                    </div>

                    <div class="card-info">
                        <span class="item-name">{card.card_type_id}</span>
                        <span class="item-rarity">{card.rarity}</span>
                    </div>

                    {#if card.cost_currency_type && card.cost_amount}
                        {@const userHas = currencies.get(card.cost_currency_type) ?? 0}
                        {@const canAfford = userHas >= card.cost_amount}

                        <button
                                class="buy-button"
                                class:affordable={canAfford}
                                class:unaffordable={!canAfford}
                                disabled={buyingState[card.card_type_id] || !canAfford}
                                onclick={() => handleBuy(card)}
                        >
                            <div class="price-tag">
                                <img src={getCurrencyIcon(card.cost_currency_type)} alt={card.cost_currency_type} />
                                <span>{card.cost_amount}</span>
                            </div>
                            <span class="buy-text">{buyingState[card.card_type_id] ? '...' : 'Buy'}</span>
                        </button>
                    {:else}
                        <button class="buy-button" disabled>
                            <span>Not for sale</span>
                        </button>
                    {/if}
                </div>
            {/each}
        {/if}
    </div>
</Modal>

<style>
    .shop-header {
        border-bottom: 1px solid var(--color-ui-border);
        padding-bottom: 1em;
        margin-bottom: 1.5em;
        display: flex;
        justify-content: space-between;
        align-items: center;
    }
    .shop-header h2 {
        margin: 0;
        color: var(--color-ui-text);
    }
    .currency-display {
        display: flex;
        gap: 1.5em;
        font-size: 1rem;
        font-weight: 600;
    }
    .currency-display span {
        display: flex;
        align-items: center;
        gap: 0.4em;
    }
    .currency-icon-small {
        width: 18px;
        height: 18px;
    }

    .item-grid {
        display: grid;
        /* Responsive grid: creates as many 220px columns as fit */
        grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
        gap: 20px;
        padding-top: 5px; /* So card shadows are visible */
    }

    .shop-card {
        display: flex;
        flex-direction: column;
        /* Use the mock's panel style */
        background: var(--color-ui-inset); /* Lighter card */
        border: 1px solid var(--color-ui-border);
        border-radius: var(--border-radius-large);
        box-shadow: 0 4px 10px rgba(0,0,0,0.2);
        overflow: hidden;
        transition: all 0.2s ease;
    }
    .shop-card:hover {
        transform: translateY(-5px);
        box-shadow: 0 8px 20px rgba(0,0,0,0.2);
    }

    .card-icon-area {
        width: 100%;
        aspect-ratio: 1 / 1;
        background: rgba(0, 0, 0, 0.05);
        display: grid;
        place-items: center;
        padding: 1.5em;
        box-sizing: border-box;
    }
    .item-icon {
        width: 100%;
        height: 100%;
        object-fit: contain;
        image-rendering: pixelated;
    }

    /* 4. THIS IS THE FIX for the text layout */
    .card-info {
        padding: 0.75em 1em;
        text-align: center;
        border-bottom: 1px solid var(--color-ui-border);
        /* This ensures the flex-direction: column is applied */
        display: flex;
        flex-direction: column;
    }

    .item-name {
        font-weight: 600;
        color: var(--color-ui-text);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    .item-rarity {
        font-size: 0.8rem;
        color: var(--color-text-secondary);
        text-transform: capitalize;
    }

    /* "Jade" Button */
    .buy-button {
        background: var(--color-accent-jade);
        color: var(--color-ui-text); /* Dark text */
        border: none;
        font-weight: 600;
        transition: all 0.2s ease;
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.75em 1em;
        font-size: 1rem;
    }
    .buy-text {
        font-weight: 700;
    }
    .price-tag {
        display: flex;
        align-items: center;
        gap: 6px;
        font-weight: 700;
        color: var(--color-accent-gold);
    }
    .price-tag img {
        width: 20px;
        height: 20px;
    }
    .buy-button.affordable:hover:not(:disabled) {
        background: #00ffb0;
        box-shadow: 0 0 15px var(--color-accent-jade);
    }
    .buy-button.unaffordable {
        background: var(--color-error);
        color: var(--color-ui-base);
    }
    .buy-button.unaffordable .price-tag {
        color: var(--color-ui-base);
    }
    .buy-button:disabled {
        opacity: 0.6;
        cursor: not-allowed;
    }
    .buy-button:disabled:not(.unaffordable) {
        background: var(--color-ui-inset);
        color: var(--color-ui-text);
        opacity: 0.6;
    }
</style>