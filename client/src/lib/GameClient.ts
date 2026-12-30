import type { CurrencyItem } from './CurrencyStore';
import type { InventorySlot, WorldTime } from './types';

export interface LogicalPosition {
    x: number;
    y: number;
    z: number;
}


// Message from server: A block was updated
export interface WorldUpdate {
    type: 'world_update'; // The type field
    logical_pos: LogicalPosition;
    new_element: string;
    offset_x: number;
    offset_y: number;
    offset_z: number;
    rotation_y: number;
}

// Message from server: Your action succeeded
export interface ActionSuccess {
    type: 'action_success'; // The type field
    message: string;
    cooldown_duration: number;
    updated_slot?: InventorySlot;
}

// Message from server: Your action failed
export interface ErrorMessage {
    type: 'error'; // The type field
    message: string;
}

export interface TimeUpdateMessage {
    type: 'time_update';
    game_day: string; // <-- Was 'day'
    game_hour: number; // <-- Was 'hour'
    game_minute: number; // <-- Was 'minute'
}

// This is a "union type" of all possible messages from the server
export type ServerMessage = WorldUpdate | ActionSuccess | ErrorMessage | TimeUpdateMessage;

// Message *to* server: You want to place a card
interface PlaceCardMessage {
    action: 'place_card';
    card_type: string;
    logical_pos: LogicalPosition;
    offset: [number, number, number];
    rotation: number;
    slot_index: number;
}

export class GameClient {
    private socket: WebSocket | null = null;
    private url: string;

    // --- Public Callbacks ---
    // Other parts of our app can "listen" to these
    public onConnect: () => void = () => {};
    public onDisconnect: () => void = () => {};
    public onTileUpdate: (data: WorldUpdate) => void = () => {};
    public onError: (error: string) => void = () => {};
    public onGameError: (message: string) => void = () => {};
    public onActionSuccess: (data: ActionSuccess) => void = () => {};
    public onTimeUpdate: (data: WorldTime) => void = () => {};

    constructor(url: string) {
        this.url = url;
    }

    public connect(token: string) {
        if (!token) {
            console.error('No auth token found. Cannot connect.');
            this.onError('Not authenticated.');
            return;
        }

        const connectUrl = `${this.url}?token=${token}`;
        console.log(`Attempting to connect to ${this.url}`);
        this.socket = new WebSocket(connectUrl);

        this.socket.onopen = () => {
            console.log('WebSocket Connected!');
            this.onConnect();
        };

        this.socket.onclose = () => {
            console.log('WebSocket Disconnected.');
            this.onDisconnect();
            this.socket = null;
        };

        this.socket.onerror = (event) => {
            console.error('WebSocket Error:', event);
            this.onError('WebSocket error');
        };

        this.socket.onmessage = (event) => {
            this.handleMessage(event.data);
        };
    }

    public disconnect() {
        if (this.socket) {
            this.socket.close();
        }
    }

    private handleMessage(data: string) {
        try {
            // Parse the new server message wrapper
            const message: ServerMessage = JSON.parse(data);
            console.log("RAW SERVER MESSAGE:", data);

            switch (message.type) {
                case 'world_update':
                    // Pass the data to the tile update callback
                    this.onTileUpdate(message);
                    break;
                case 'action_success':
                    this.onActionSuccess(message);
                    break;
                case 'error':
                    // Pass the error message to the *new* game error callback
                    console.warn(`Received game error: ${message.message}`);
                    this.onGameError(message.message);
                    break;
                case 'time_update':
                    this.onTimeUpdate({
                        game_day: message.game_day, // <-- Use correct field
                        game_hour: message.game_hour, // <-- Use correct field
                        game_minute: message.game_minute, // <-- Use correct field
                    });
                    break;
                default:
                    console.warn('Received unknown message type:', message);
            }
        } catch (e) {
            console.warn('Received non-JSON message:', data);
        }
    }

    public sendPlaceCard(
        cardType: string,
        pos: LogicalPosition,
        offset: [number, number, number],
        rotation: number,
        slot_index: number
    ) {
        if (!this.socket || this.socket.readyState !== WebSocket.OPEN) {
            console.error('Socket is not open. Cannot send message.');
            return;
        }

        const message: PlaceCardMessage = {
            action: 'place_card',
            card_type: cardType,
            logical_pos: pos,
            offset: offset,
            rotation: rotation,
            slot_index: slot_index,
        };

        const jsonString = JSON.stringify(message);
        this.socket.send(jsonString);
    }
}