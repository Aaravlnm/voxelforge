<script lang="ts">
    import Modal from '$lib/Modal.svelte';
    import type { UnclaimedReward } from '$lib/types';

    let {
        rewards,
        onClose,
        onClaim,
        isClaiming,
        size
    } = $props<{
        rewards: UnclaimedReward[];
        onClose: () => void;
        onClaim: () => void;
        isClaiming: boolean;
        size?: 'small' | 'default' | 'large';
    }>();

    function getCurrencyIcon(currencyType: string): string {
        return `/assets/icons/currency/${currencyType.toLowerCase()}_coin.png`;
    }
</script>

<Modal {onClose} {size}>
    <div class="claim-wrapper">
        <div class="claim-header">
            <h2>Rewards Available</h2>
            <p>You have new items waiting to be claimed!</p>
        </div>

        <div class="reward-list">
            {#each rewards as reward}
                <div class="reward-item">
                    <img src={getCurrencyIcon(reward.currency_type)} alt={reward.currency_type} class="reward-icon" />
                    <span class="reward-amount">+{reward.amount}</span>
                    <span class="reward-type">{reward.currency_type}</span>
                </div>
            {/each}
        </div>

        <button class="claim-all-button" onclick={onClaim} disabled={isClaiming}>
            {isClaiming ? 'Claiming...' : 'Claim All'}
        </button>
    </div>
</Modal>

<style>
    .claim-wrapper {
        width: 100%;
        /* No max-width needed, the modal handles it */
    }

    .claim-header {
        text-align: center;
        border-bottom: 1px solid var(--panel-border);
        padding-bottom: 1em;
        margin-bottom: 1.5em;
    }
    .claim-header h2 {
        margin: 0 0 0.25em 0;
        color: var(--color-text-primary);
    }
    .claim-header p {
        margin: 0;
        font-size: 1rem;
        color: var(--color-text-secondary);
    }

    .reward-list {
        display: flex;
        flex-direction: column;
        gap: 12px;
        margin-bottom: 2em;
        max-height: 300px;
        overflow-y: auto;
        padding-right: 5px; /* Space for scrollbar */
    }

    .reward-item {
        display: flex;
        align-items: center;
        gap: 12px;
        background: rgba(0, 0, 0, 0.2); /* Darker inset plate */
        padding: 0.8em;
        border-radius: var(--border-radius-small);
        border: 1px solid var(--panel-border);
    }

    .reward-icon {
        width: 32px;
        height: 32px;
    }

    .reward-amount {
        font-size: 1.1rem;
        font-weight: 600;
        color: var(--color-success);
    }

    .reward-type {
        font-size: 1rem;
        color: var(--color-text-primary);
        text-transform: capitalize;
    }

    /* 3. New "Gold" gradient button style */
    .claim-all-button {
        width: 100%;
        background-image: linear-gradient(to right, var(--color-accent-gold) 0%, #ff8f00 100%);
        color: var(--color-bg-deep);
        border: none;
        padding: 0.8em 1em;
        border-radius: var(--border-radius-small);
        font-size: 1.1rem;
        font-weight: 600;
        transition: all 0.2s ease;
        box-shadow: 0 4px 15px rgba(255, 193, 7, 0.3);
    }
    .claim-all-button:hover:not(:disabled) {
        transform: translateY(-2px);
        box-shadow: 0 6px 20px rgba(255, 193, 7, 0.4);
    }
    .claim-all-button:disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
</style>