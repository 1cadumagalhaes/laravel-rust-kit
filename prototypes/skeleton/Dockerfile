# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Stage 1 — frontend: compile the Vite/Tailwind/Inertia assets (public/build)
# ---------------------------------------------------------------------------
FROM node:24-slim AS frontend

WORKDIR /app

# `.npmrc` (ignore-scripts=true, audit=true) is copied so `npm ci` honours it.
COPY package.json package-lock.json .npmrc tsconfig.json vite.config.ts ./
COPY resources ./resources
COPY public ./public

RUN npm ci
RUN npm run build

# ---------------------------------------------------------------------------
# Stage 2 — chef: Rust toolchain + cargo-chef (rustc 1.100.1 on Debian trixie)
# ---------------------------------------------------------------------------
FROM lukemathwalker/cargo-chef:latest-rust-1-slim-trixie AS chef

WORKDIR /app

# ---------------------------------------------------------------------------
# Stage 3 — planner: dependency recipe (independent of source content)
# ---------------------------------------------------------------------------
FROM chef AS planner

COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database

RUN cargo chef prepare --recipe-path recipe.json

# ---------------------------------------------------------------------------
# Stage 4 — builder: cached dependency layer, then the real release build
# ---------------------------------------------------------------------------
FROM chef AS builder

COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json

COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database
COPY resources ./resources
COPY public ./public

RUN cargo build --release --locked

# Record dynamic linkage and pre/post-strip binary sizes for the build log.
RUN set -x \
    && ldd /app/target/release/laravel-rust-skeleton \
    && stat -c '%s %n' /app/target/release/laravel-rust-skeleton \
    && cp /app/target/release/laravel-rust-skeleton /app/laravel-rust-skeleton \
    && strip /app/laravel-rust-skeleton \
    && stat -c '%s %n' /app/laravel-rust-skeleton \
    && ldd /app/laravel-rust-skeleton

# ---------------------------------------------------------------------------
# Stage 5 — runtime: same Debian codename (trixie) so glibc matches exactly
# ---------------------------------------------------------------------------
FROM debian:trixie-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

# Non-root runtime user (fixed uid/gid for predictable volume ownership).
RUN groupadd --gid 10001 app \
    && useradd --uid 10001 --gid 10001 --create-home --shell /usr/sbin/nologin app

WORKDIR /app

RUN mkdir -p /app/storage/app /app/storage/logs \
    && chown -R app:app /app/storage

COPY --from=builder /app/laravel-rust-skeleton /usr/local/bin/laravel-rust-skeleton
COPY --from=builder /app/resources/views /app/resources/views
COPY --from=builder /app/public /app/public
COPY --from=frontend /app/public/build /app/public/build

USER app

EXPOSE 8000

HEALTHCHECK --interval=10s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8000/up >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/laravel-rust-skeleton"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8000"]
