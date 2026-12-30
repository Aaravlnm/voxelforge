<script lang="ts">
    let {
        count,
        onClick
    } = $props<{
        count: number;
        onClick: () => void;
    }>();

    let canClaim = $derived(count > 0);
</script>

<button
        class="claim-button"
        disabled={!canClaim}
        onclick={onClick}
        aria-label="Claim Rewards"
>
    <span class="text">Claim Rewards</span>

    {#if canClaim}
        <div class="notification-badge">{count}</div>
    {/if}
</button>

<style>
    .claim-button {
        /* "Gold" gradient button */
        background-image: linear-gradient(to right, var(--color-accent-gold) 0%, var(--color-accent-orange) 100%);
        box-shadow: 0 4px 15px rgba(255, 193, 7, 0.3);

        border-radius: var(--border-radius-large);
        border: 1px solid rgba(255, 255, 255, 0.2);
        padding: 0.8em 1.2em;
        cursor: pointer;
        transition: all 0.2s ease;
        position: relative;

        font-size: 0.9rem;
        font-weight: 600;
        color: #333; /* Dark text */
    }

    .claim-button:hover:not(:disabled) {
        transform: scale(1.05);
        box-shadow: 0 6px 20px rgba(255, 193, 7, 0.4);
    }
    .claim-button:disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }

    .text {
        /* This ensures the text is on top of any pseudo-elements */
        position: relative;
        z-index: 2;
    }

    .notification-badge {
        position: absolute;
        top: -5px;
        right: -5px;
        background: var(--color-error);
        color: white;
        font-size: 0.75rem;
        font-weight: bold;
        border-radius: 50%;
        width: 22px;
        height: 22px;
        display: grid;
        place-items: center;
        line-height: 1;
        border: 2px solid var(--color-text-primary);
    }

    /* Bouncing badge from the mock */
    .claim-button:not(:disabled) {
        animation: bounce-badge 1s infinite 1s;
    }

    @keyframes bounce-badge {
        0%, 100% {
            transform: translateY(0);
        }
        50% {
            transform: translateY(-4px);
        }
    }
</style>