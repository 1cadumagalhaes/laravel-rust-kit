# `kit-cli`

Atomic scaffolding, additive module installation, status, upgrade, diagnostics, and TypeScript DTO export for `laravel-rust-kit`.

## Opt-in static landing page (`--landing`)

Pass `--landing` to `kit-cli new` to embed the standalone `templates/landing/` compiler directly into the generated application (`vue`, `react`, or `svelte`):

```bash
cargo run -p kit-cli -- new my-app \
  --frontend vue \
  --account-mode both \
  --modules auth,tenancy \
  --landing \
  --kit-path "$PWD"
```

### What `--landing` generates

- **Standalone sources under `landing/`**: only the standalone LP compiler and assets from `templates/landing/` (excluding the `originals/` design gallery and `*.test.mjs` tests) are embedded into `kit-cli` at compile time and copied into `landing/` without running Node during `kit new`.
- **npm build scripts (`package.json`)**:
  - `build:landing`: `node landing/build.mjs public/landing --asset-base /landing/`
  - `build:landing:showcase`: `node landing/build.mjs public/landing --asset-base /landing/ --showcase` (opt-in `noindex, nofollow` 3×3 preview; never run by default)
  - `build`: `npm run build:landing && vite build`
- **Public root & Inertia preservation**:
  - Standard `GET /` requests serve the compiled SEO HTML from `public/landing/index.html` with strict CSP headers preserved by `security_headers` (returning `503` if not built yet).
  - Inertia SPA visits to `/` (`X-Inertia: true`) receive `409 Conflict` with `X-Inertia-Location: /` for a clean full-document navigation.
  - `/login`, `/register`, `/dashboard`, and all other app routes retain normal Inertia navigation.
- **Single-source theme propagation**:
  - Edit `landing/content.default.mjs` (or pass `--config` to `build:landing`) to choose `theme` (`precision`, `editorial`, `playful`), `mode` (`waitlist`, `lead`, `sale`), and `defaultScheme` (`system`, `light`, `dark`). No duplicate theme setting is written into `src/config/kit.rs` or `resources/views/app.html`.
  - `resources/views/app.html` loads the generated `/landing/assets/theme.css` before Vite's CSS bundle.
  - `src/config/landing.rs` parses allowlisted `data-lp-theme` and `data-default-scheme` directly from `public/landing/index.html` (cached outside `APP_DEBUG=true`), and `HandleInertiaRequests::root_view` stamps them onto `<html>` (including `class="dark"` or `class="light"` when explicit).
  - The Vue/React/Svelte theme helpers fall back to `data-default-scheme` when `localStorage` is empty, while keeping user presets (`data-theme`) in a separate attribute namespace.
- **Docker & ignore files**:
  - `Dockerfile` copies `landing/` into the `frontend` stage before `npm run build` and copies `/app/public/landing` into the `runtime` stage alongside `/app/public/build`.
  - `.gitignore` and `.dockerignore` ignore `public/landing/`.
- **In-app documentation**: generated `--landing` apps include `docs/landing.md`.
- **Manifest**: `.kit/manifest.json` records `"landing": true` when enabled (omitted when `false` for byte-identical compatibility with existing v1 manifests).

When `--landing` is omitted, generation output is unchanged.
