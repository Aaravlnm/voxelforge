<script lang="ts">
    import { logout } from '$lib/AuthStore';

    let { onClose } = $props<{ onClose: () => void }>();

    function handleLogout() {
        onClose();
        logout();
    }

    function handleBackdropClick(e: MouseEvent) {
        if (e.target === e.currentTarget) onClose();
    }

    function handleBackdropKey(e: KeyboardEvent) {
        if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) {
            e.preventDefault();
            onClose();
        }
    }
</script>
<div
        class="popover-backdrop"
        onclick={handleBackdropClick}
        role="button"
        tabindex="0"
        aria-label="Close menu"
        onkeydown={handleBackdropKey}
>
    <div class="popover-content">
        <button class="menu-item" onclick={handleLogout}>
            <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"></path><polyline points="16 17 21 12 16 7"></polyline><line x1="21" y1="12" x2="9" y2="12"></line></svg>
            <span>Logout</span>
        </button>
    </div>
</div>

<style>
    .popover-backdrop {
        background: transparent;
        border: none;
        padding: 0;
        width: 100%;
        height: 100%;
        text-align: inherit;
        font: inherit;
        color: inherit;

        position: fixed;
        inset: 0;
        z-index: 90;
    }

    .popover-content {
        position: absolute;
        top: 75px; /* Below the top bar */
        right: 20px;

        background: var(--color-ui-base);
        border: 1px solid var(--color-ui-border);
        border-radius: var(--border-radius-small);
        box-shadow: 0 5px 15px rgba(0,0,0,0.2);
        padding: 8px;
        animation: fade-in-down 0.2s ease-out;
    }

    .menu-item {
        display: flex;
        align-items: center;
        gap: 10px;
        padding: 0.8em 1em;
        width: 100%;
        border-radius: 4px;
        font-weight: 500;
        color: var(--color-ui-text);
    }
    .menu-item:hover {
        background: var(--color-ui-inset);
    }
    .menu-item svg {
        color: var(--color-error);
    }

    @keyframes fade-in-down {
        from { opacity: 0; transform: translateY(-10px); }
        to { opacity: 1; transform: translateY(0); }
    }
</style>