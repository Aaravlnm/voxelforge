import { writable, type Writable } from 'svelte/store';
import { browser } from '$app/environment';
import type { LogicalPosition } from '$lib/GameClient';
import { goto } from '$app/navigation';

interface User {
    user_id: string;
    username: string;
}

interface AuthState {
    token: string | null;
    user: User | null;
    spawnPosition: LogicalPosition | null; // fetched at runtime
}

function getInitialState(): AuthState {
    if (!browser) return { token: null, user: null, spawnPosition: null };

    const token = localStorage.getItem('auth_token');
    const userJson = localStorage.getItem('auth_user');

    if (token && userJson) {
        try {
            const user: User = JSON.parse(userJson);
            return { token, user, spawnPosition: null };
        } catch {
            localStorage.removeItem('auth_token');
            localStorage.removeItem('auth_user');
        }
    }

    return { token: null, user: null, spawnPosition: null };
}

export const authStore: Writable<AuthState> = writable(getInitialState());

// Only persist token + user
authStore.subscribe((state) => {
    if (!browser) return;
    if (state.token && state.user) {
        localStorage.setItem('auth_token', state.token);
        localStorage.setItem('auth_user', JSON.stringify(state.user));
    } else {
        localStorage.removeItem('auth_token');
        localStorage.removeItem('auth_user');
    }
});

export function logout() {
    authStore.set({ token: null, user: null, spawnPosition: null});

    // 2. Clear the one-time spawn position
    if (browser) {
        sessionStorage.removeItem('initial_spawn_pos');
    }

    // 3. Force the redirect.
    // We add a `replaceState` to clear the browser history
    // so the user can't click "back" into the game.
    goto('/auth', { replaceState: true });
}

export function setAuth(token: string, user: User, spawnPosition: LogicalPosition | null) {
    authStore.set({ token, user, spawnPosition });
}
