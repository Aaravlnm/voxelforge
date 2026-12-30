FROM rust:1-slim AS builder
WORKDIR /usr/src
RUN USER=root cargo new --bin user-service
WORKDIR /usr/src/user-service

COPY ../../services/Cargo.toml ./Cargo.toml
COPY ../../services/user-service/Cargo.toml ./Cargo.toml
RUN cargo build --release

COPY ../../services/user-service/src ./src
COPY ../../services/proto ./proto
RUN cargo build --release

FROM debian:12-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/src/user-service/target/release/user-service /usr/local/bin/user-service
CMD ["user-service"]
