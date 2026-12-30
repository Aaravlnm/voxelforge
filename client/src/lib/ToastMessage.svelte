<script lang="ts">
    import type { Toast } from './toastStore';

    // This component receives a single 'toast' object as a prop
    let { toast } = $props<{ toast: Toast }>();
</script>

<div class="toast" data-type={toast.type}>
    {toast.message}
</div>

<style>
    .toast {
        /* 1. OPAQUE "Stone" background */
        background: var(--color-ui-base);
        border: 1px solid var(--color-ui-border);
        border-radius: var(--border-radius-small);
        color: var(--color-ui-text); /* Dark text */
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.2);

        padding: 1em 1.5em;
        font-size: 1rem;
        font-weight: 500;
        width: 320px;
        max-width: 90vw;

        animation: slide-in 0.3s cubic-bezier(0.16, 1, 0.3, 1);

        /* 2. Colored top-border */
        border-top: 3px solid var(--color-accent-blue); /* Default to info */
    }

    .toast[data-type="success"] {
        border-top-color: var(--color-success);
    }
    .toast[data-type="error"] {
        border-top-color: var(--color-error);
    }

    @keyframes slide-in {
        from { transform: translateX(100%); opacity: 0; }
        to { transform: translateX(0); opacity: 1; }
    }
</style>