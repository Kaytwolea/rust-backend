FROM rust:1-slim AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

COPY migrations ./migrations
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/crypto-ngn-backend /usr/local/bin/crypto-ngn-backend
EXPOSE 8080
ENV HOST=0.0.0.0
ENV PORT=8080
CMD ["crypto-ngn-backend"]
