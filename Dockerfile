# syntax=docker/dockerfile:1

# --- 1. Függőségek cache-elése cargo-chef-fel (ADR-0009) ---
# Alpine: a célplatform musl, így a bináris teljesen statikus.
FROM rust:1-alpine AS chef
RUN apk add --no-cache musl-dev
RUN cargo install cargo-chef --locked
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# --- 2. Build ---
FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY . .
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked --bin studyroom

# --- 3. Futtatás: distroless, nem root ---
# A sablonok (Askama) és a migrációk (sqlx::migrate!) a binárisba fordulnak,
# így futásidőben csak a statikus fájlok kellenek. A static image-ben nincs
# glibc és OpenSSL, amelyek sérülékenységei a Trivy-kaput rendre megfognák.
FROM gcr.io/distroless/static-debian12:nonroot
WORKDIR /app
COPY --from=builder /app/target/release/studyroom /app/studyroom
COPY --from=builder /app/static /app/static
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=10s --timeout=5s --start-period=10s --retries=3 \
  CMD ["/app/studyroom", "healthcheck"]
ENTRYPOINT ["/app/studyroom"]
