# Build multi-stage de l'API Factory (image Linux, déployable partout).
FROM rust:1.100-slim-bookworm AS builder
WORKDIR /app

# Dépendances de build pour sqlx (OpenSSL alternatif : on utilise rustls côté client,
# mais sqlx postgres a besoin de libssl-dev pour certaines features)
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations
COPY config ./config

RUN cargo build --release -p api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/api /usr/local/bin/factory-api
COPY config /config
COPY migrations /migrations

ENV FACTORY_ENV=production
EXPOSE 8080
CMD ["factory-api"]
