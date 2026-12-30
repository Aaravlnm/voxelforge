<script>
    import '../app.css'; // <-- 1. Import our new global styles
    import { toastStore } from '$lib/toastStore';
    import ToastMessage from '$lib/ToastMessage.svelte';
    import { quintOut } from 'svelte/easing';
    import { crossfade } from 'svelte/transition';

    const toasts = toastStore.toasts;

    // `crossfade` provides a smooth animation as toasts are added/removed.
    const [send, receive] = crossfade({
        duration: 250,
        easing: quintOut,
    });
</script>

<slot />

<div class="toast-wrapper">
    {#each $toasts as toast (toast.id)}
        <div in:send={{ key: toast.id }} out:receive={{ key: toast.id }}>
            <ToastMessage {toast} />
        </div>
    {/each}
</div>

<style>
    .toast-wrapper {
        position: fixed;
        /* New Position: Top-Right */
        top: 20px;
        right: 20px;
        z-index: 200;
        display: flex;
        flex-direction: column;
        gap: 10px;
        align-items: flex-end; /* Aligns toasts to the right */
    }
</style>