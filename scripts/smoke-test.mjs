import assert from 'node:assert/strict';
import { randomInt, randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';

// Only run against a disposable development/CI database. This suite creates
// test accounts, spends their starter currency and places an object in the world.
const base = new URL(process.env.SMOKE_BASE_URL ?? 'http://127.0.0.1:8080');
const password = 'Local-smoke-' + randomUUID();

async function request(path, { method = 'GET', token, body } = {}) {
    const headers = {};
    if (token) headers.Authorization = 'Bearer ' + token;
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    const response = await fetch(new URL(path, base), {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: AbortSignal.timeout(10000),
    });
    const text = await response.text();
    let data;
    try { data = JSON.parse(text); } catch { data = text; }
    return { status: response.status, data };
}

async function register() {
    const username = 'smoke_' + randomUUID().replaceAll('-', '');
    const result = await request('/api/register', { method: 'POST', body: { username, password } });
    assert.equal(result.status, 201, 'registration should succeed');
    assert.equal(result.data.user.username, username);
    assert.ok(result.data.user.user_id, 'registered account should have an ID');
    assert.ok(result.data.token, 'registered account should receive a token');
    return { username, ...result.data };
}

async function gameState(token) {
    const result = await request('/api/game-state', { token });
    assert.equal(result.status, 200, 'authenticated game state should load');
    return result.data;
}

function currency(state, currencyType) {
    return state.currency_inventory.find(item => item.currency_type === currencyType)?.amount ?? 0;
}

function inventory(state, cardType) {
    return state.inventory_slots.filter(item => item.card_type_id === cardType)
        .reduce((total, item) => total + item.quantity, 0);
}

// Queue messages from the moment the socket is created so initial snapshots
// and fast Pub/Sub messages cannot be missed between assertions.
function connect(token) {
    const url = new URL('/ws', base);
    url.protocol = base.protocol === 'https:' ? 'wss:' : 'ws:';
    url.searchParams.set('token', token);
    const socket = new WebSocket(url);
    const messages = [];
    let failure;
    socket.addEventListener('message', event => {
        try {
            messages.push(JSON.parse(event.data));
        } catch {
            failure = new Error('Invalid JSON received over WebSocket');
        }
    });
    socket.addEventListener('error', () => { failure = new Error('WebSocket connection failed'); });
    const closed = new Promise(resolve => {
        socket.addEventListener('close', event => {
            failure ??= new Error('WebSocket closed before test completed');
            resolve(event);
        }, { once: true });
    });
    async function until(predicate, label, timeoutMs = 20000) {
        const deadline = Date.now() + timeoutMs;
        while (Date.now() < deadline) {
            if (failure) throw failure;
            const value = predicate();
            if (value) return value;
            await delay(50);
        }
        throw new Error('Timed out waiting for ' + label);
    }
    return {
        opened: () => until(() => socket.readyState === WebSocket.OPEN, 'socket open', 10000),
        waitFor: (predicate, label) => until(() => messages.find(predicate), label),
        send: payload => socket.send(JSON.stringify(payload)),
        async close() {
            // Verify the server actually finishes the close handshake, not
            // just that the client requested it.
            if (socket.readyState !== WebSocket.CLOSED && socket.readyState !== WebSocket.CLOSING) {
                socket.close(1000);
            }
            const timer = new AbortController();
            try {
                const event = await Promise.race([
                    closed,
                    delay(5000, undefined, { signal: timer.signal }).then(() => {
                        throw new Error('Timed out waiting for WebSocket close handshake');
                    }),
                ]);
                assert.equal(event.code, 1000, 'WebSocket should close normally');
                assert.equal(event.wasClean, true, 'WebSocket should complete its close handshake');
            } finally {
                timer.abort();
            }
        },
    };
}

test('VoxelForge live-service smoke suite', { timeout: 100000 }, async t => {
    let player;
    let observer;
    let catalog;
    let slot;
    const card = 'Sand';
    const quantity = 2;
    const position = { x: randomInt(100, 10000), y: 0, z: randomInt(100, 10000) };
    const matchesTile = message => message.type === 'world_update'
        && message.new_element === card
        && ['x', 'y', 'z'].every(axis => message.logical_pos?.[axis] === position[axis]);

    await t.test('gateway health and seeded card catalog', async () => {
        const health = await request('/');
        assert.equal(health.status, 200);
        assert.equal(health.data, 'API Gateway is running');
        const cards = await request('/api/cards');
        assert.equal(cards.status, 200);
        assert.ok(Array.isArray(cards.data.definitions));
        catalog = cards.data.definitions.find(item => item.card_type_id === card);
        assert.ok(catalog, 'seeded Sand card must exist');
        assert.equal(catalog.cost_currency_type, 'common');
        assert.ok(catalog.cost_amount > 0);
    });

    await t.test('registration, duplicate account rejection and valid login', async () => {
        player = await register();
        observer = await register();
        const duplicate = await request('/api/register', {
            method: 'POST', body: { username: player.username, password },
        });
        assert.equal(duplicate.status, 409);
        const wrong = await request('/api/login', {
            method: 'POST', body: { username: player.username, password: 'not-the-password' },
        });
        assert.equal(wrong.status, 401);
        const valid = await request('/api/login', {
            method: 'POST', body: { username: player.username, password },
        });
        assert.equal(valid.status, 200);
        assert.equal(valid.data.user.user_id, player.user.user_id);
        assert.ok(valid.data.token);
        player.token = valid.data.token;
    });

    await t.test('authenticated game state and invalid-token rejection', async () => {
        assert.ok(player, 'registration must succeed first');
        const denied = await request('/api/game-state', { token: 'invalid-token' });
        assert.equal(denied.status, 401);
        const state = await gameState(player.token);
        assert.equal(state.user.user_id, player.user.user_id);
        assert.ok(state.spawn_position);
        assert.ok(state.world_time);
        assert.equal(currency(state, 'common'), 100);
        assert.equal(inventory(state, card), 0);
        const spawn = await request('/api/spawn', { token: player.token });
        assert.equal(spawn.status, 200);
        assert.ok(Number.isInteger(spawn.data.y));
    });

    await t.test('purchase deducts currency and persists inventory', async () => {
        assert.ok(player && catalog, 'registration and catalog must succeed first');
        const before = await gameState(player.token);
        const bought = await request('/api/shop/buy', {
            method: 'POST', token: player.token,
            body: { card_type_id: card, quantity },
        });
        assert.equal(bought.status, 200);
        assert.equal(bought.data.success, true);
        slot = bought.data.updated_slot;
        assert.ok(slot);
        assert.ok(Number.isInteger(slot.slot_index));
        assert.equal(slot.card_type_id, card);
        assert.equal(slot.quantity, quantity);
        const after = await gameState(player.token);
        assert.equal(inventory(after, card), inventory(before, card) + quantity);
        assert.equal(currency(after, 'common'), currency(before, 'common') - catalog.cost_amount * quantity);
    });

    await t.test('placement broadcasts to another player and consumes one card', async () => {
        assert.ok(player && observer && slot, 'successful purchase must precede placement');
        const sender = connect(player.token);
        const receiver = connect(observer.token);
        try {
            await Promise.all([sender.opened(), receiver.opened()]);
            // Clock events arrive after the server has started its Pub/Sub
            // tasks. Wait for both connections rather than using a fixed sleep.
            await Promise.all([
                sender.waitFor(msg => msg.type === 'time_update', 'sender clock update'),
                receiver.waitFor(msg => msg.type === 'time_update', 'observer clock update'),
            ]);
            sender.send({
                action: 'place_card',
                card_type: card,
                logical_pos: position,
                offset: [0, 0, 0],
                rotation: 0,
                slot_index: slot.slot_index,
            });
            const [ack, update] = await Promise.all([
                sender.waitFor(msg => msg.type === 'action_success' || msg.type === 'error', 'placement response'),
                receiver.waitFor(matchesTile, 'observer world update'),
            ]);
            assert.equal(ack.type, 'action_success');
            assert.equal(ack.updated_slot.quantity, quantity - 1);
            assert.deepEqual(update.logical_pos, position);
            const after = await gameState(player.token);
            assert.equal(inventory(after, card), quantity - 1);
        } finally {
            await Promise.all([sender.close(), receiver.close()]);
        }
    });

    await t.test('new WebSocket connection receives the placed tile from persistence', async () => {
        assert.ok(observer, 'observer account must exist');
        // The original clients are closed. No additional placement is sent.
        const reconnected = connect(observer.token);
        try {
            await reconnected.opened();
            const snapshot = await reconnected.waitFor(matchesTile, 'persisted world tile');
            assert.deepEqual(snapshot.logical_pos, position);
        } finally {
            await reconnected.close();
        }
    });
});
