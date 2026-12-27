# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Stage 1 — frontend: compile the Vite/Tailwind/Inertia assets (public/build)
#
# `npm ci` runs before `resources`/`public` are copied, so a UI edit never
# invalidates the dependency layer.
# ---------------------------------------------------------------------------
FROM node:24-slim@sha256:57701ab7c5e907b8a28c043c4ae5dad66156fc2016bc05602f07d688cf2c0202 AS frontend

WORKDIR /app

# `.npmrc` (ignore-scripts=true, audit=true) is copied so `npm ci` honours it.
COPY package.json package-lock.json .npmrc ./
RUN npm ci

COPY tsconfig.json vite.config.ts components.json ./
COPY resources ./resources
COPY public ./public

RUN npm run build

# ---------------------------------------------------------------------------
# Stage 2 — chef: Rust toolchain + cargo-chef (rustc 1.100 on Debian trixie)
# ---------------------------------------------------------------------------
FROM lukemathwalker/cargo-chef:latest-rust-1-slim-trixie@sha256:180306e1fe8da9ccc36de463beaf969e4f6d7bd84602fe6741b8f3bfc21c0fa6 AS chef

WORKDIR /app

# ---------------------------------------------------------------------------
# Stage 3 — planner: dependency recipe (independent of source content)
# ---------------------------------------------------------------------------
FROM chef AS planner

COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database
COPY vendor ./vendor

RUN cargo chef prepare --recipe-path recipe.json

# ---------------------------------------------------------------------------
# Stage 4 — builder: cached dependency layer, then the real release build
#
# `resources` and `public` are deliberately absent: views, assets and frontend
# sources reach the runtime image from the build context, so editing them never
# invalidates `cargo chef cook` or `cargo build --release --locked`.
# ---------------------------------------------------------------------------
FROM chef AS builder

COPY --from=planner /app/recipe.json recipe.json
COPY vendor ./vendor
RUN cargo chef cook --release --locked --recipe-path recipe.json

COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database

RUN cargo build --release --locked --bin kit-app

# Record dynamic linkage and pre/post-strip binary sizes for the build log.
# `kit-app` is the placeholder binary name; `kit-cli new` replaces it with the
# generated application's slug.
RUN set -x \
    && ldd /app/target/release/kit-app \
    && stat -c '%s %n' /app/target/release/kit-app \
    && cp /app/target/release/kit-app /app/kit-app \
    && strip /app/kit-app \
    && stat -c '%s %n' /app/kit-app \
    && ldd /app/kit-app

# ---------------------------------------------------------------------------
# Stage 5 — runtime: same Debian codename (trixie) so glibc matches exactly
# ---------------------------------------------------------------------------
FROM debian:trixie-slim@sha256:353279db7fe205451ab3aaf24621c31ce51c344b72fc8a1e9e8003dc03833747 AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

# Non-root runtime user (fixed uid/gid for predictable volume ownership).
RUN groupadd --gid 10001 app \
    && useradd --uid 10001 --gid 10001 --create-home --shell /usr/sbin/nologin app

WORKDIR /app

RUN mkdir -p /app/storage/app /app/storage/logs \
    && chown -R app:app /app/storage

COPY --from=builder /app/kit-app /usr/local/bin/kit-app
# Views come from the build context, never from `builder`.
COPY resources/views /app/resources/views
# Translations: `APP_LOCALE` picks one of these files at boot.
COPY lang ./lang
COPY public /app/public
COPY --from=frontend /app/public/build /app/public/build

USER app

EXPOSE 8000

HEALTHCHECK --interval=10s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8000/up >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/kit-app"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8000"]
