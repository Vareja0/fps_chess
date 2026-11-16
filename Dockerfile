# One image: the Rust server serves the built client (STATIC_DIR) and its
# WebSocket on the same origin, port 3000. Postgres / Redis stay optional
# (DATABASE_URL, REDIS_URL); see docker-compose.yml.

# --- Client: typecheck + Vite build -> /client/dist ---
FROM node:22-bookworm-slim AS client
WORKDIR /client
COPY client/package.json client/package-lock.json ./
RUN npm ci
COPY client/ ./
RUN npm run build

# --- Server: release binary ---
FROM rust:1-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY shared/ shared/
COPY server/ server/
RUN cargo build --release --locked -p server \
    && cp target/release/server /usr/local/bin/server

# --- Runtime ---
FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --no-create-home app
COPY --from=server /usr/local/bin/server /usr/local/bin/server
COPY --from=client /client/dist /app/public
ENV BIND_ADDR=0.0.0.0:3000 \
    STATIC_DIR=/app/public \
    RUST_LOG=info
USER app
EXPOSE 3000
CMD ["server"]
