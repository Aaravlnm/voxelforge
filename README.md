# VoxelForge

A real-time multiplayer 3D world-building engine with an asynchronous Rust backend. Players explore a shared world, earn and spend in-game currency, manage card inventories, and place environmental objects that synchronize across connected clients.

## Features

- Account registration and login using JWTs and Argon2 password hashing.
- Interactive 3D world, camera controls, shop, hotbar and backpack.
- Persistent world tiles, spawn coordinates, inventory and currency balances in PostgreSQL.
- Bidirectional WebSockets for placement requests and live world updates.
- Redis Pub/Sub for world and clock events, plus TTL-based placement cooldowns.
- gRPC server streaming for the initial world snapshot.
- Asynchronous reward and game-clock tasks using Tokio.

## Architecture

```mermaid
flowchart TD
    B["Browser: SvelteKit / Three.js"] <-->|HTTP and WebSocket| G["API Gateway: Axum"]
    G <-->|gRPC| U["User Service: Tonic"]
    G <-->|gRPC| W["Grid Service: Tonic"]
    U <-->|gRPC| W
    U --> P[("PostgreSQL")]
    W --> P
    W --> R[("Redis")]
    R -->|Pub/Sub| G
```

| Component | Responsibility | Local port |
| --- | --- | --- |
| Client | 3D rendering and player interface | 5173 |
| API Gateway | HTTP endpoints, JWT validation, WebSocket message routing | 8080 |
| User Service | Accounts, inventory, purchases and rewards | 50051 |
| Grid Service | Placement, world state and game clock | 50052 |
| PostgreSQL 16 | Persistent application data | 5432 |
| Redis 7 | Pub/Sub and cooldowns | 6379 |

The `proto` crate defines shared Protocol Buffer contracts and generates Rust gRPC client/server types at build time. Both backend services currently use the same PostgreSQL database.

## Repository layout

```text
client/                 SvelteKit, TypeScript and Three.js
services/
  api-gateway/          Axum HTTP and WebSocket server
  user-service/         User and economy gRPC service
  grid-service/         World management gRPC service
  proto/                Shared Protocol Buffer definitions
migrations/             SQLx schema and seed migrations
seeds/                  Card catalog CSV
infra/                  Infrastructure files
docker-compose.yml      Local PostgreSQL and Redis
.env.example            Local configuration template
```

## Local development

### Prerequisites

- Rust stable and Cargo, with `rustfmt` and `clippy`.
- Docker with Docker Compose.
- Node.js 22.12+ (22.x) or 24.x and npm.
- Protocol Buffers compiler (`protoc`).
- OpenSSL for generating a development JWT secret.
- SQLx CLI 0.8.6 with PostgreSQL support.

```sh
rustup component add rustfmt clippy
cargo install sqlx-cli --version 0.8.6 --locked --no-default-features --features rustls,postgres
```

On macOS, `protoc` can be installed with `brew install protobuf`.

### 1. Configure a fresh checkout

```sh
git clone https://github.com/Aaravlnm/voxelforge.git
cd voxelforge
cp .env.example .env
openssl rand -hex 32
```

Replace the placeholder `JWT_SECRET` in your local `.env` with the generated value. Use the same secret for the User Service and API Gateway. Do not commit `.env` or reuse development credentials in production. Existing developers should keep their current local `.env` instead of overwriting it.

### 2. Start infrastructure and run migrations

For a new local database, from the repository root:

```sh
docker compose up -d
docker compose exec postgres pg_isready -U dev -d terraformer
docker compose exec redis redis-cli ping
```

Once PostgreSQL and Redis are ready:

```sh
sqlx migrate run
sqlx migrate info
```

The migrations create the schema and import the card catalog from `/seeds/card_definitions.csv` inside the PostgreSQL container. Keep the seed volume mounted during migrations.

**Existing development databases:** The Compose project name (`terraformer-main`) and database name (`terraformer`) are retained for backward compatibility. Back up existing data before recreating containers or changing volumes. The legacy inventory replacement migration drops the previous inventory table; do not apply it to an existing unmigrated database containing data you need to retain without a migration plan.

Docker Compose currently starts only PostgreSQL and Redis; the Rust services and frontend run separately.

### 3. Build the Rust workspace

SQLx query macros validate SQL against the migrated development database at compile time. From the repository root:

```sh
cd services
set -a
. ../.env
set +a
cargo check --workspace --locked
cargo build --workspace --locked
```

### 4. Start the backend

Open three terminals. In each, navigate to the repository's `services/` directory and load the configuration:

```sh
set -a
. ../.env
set +a
```

Run one service per terminal, keeping all three running. Start the gateway after both gRPC services have started.

| Terminal | Command |
| --- | --- |
| User Service | `cargo run --locked -p user-service` |
| Grid Service | `cargo run --locked -p grid-service` |
| API Gateway | `cargo run --locked -p api-gateway` |

Check gateway connectivity:

```sh
curl http://localhost:8080/
```

Expected response: `API Gateway is running`. This is a basic liveness check, not a comprehensive readiness check.

### 5. Start the frontend

In a separate terminal, from the repository root:

```sh
cd client
npm ci
npm run dev
```

Open [http://localhost:5173](http://localhost:5173). Vite proxies API requests to the gateway, and the current game client connects directly to its local WebSocket endpoint.

## Verification

Before merging changes, run the backend checks from `services/` with the database running and the environment loaded:

```sh
cargo check --workspace --locked
cargo test --workspace --locked
```

From `client/`:

```sh
npm ci
npm run check
npm run build
```

These are verification commands, not claims that automated coverage or a warning-free build already exists.

Manual smoke tests:

1. Register a test user and log in.
2. Load the 3D world, move the camera, and inspect inventory and currency.
3. Place an available card and confirm its quantity decreases.
4. Refresh and confirm that the placed object persists.
5. Open a separate browser session with a different account and confirm shared world updates without refreshing.

## Continuous integration

GitHub Actions runs on pull requests to `main`, pushes to `main`, and manual dispatches. The [CI workflow](.github/workflows/ci.yml) builds and tests the Rust workspace against fresh PostgreSQL and Redis containers, applies the SQLx migrations, starts all three services, and runs a live API/WebSocket smoke suite. A separate job checks the Svelte/TypeScript frontend and builds it for production.

The smoke suite creates disposable users, purchases a card, places a world tile, checks inventory and currency persistence, verifies a second client receives the event, and checks world snapshot replay after reconnect. It uses Node.js 24's built-in test runner and WebSocket client; no test-only npm libraries are required. WebSocket tests also require a clean close handshake. CI bounds the entire smoke-test process to 150 seconds, so a leaked connection fails promptly rather than exhausting the job timeout.

With the local services already running **against a disposable database only**, run from the repository root:

```sh
node --test scripts/smoke-test.mjs
```

The suite writes test accounts and world tiles, so don't run it against production or a personal world you wish to preserve. CI tears down its isolated database and Redis containers after each backend job. Formatting and warning-free Clippy gates will be introduced when existing formatting and warning debt has been cleaned up.

## Development priorities

The current baseline is intended for local development. It is not yet a production-hardened or benchmarked deployment.

- Establish repeatable automated builds and integration tests.
- Improve configuration validation and service health checks.
- Make inventory deduction and world placement reliable under concurrent requests and partial failures.
- Improve WebSocket lifecycle management, reconnection, and world synchronization.
- Measure performance and add observability before making scalability claims.
- Complete containerization and deployment documentation.
