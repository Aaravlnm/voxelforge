import { writable, derived, type Writable } from 'svelte/store';

// Define the shape of a toast
export type ToastType = 'info' | 'success' | 'error';

export interface Toast {
    id: number;
    message: string;
    type: ToastType;
}

// Private state. We use a writable store.
const toasts: Writable<Toast[]> = writable([]);
let toastId = 0;

/**
 * Adds a new toast. This is the public function we'll call.
 * It automatically sets a timer to remove the toast.
 */
function add(message: string, type: ToastType = 'info', duration: number = 3000) {
    const id = toastId++;

    // Add the new toast to the array
    toasts.update((all) => [...all, { id, message, type }]);

    // Set a timer to automatically remove it
    setTimeout(() => {
        toasts.update((all) => all.filter((t) => t.id !== id));
    }, duration);
}

// This is the public API for our store
export const toastStore = {
    // We use `derived` to create a read-only store
    // that components can subscribe to.
    toasts: derived(toasts, ($toasts) => $toasts),

    /**
     * Adds a new toast notification.
     * @param message The text to display.
     * @param type 'info', 'success', or 'error' for styling.
     * @param duration Optional duration in ms (default 3000).
     */
    add,
};