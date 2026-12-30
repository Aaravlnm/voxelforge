<script lang="ts">
    import { authStore, setAuth } from '$lib/AuthStore';
    import { goto } from '$app/navigation';
    import { onMount } from 'svelte';
    import {toastStore} from "$lib/toastStore";

    let username = $state('');
    let password = $state('');
    let isLogin = $state(true);
    let isLoading = $state(false);

    // If the user is already logged in, send them to the game
    onMount(() => {
        if ($authStore.token) {
            goto('/'); // Redirect to main game page
        }
    });

    async function handleSubmit() {
        if (isLoading) return;
        isLoading = true;
        const url = isLogin ? '/api/login' : '/api/register';

        try {
            const response = await fetch(url, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ username, password }),
            });

            if (!response.ok) {
                const errorText = await response.text();
                throw new Error(errorText || `Error: ${response.statusText}`);
            }

            const data = await response.json(); // { token, user }

            if (!data.token || !data.user) {
                throw new Error('Invalid response from server.');
            }

            // Step 1: Save token + user
            setAuth(data.token, data.user, null);

            // Step 2: Fetch live spawn position (from backend)
            const spawnResponse = await fetch('/api/spawn', {
                headers: { 'Authorization': `Bearer ${data.token}` },
            });

            if (!spawnResponse.ok) throw new Error('Failed to fetch spawn position');
            const spawn = await spawnResponse.json(); // { x, y, z }

            // Step 3: Update store in memory
            authStore.update(state => ({ ...state, spawnPosition: spawn }));

            // Step 4: Redirect to game
            goto('/');

        } catch (err: any) {
            toastStore.add(err.message, 'error');
        } finally {
            isLoading = false;
        }
    }

</script>

<div class="auth-container">
    <form class="auth-form" onsubmit={handleSubmit}>
        <h1>{isLogin ? 'Welcome Back!' : 'Create Account'}</h1>
        <p>{isLogin ? 'Log in to VoxelForge.' : 'Enter the world.'}</p>

        <div class="input-group">
            <label for="username">Username</label>
            <input
                    id="username"
                    type="text"
                    bind:value={username}
                    required
                    placeholder="Player_123"
            />
        </div>

        <div class="input-group">
            <label for="password">Password</label>
            <input
                    id="password"
                    type="password"
                    bind:value={password}
                    minlength="6"
                    required
                    placeholder="••••••••"
            />
        </div>

        <button type="submit" class="submit-button" disabled={isLoading}>
            {isLoading ? '...' : (isLogin ? 'Login' : 'Register')}
        </button>

        <button type="button" class="toggle-button" onclick={() => (isLogin = !isLogin)}>
            {isLogin ? 'Need an account? Register' : 'Have an account? Login'}
        </button>
    </form>
</div>

<style>
    .auth-container {
        display: grid;
        place-items: center;
        min-height: 100vh;
        background: var(--color-ui-base); /* Light base */
    }
    .auth-form {
        background: #ffffff;
        padding: 2.5em;
        border-radius: var(--border-radius-large);
        box-shadow: 0 10px 30px rgba(0, 0, 0, 0.1);
        width: 100%;
        max-width: 400px;
        text-align: center;
        border: 1px solid var(--color-ui-border);
    }

    h1 {
        color: var(--color-ui-text);
        margin: 0 0 0.25em;
    }

    p {
        color: #555;
        margin-bottom: 2em;
    }

    .input-group {
        margin-bottom: 1.5rem;
        text-align: left;
    }
    .input-group label {
        display: block;
        margin-bottom: 0.5rem;
        font-weight: 600;
        color: var(--color-ui-text);
    }
    .input-group input {
        width: 100%;
        padding: 0.8em;
        border: 1px solid var(--color-ui-border);
        border-radius: var(--border-radius-small);
        box-sizing: border-box;
        font-size: 1rem;
        color: var(--color-ui-text);
    }
    .input-group input:focus {
        border-color: var(--color-accent-blue);
        box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.2);
        outline: none;
    }

    .submit-button {
        width: 100%;
        padding: 0.8em;
        border: none;
        border-radius: var(--border-radius-small);
        background: var(--color-accent-jade);
        color: var(--color-bg-deep);
        font-size: 1rem;
        font-weight: 600;
        transition: all 0.2s ease;
    }
    .submit-button:hover:not(:disabled) {
        box-shadow: 0 0 10px var(--color-accent-jade);
    }
    .submit-button:disabled {
        opacity: 0.5;
        cursor: wait;
    }

    .toggle-button {
        margin-top: 1.5em;
        font-size: 0.9rem;
        color: var(--color-accent-blue);
        font-weight: 500;
    }
</style>