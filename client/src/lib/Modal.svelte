<script lang="ts">
    import { browser } from '$app/environment';

    let {
        onClose,
        size = 'default',
        children
    } = $props<{
        onClose: () => void;
        size?: 'small' | 'default' | 'large';
        children: any;
    }>();

    // --- Scroll-lock effect ---
    $effect(() => {
        if (!browser) return;

        const originalOverflow = document.body.style.overflow;
        document.body.style.overflow = 'hidden';

        return () => {
            document.body.style.overflow = originalOverflow;
        };
    });

    // --- Backdrop click handler (replaces old |self) ---
    function handleBackdropClick(e: MouseEvent) {
        // only trigger on backdrop itself, not inner modal
        if (e.target === e.currentTarget) onClose();
    }

    // --- Keyboard accessibility handler (Enter/Space to close) ---
    function handleBackdropKey(e: KeyboardEvent) {
        if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            onClose();
        }
    }
</script>

<svelte:window on:keydown={(e) => e.key === 'Escape' && onClose()} />

<div
        class="backdrop"
        role="button"
        tabindex="0"
        aria-label="Close modal"
        onclick={handleBackdropClick}
        onkeydown={handleBackdropKey}
>
    <div
            class="modal-content {size}"
            role="dialog"
            aria-modal="true"
            tabindex="-1"
            onclick={(e) => e.stopPropagation()}
    >
        <button
                class="close-button"
                type="button"
                aria-label="Close modal"
                onclick={onClose}
        >
            &times;
        </button>
        {@render children()}
    </div>
</div>

<style>
    .backdrop {
        /* Unchanged: Dark, blurry backdrop is correct */
        background: rgba(0, 0, 0, 0.5);
        backdrop-filter: blur(4px);
        border: none;
        padding: 0;
        width: 100%;
        height: 100%;
        text-align: inherit;
        font: inherit;
        color: inherit;

        position: fixed;
        inset: 0;
        z-index: 100;
        display: grid;
        place-items: center;
        animation: fade-in 0.2s ease;

        /* Reset button styles */
    }

    .modal-content {
        /* 1. NEW "STONE" THEME */
        background: var(--color-ui-base);
        color: var(--color-ui-text);

        border: 1px solid var(--color-ui-border);
        border-radius: var(--border-radius-large);

        padding: 1.5em;
        max-height: 85vh;
        overflow-y: auto;
        box-shadow: 0 10px 30px rgba(0, 0, 0, 0.3);
        animation: zoom-in 0.2s ease-out;
    }

    /* 2. Size styles are unchanged and correct */
    .modal-content.small {
        width: 90vw;
        max-width: 420px;
    }
    .modal-content.default {
        width: 90vw;
        max-width: 600px;
    }
    .modal-content.large {
        width: 90vw;
        max-width: 1200px; /* For the shop */
    }

    .close-button {
        /* Unchanged, but will inherit new text color */
        position: absolute;
        top: 10px;
        right: 15px;
        font-size: 2em;
        line-height: 1;
        color: var(--color-ui-text);
        opacity: 0.5;
        transition: all 0.2s ease;
        padding: 0.25em;
        z-index: 10;
    }
    .close-button:hover {
        opacity: 1;
        color: var(--color-error);
    }
    @keyframes fade-in {
        from { background: rgba(0, 0, 0, 0); }
        to { background: rgba(0, 0, 0, 0.5); }
    }
    @keyframes zoom-in {
        from { transform: scale(0.95); opacity: 0; }
        to { transform: scale(1); opacity: 1; }
    }
</style>
