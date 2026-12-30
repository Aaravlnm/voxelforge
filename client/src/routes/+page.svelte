<script lang="ts">
    // --- (All imports are correct) ---
    import { GameClient } from '$lib/GameClient';
    import { VoxelRenderer } from '$lib/VoxelRenderer';
    import { goto } from '$app/navigation';
    import { get } from 'svelte/store';
    import { authStore, logout } from '$lib/AuthStore';
    import { inventoryStore, setInventory, updateInventorySlot } from '$lib/InventoryStore';
    import {type CurrencyItem, setCurrency, updateCurrency} from '$lib/CurrencyStore';
    import { fetchCardDefinitions } from "$lib/ShopStore";
    import { toastStore } from '$lib/toastStore';
    import type { UnclaimedReward, WorldTime } from '$lib/types';

    import Hotbar from '$lib/Hotbar.svelte';
    import ShopOverlay from '$lib/ShopOverlay.svelte';
    import ClaimButton from '$lib/ClaimButton.svelte';
    import ClaimOverlay from '$lib/ClaimOverlay.svelte';
    import BackpackOverlay from '$lib/BackpackOverlay.svelte';
    import SettingsMenu from '$lib/SettingsMenu.svelte';
    import ReticleRing from '$lib/ReticleRing.svelte';

    // --- State (unchanged) ---
    let canvasEl = $state<HTMLCanvasElement>();
    let gameClient: GameClient;
    let renderer: VoxelRenderer;

    let connectionStatus = $state('Connecting...');
    let isLocked = $state(false);
    let cooldownTimer = $state(0);
    let totalCooldown = $state(0);
    let cooldownInterval = $state<ReturnType<typeof setInterval> | null>(null);

    let isShopOpen = $state(false);
    let isClaimModalOpen = $state(false);
    let isBackpackOpen = $state(false);
    let isSettingsOpen = $state(false);

    let username = $derived($authStore.user?.username ?? 'Player');
    let timeOfDay = $state('00:00');
    let dayCount = $state('Day 0');
    let unclaimedRewards = $state<UnclaimedReward[]>([]);
    let isClaiming = $state(false);

    let selectedSlot = $state<number | null>(null);

    // --- 1. FIX: Unified Setup Effect ---
    // This single effect handles auth, canvas checking, and all setup.
    $effect(() => {
        // 1. Check for auth token
        const authToken = get(authStore).token;
        if (!authToken) {
            goto('/auth');
            return;
        }

        // 2. Check for canvas (this makes the type error impossible)
        if (!canvasEl) {
            return; // This effect will re-run when canvasEl is ready
        }

        // --- We now have a token AND a canvas, proceed with setup ---
        let internalGameClient: GameClient;
        let internalRenderer: VoxelRenderer;

        async function setupGameAndConnect(token: string) {
            try {
                // 3. Fetch all game state
                const response = await fetch('/api/game-state', {
                    headers: { Authorization: `Bearer ${token}` }
                });
                if (!response.ok) throw new Error(await response.text());
                const data = await response.json();
                if (!data.user || !data.spawn_position || !data.world_time) {
                    throw new Error("Invalid game state from server.");
                }

                // 4. Populate stores
                setInventory(data.inventory_slots);
                setCurrency(data.currency_inventory);
                unclaimedRewards = data.unclaimed_rewards;
                updateClock(data.world_time);

                // 5. Initialize Renderer & Client (assign to outer vars)
                renderer = new VoxelRenderer(canvasEl); // This is now safe
                gameClient = new GameClient('ws://localhost:8080/ws');

                // Store local references for cleanup
                internalGameClient = gameClient;
                internalRenderer = renderer;

                // 6. Set initial position
                renderer.setInitialPosition(data.spawn_position.x + 0.5, data.spawn_position.y, data.spawn_position.z + 0.5);

                // 7. Wire up WebSocket callbacks
                gameClient.onConnect = () => connectionStatus = '✅ Connected';
                gameClient.onDisconnect = () => connectionStatus = '❌ Disconnected';
                gameClient.onError = (error) => {
                    connectionStatus = `❌ Error: ${error}`;
                    toastStore.add('Connection failed. Please log in again.', 'error');
                    logout();
                };
                gameClient.onTileUpdate = (data) => renderer.addVoxel(data);
                gameClient.onGameError = (message) => toastStore.add(message, 'error');
                gameClient.onActionSuccess = (data) => {
                    if (data.updated_slot) {
                        updateInventorySlot(data.updated_slot);
                    }
                    startCooldown(data.cooldown_duration);
                };
                gameClient.onTimeUpdate = (data) => {
                    console.log("TIME UPDATE RECEIVED:", data);
                    updateClock(data)
                };

                // 8. Connect
                gameClient.connect(token);

                document.addEventListener('pointerlockchange', handlePointerLockChange);
                document.addEventListener('keydown', handleKeyDown);

            } catch (err: any) {
                // Handle auth errors
                const msg = err.message || 'Unknown error';
                if (msg.includes('ExpiredSignature') || msg.includes('InvalidToken')) {
                    toastStore.add('Session expired. Please log in again.', 'error');
                    logout();
                } else {
                    toastStore.add(`Failed to load game state: ${msg}`, 'error');
                }
            }
        }

        setupGameAndConnect(authToken);

        // Fetch non-critical data
        fetchCardDefinitions(authToken).then(error => {
            if (error) toastStore.add(`Failed to load shop: ${error}`, 'error');
        });

        // 9. Return the cleanup function
        return () => {
            if (cooldownInterval) clearInterval(cooldownInterval);
            if (internalGameClient) internalGameClient.disconnect();
            if (internalRenderer) internalRenderer.destroy();
            document.removeEventListener('pointerlockchange', handlePointerLockChange);
            document.removeEventListener('keydown', handleKeyDown);
        };
    });

    // --- (Effect 3: Periodic Save is correct and unchanged) ---
    $effect(() => {
        const authToken = get(authStore).token;
        if (!authToken) return;
        const intervalId = setInterval(() => savePosition(false), 10000);
        const handleExit = () => savePosition(true);
        window.addEventListener('beforeunload', handleExit);
        return () => {
            clearInterval(intervalId);
            window.removeEventListener('beforeunload', handleExit);
        };
    });

    // --- 2. FIX: ADDED MISSING FUNCTIONS ---

    function updateClock(time: WorldTime) {
        dayCount = `Day ${time.game_day}`;
        timeOfDay = `${time.game_hour.toString().padStart(2, '0')}:${time.game_minute.toString().padStart(2, '0')}`;
    }

    function startCooldown(duration: number) {
        if (cooldownInterval) clearInterval(cooldownInterval);
        cooldownTimer = duration;
        totalCooldown = duration;
        cooldownInterval = setInterval(() => {
            cooldownTimer -= 1;
            if (cooldownTimer <= 0) {
                clearInterval(cooldownInterval!);
                cooldownInterval = null;
                cooldownTimer = 0;
                totalCooldown = 0;
            }
        }, 1000);
    }

    function handleHotbarSelect(slotIndex: number) {
        if (selectedSlot === slotIndex) {
            selectedSlot = null;
            if (renderer) renderer.updateGhostModel(null);
        } else {
            selectedSlot = slotIndex;
            const slot = $inventoryStore.get(slotIndex);
            if (renderer && slot) {
                renderer.updateGhostModel(slot.card_type_id);
            }
        }
    }

    function handlePointerLockChange() {
        isLocked = (document.pointerLockElement === canvasEl);
    }

    function handleKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape') {
            document.exitPointerLock();
            selectedSlot = null; // Also unselect card
            if (renderer) renderer.updateGhostModel(null);
            return;
        }
        const keyNum = parseInt(event.key);
        if (keyNum >= 1 && keyNum <= 7) { // 7-slot hotbar
            const slotIndex = keyNum - 1;
            const item = $inventoryStore.get(slotIndex);
            if (item) {
                handleHotbarSelect(slotIndex);
            }
        }
    }

    async function handleClaimRewards() {
        const authToken = get(authStore).token;
        if (!authToken || isClaiming) return;
        isClaiming = true;
        try {
            const response = await fetch('/api/rewards/claim', {
                method: 'POST',
                headers: { Authorization: `Bearer ${authToken}` },
            });
            if (!response.ok) throw new Error(await response.text());
            const data: { claimed_totals: CurrencyItem[] } = await response.json();

            updateCurrency(data.claimed_totals);
            unclaimedRewards = [];

            const messageParts = data.claimed_totals.map(c => `${c.amount} ${c.currency_type}`);
            toastStore.add(`Claimed: ${messageParts.join(', ')}!`, 'success');
            isClaimModalOpen = false;
        } catch (err: any) {
            toastStore.add(`Failed to claim rewards: ${err.message}`, 'error');
        } finally {
            isClaiming = false;
        }
    }

    // --- `placeBlock` is now used by `handleCanvasClick` ---
    function placeBlock() {
        if (!renderer || !gameClient) return;
        if (selectedSlot === null) {
            toastStore.add("No card selected", 'error');
            return;
        }

        const slot = $inventoryStore.get(selectedSlot);
        if (!slot) {
            toastStore.add("Selected slot is empty", 'error');
            return;
        }

        const placeData = renderer.getPlacementPosition();
        if (!placeData) {
            toastStore.add("No valid placement target", 'error');
            return;
        }

        gameClient.sendPlaceCard(
            slot.card_type_id,
            placeData.logical,
            placeData.offset,
            placeData.rotation,
            slot.slot_index
        );

        selectedSlot = null;
        renderer.updateGhostModel(null);
    }

    // --- These two functions were missing ---
    function handleCanvasClick() {
        if (!isLocked) {
            renderer.lock();
        } else {
            placeBlock();
        }
    }

    function handleCanvasContextMenu(event: MouseEvent) {
        event.preventDefault();
        if (isLocked) {
            selectedSlot = null;
            if (renderer) renderer.updateGhostModel(null);
        }
    }

    async function savePosition(isExit: boolean = false) {
        const authToken = get(authStore).token;
        if (!authToken || !renderer) return;

        const pos = renderer.getPlayerFootPosition();
        if (!pos) return;

        const saveData = { x: pos.x, y: 0, z: pos.z };

        try {
            await fetch('/api/position', {
                method: 'POST',
                headers: {
                    'Authorization': `Bearer ${authToken}`,
                    'Content-Type': 'application/json'
                },
                body: JSON.stringify(saveData),
                keepalive: isExit
            });
            if (!isExit) console.log("Auto-saved position:", saveData);
        } catch (e) {
            if (!isExit) console.warn("Failed to auto-save position", e);
        }
    }
</script>

<main>
    <canvas
            bind:this={canvasEl}
            onclick={handleCanvasClick}
            oncontextmenu={handleCanvasContextMenu}
    ></canvas>

    <div class="ui-panel top-left">
        <button class="panel-button" title="World Time">
            <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"></circle><polyline points="12 6 12 12 16 14"></polyline></svg>
            <div class="text-left">
                <div class="text-sm font-semibold">{timeOfDay}</div>
                <div class="text-xs text-secondary">{dayCount}</div>
            </div>
        </button>
    </div>

    <div class="ui-panel top-right" class:locked={isLocked}>
        <div class="panel-button" title="Player">
            <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"></path><circle cx="12" cy="7" r="4"></circle></svg>
            <span class="text-sm font-semibold">{username}</span>
        </div>
        <button class="icon-button magenta-gradient" onclick={() => isShopOpen = true} aria-label="Open Shop">
            <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 2L3 6v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6l-3-4z"></path><line x1="3" y1="6" x2="21" y2="6"></line><path d="M16 10a4 4 0 0 1-8 0"></path></svg>
        </button>
        <ClaimButton
                count={unclaimedRewards.length}
                onClick={() => isClaimModalOpen = true}
        />
        <button class="icon-button" onclick={() => isSettingsOpen = !isSettingsOpen} aria-label="Open Settings">
            <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"></circle><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"></path></svg>
        </button>
    </div>

    <ReticleRing current={cooldownTimer} max={totalCooldown} />
    {#if connectionStatus !== '✅ Connected'}
        <div class="state-text-overlay">
            <div class="state-container">
                <div class="spinner"></div>
                <div class="state-text">{connectionStatus}</div>
            </div>
        </div>
    {/if}

    <div class="hotbar-wrapper" class:locked={isLocked}>
        <Hotbar
                onSelectSlot={handleHotbarSelect}
                selectedSlot={selectedSlot}
                onOpenInventory={() => isBackpackOpen = true}
        />
    </div>

    {#if isShopOpen}
        <ShopOverlay onClose={() => isShopOpen = false} />
    {/if}
    {#if isClaimModalOpen}
        <ClaimOverlay
                rewards={unclaimedRewards}
                onClose={() => isClaimModalOpen = false}
                onClaim={handleClaimRewards}
                {isClaiming}
                size="small"
        />
    {/if}
    {#if isBackpackOpen}
        <BackpackOverlay onClose={() => isBackpackOpen = false} />
    {/if}
    {#if isSettingsOpen}
        <SettingsMenu onClose={() => isSettingsOpen = false} />
    {/if}
</main>
    <style>
        main {
            position: fixed;
            inset: 0;
            overflow: hidden;
        }
        .ui-panel {
            position: fixed;
            z-index: 30;
            display: flex;
            gap: 12px;
            align-items: center;
            pointer-events: auto;
            background: var(--color-ui-base);
            color: var(--color-ui-text);
            padding: 8px;
            border-radius: var(--border-radius-large);
            border: 1px solid var(--color-ui-border);
            box-shadow: 0 4px 10px rgba(0,0,0,0.2);
        }
        .top-left { top: 20px; left: 20px; }
        .top-right { top: 20px; right: 20px; }
        .bottom-left { bottom: 20px; left: 20px; }
        .top-right.locked {
            pointer-events: none;
            opacity: 0.5;
        }
        .bottom-left.locked {
            background: var(--panel-bg);
            color: var(--color-text-primary);
            border-color: var(--panel-border);
            backdrop-filter: var(--panel-blur);
            -webkit-backdrop-filter: var(--panel-blur);
        }
        .bottom-left.locked .panel-button {
            color: var(--color-text-primary);
        }
        .panel-button {
            display: flex;
            align-items: center;
            gap: 8px;
            padding: 4px 8px;
            color: var(--color-ui-text);
        }
        .panel-button svg {
            stroke: var(--color-ui-text);
        }
        .bottom-left.locked .panel-button svg {
            stroke: var(--color-text-primary);
        }
        .text-left { text-align: left; }
        .text-sm { font-size: 0.875rem; }
        .font-semibold { font-weight: 600; }
        .text-xs { font-size: 0.75rem; }
        .text-secondary { color: #555; }
        .icon-button {
            width: 48px;
            height: 48px;
            border-radius: var(--border-radius-large);
            cursor: pointer;
            display: grid;
            place-items: center;
            transition: all 0.2s ease;
            position: relative;
            background: var(--color-ui-base);
            border: 1px solid var(--color-ui-border);
            box-shadow: 0 2px 5px rgba(0,0,0,0.1);
        }
        .icon-button:hover:not(:disabled) {
            transform: scale(1.05);
            border-color: #333;
        }
        .icon-button svg {
            width: 24px;
            height: 24px;
            color: var(--color-ui-text);
        }
        .magenta-gradient {
            background-image: linear-gradient(to right, var(--color-accent-magenta) 0%, #ad53f9 100%);
            box-shadow: 0 4px 15px rgba(224, 64, 251, 0.3);
            border: none;
        }
        .magenta-gradient:hover:not(:disabled) {
            box-shadow: 0 6px 20px rgba(224, 64, 251, 0.4);
        }
        .magenta-gradient svg {
            color: var(--color-text-primary);
        }
        .hotbar-wrapper {
            position: fixed;
            bottom: 20px;
            left: 50%;
            transform: translateX(-50%);
            z-index: 30;
            pointer-events: auto;
            transition: opacity 0.2s ease;
        }
        .hotbar-wrapper.locked {
            pointer-events: none;
            opacity: 0.7;
        }
        .state-text-overlay {
            position: fixed;
            inset: 0;
            z-index: 50;
            display: grid;
            place-items: center;
            background: rgba(0,0,0,0.5);
            backdrop-filter: blur(4px);
            -webkit-backdrop-filter: blur(4px);
        }
        .state-container {
            display: flex;
            flex-direction: column;
            align-items: center;
            gap: 1em;
            text-shadow: 0 1px 3px rgba(0,0,0,0.5);
            background: var(--color-ui-base);
            color: var(--color-ui-text);
            border-radius: var(--border-radius-large);
            padding: 1.5em 2em;
        }
        .state-text {
            font-size: 1.5rem;
            font-weight: 500;
        }
        .spinner {
            width: 40px;
            height: 40px;
            border: 4px solid var(--color-ui-inset);
            border-top-color: var(--color-accent-jade);
            border-radius: 50%;
            animation: spin 1s linear infinite;
        }
        @keyframes spin {
            to { transform: rotate(360deg); }
        }
    </style>