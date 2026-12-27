# Reusable Landing Page Module (`templates/landing`)

Dependency-free, self-contained compiler that produces a semantic, accessible, strict-CSP static landing page plus a reusable `theme.css` token layer compatible with all three `laravel-rust-kit` Inertia shells (`vue-shell`, `react-shell`, and `svelte-shell`).

Zero external runtime dependencies, zero CDN requests, zero SPA runtime, and zero reliance on sibling directories outside `templates/landing/`.

## Quickstart

```bash
# Default production build (no showcase emitted)
node templates/landing/build.mjs dist/landing

# Deployed with index.html served at "/" and assets served under "/landing/"
node templates/landing/build.mjs public/landing --asset-base /landing/

# Pick theme and conversion mode independently (3 × 4 matrix)
node templates/landing/build.mjs dist/landing --theme editorial --mode lead --scheme dark

# Custom config override (.json or .mjs)
node templates/landing/build.mjs dist/landing --config my-landing.json

# Include the noindex 3×4 preview showcase (never enable by default in production)
node templates/landing/build.mjs dist/preview --showcase

# Optional: add the 10 standalone pt-BR original designs into the compiled showcase
# and inject compact 13-design gallery navigation into dist/preview/showcase/index.html
node templates/landing/originals/build.mjs dist/preview
```

### CLI flags

| Flag | Values / Default | Purpose |
|---|---|---|
| `<outdir>` | required positional | Output directory receiving `index.html` and `assets/` |
| `--theme` | `precision` (default), `editorial`, `playful` | Independent visual direction |
| `--mode` | `waitlist` (default), `lead`, `sale`, `pwyw` | Independent conversion module |
| `--scheme` | `system` (default), `light`, `dark` | Initial color scheme |
| `--asset-base` | `./` (default), e.g. `/landing/` | URL prefix for `assets/*` references in emitted HTML |
| `--config` | path to `.json` or `.mjs` | Deep-merged override over `content.default.mjs` |
| `--showcase` | boolean flag (off by default) | Emits `showcase/index.html` (`noindex, nofollow`) and all 12 variant pages (3 themes × 4 modes) |

## Visual directions (`--theme`) & conversion modes (`--mode`)

Themes and modes are completely independent (3 × 4 = 12 valid combinations):

- **Precision** (Pulse / Gobbi / Linear obsidian studio register): cinematic dark luminous stage with an original exploded isometric glass hardware-like stack (`assets/precision-stack.webp`) and interactive layer explorer, flowing continuously into a full real app UI zoom (`app-dashboard-dark.webp` / `app-analytics-dark.webp`) with floating magnified detail callouts, plus the interactive tabbed console and live module builder lower on the page.
- **Editorial** (Arki warm-paper ink & monograph register): rag-paper drafting grid, expressive serif display, bespoke etched cutaway illustration of a SaaS assembly foundry (`assets/editorial-factory.webp` and dark plate `assets/editorial-factory-dark.webp`), asymmetric illustrated plates (`app-dashboard-editorial-light.webp` / `app-auth-light.webp`), drop-cap narrative story, interactive Before / After comparison ledger, and an annotated SVG boundary diagram.
- **Playful** (FitFolio crisp paper & scrapbook register): centered punchy display type with inline custom SVG doodles, overlapping 3-screen product fan (`app-mobile-auth-light.webp`, `app-mobile-dashboard-light.webp`, `app-mobile-analytics-light.webp`), taped Polaroid workspace board (`app-dashboard-playful-light.webp`), and an interactive 4-step scrapbook journey connected by curved hand-drawn arrows synced to the architecture diagram.

All product UI screenshots are real app captures with fixture data (`Northwind Labs` / `Maya Chen`), zero test identities, zero validation errors, and optimized local WebP assets stored in `src/assets/` (copied into `assets/` on build and embedded as raw bytes by `kit-cli`).

Conversion modes:

- **Waitlist (`waitlist`)**: single required email field, native HTTP `POST` to `conversion.waitlist.action`.
- **Lead (`lead`)**: minimal configurable fields (`text`, `email`, `url`, `textarea`, `select`), native HTTP `POST` to `conversion.lead.action`. Defaults to 3 fields with no phone number.
- **Sale (`sale`)**: transparent upfront offer adaptable to templates, skill packs, or info-products (`offerKindLabel`, `deliverables`, `audienceItems`, `formatSpecs`, `sampleLabel`/`sampleHref`), fixed explicit prices on `plans[]` (no fake urgency, no countdowns), an optional billing interval toggle (`pricingIntervals` + `defaultInterval` with per-interval `pricesByInterval`), and hosted `https://` checkout links (`conversion.sale.plans[].checkoutUrl`).
- **Pay what you want (`pwyw`)**: suggested one-click amounts (`presets`, optional `presetsByInterval`), a custom `amount` input with `minAmount`/`allowZero` rules, delivery email and optional marketing consent, a dynamic CTA label (`ctaLabel` / `freeCtaLabel`), and an optional billing interval toggle. Native HTTP `POST` to `conversion.pwyw.action`.

### Safe demo defaults (never fake success)

By default, `demo: true` is set on every conversion mode in `content.default.mjs`:

- Forms display an explicit **Demo mode** banner and validate locally without sending or persisting data.
- Sale checkout links point to an in-page disclosure (`#demo-checkout-status`) instead of simulating payment or linking externally. Demo builds never serialize a live checkout URL into any attribute, including the interval price map.
- The PWYW form is labeled **Demo PWYW**, omits `action`/`method`/hidden fields entirely, keeps submit disabled without JavaScript, and never charges anything.
- Setting `demo: false` activates strict validation in `build.mjs`:
  - `waitlist`, `lead`, and `pwyw` require a relative path (`/...`) or `https://` URL in `action`, and only HTTP `POST` is accepted.
  - `sale` requires a valid `https://` `checkoutUrl` on every plan and on every configured `pricesByInterval` entry that has no plan-level fallback (rejects `http://`, `javascript:`, `data:`, and `//`).

## Reusing `theme.css` in app shells

`src/theme.css` contains only CSS custom properties (`:root`, `.dark`, `@media (prefers-color-scheme: dark)` on `:root:not(.light)`, and `[data-lp-theme="precision|editorial|playful"]`) — no resets or layout selectors. It maps every core variable used by `templates/{vue,react,svelte}-shell/resources/css/app.css`:

- `--background`, `--foreground`, `--card`, `--card-foreground`, `--popover`, `--popover-foreground`
- `--primary`, `--primary-foreground`, `--secondary`, `--secondary-foreground`
- `--muted`, `--muted-foreground`, `--accent`, `--accent-foreground`
- `--destructive`, `--success`, `--warning`, `--info` (plus `*-foreground`)
- `--sidebar`, `--sidebar-foreground`, `--sidebar-border`, `--sidebar-accent`, `--sidebar-accent-foreground`
- `--surface-subtle`, `--border`, `--input`, `--ring`, `--overlay`, `--radius`, `--font-sans`, `--font-serif`

App shell user presets (`[data-theme="default|zinc|emerald|amber|rose"]`) and landing brand themes (`[data-lp-theme="precision|editorial|playful"]`) use separate attribute namespaces so they coexist cleanly:

```css
/* Inside templates/{vue,react,svelte}-shell/resources/css/app.css */
@import '../../landing/src/theme.css';
```

## Integration with Laravel Rust (strict CSP + `/` root serving)

1. Build during `npm run build`:
   ```bash
   node landing/build.mjs public/landing --asset-base /landing/
   ```
2. Serve `public/landing/index.html` from your root route `/` and serve `public/landing/assets/*` under `/landing/assets/*`.
3. Strict CSP compatibility:
   - Compatible with `script-src 'self'`: **zero inline executable `<script>` tags** and **zero inline event handlers** (`onclick`, `onsubmit`, etc.).
   - Pre-paint color scheme restoration loads via external `assets/theme-init.js`.
   - When wiring `waitlist` or `lead` native POST endpoints to a CSRF-protected Laravel Rust route, include your CSRF token field via `conversion.<mode>.hiddenFields` (or mount a public rate-limited intake route with validation and honeypot protection).
4. Optional fonts: the page uses zero external font CDNs by default for fast LCP and offline builds. Host `Instrument Sans` and `Instrument Serif` `.woff2` files locally if you want the exact webfonts to override the tuned system fallbacks.

## Standalone originals gallery (`templates/landing/originals`)

Ten standalone `pt-BR` prototypes live under `templates/landing/originals/` with zero runtime dependency on `build.mjs`, zero CDN calls, and local license notices beside all bundled fonts:

- **Recorte (`desk`)**: graphite editing desk prototype comparing before/after hierarchy, contrast, and spacing.
- **Prova (`press`)**: warm ivory monograph prototype with an interactive 3-page book spread and marginal notes.
- **Farol (`atlas`)**: deep indigo nautical chart prototype with interactive port hotspots and simulated auth/team/billing panels.
- **Insônia FM (`radio`)**: translucent cherry-red 1998 boombox prototype with local procedural Web Audio, three pirate FM stories, and a cassette J-card acquisition demo.
- **Enxerto (`orchard`)**: guava-pink botanical lithograph prototype guiding citrus variety selection, trunk grafting, and a local seed-envelope reservation demo.
- **Ausente (`archive`)**: billiard-green investigative desk prototype (Santos, 1976) with envelope opening, manipulable artifacts, spatial contradiction reveal, and a local reply-letter demo.
- **Pauta (`pauta`)**: butter-paper jazz poster prototype for independent event ticketing (`R$ 0` up to 50 guests, `R$ 49` per event) with simulated lot sales, searchable guest list, duplicate-entry gate validation, and a tear-off event creation stub.
- **Barro (`barro`)**: lavender-plaster ceramics magazine prototype (`R$ 189` kit for 2 mugs) with synchronized glaze switching (Aveia, Ameixa, Sálvia), quantity stepper, local SP logistics toggle, and an in-memory reservation summary.
- **VÃO (`studio`)**: studio-blue 3D-printed lighting storefront (`Luminária Duna`, `Vaso Sopro`, `Bandeja Maré`) with day/dusk lighting toggle, finish switching, local shopping bag dialog, and accessible custom-order summary form.
- **entrelinha (`merch`)**: cool-paper minimalist apparel lookbook for developers with signature `Peça / Ponto` flat-lay ↔ macro view toggles, color swatches, size validation, size-guide dialog, local bag drawer, and simulated checkout.

They are **not** linked from standard `--showcase` builds (so standard builds never emit broken links). To bundle them alongside the 3×4 matrix and inject the compact 13-design gallery navigation into `<outdir>/showcase/index.html`:

```bash
node templates/landing/build.mjs dist/preview --showcase
node templates/landing/originals/build.mjs dist/preview
```

`originals/build.mjs` copies `desk`, `press`, `atlas`, `radio`, `orchard`, `archive`, `pauta`, `barro`, `studio`, and `merch` into `<outdir>/showcase/originals/{desk,press,atlas,radio,orchard,archive,pauta,barro,studio,merch}/` and idempotently adds a compact gallery bar covering all thirteen designs (`Precision`, `Editorial`, `Playful`, `Recorte`, `Prova`, `Farol`, `Insônia FM`, `Enxerto`, `Ausente`, `Pauta`, `Barro`, `VÃO`, `entrelinha`). On compact mobile viewports (`<= 720px`), the duplicate matrix chip row and slug tags hide cleanly so all ten original chips stay compact without repeating the theme controls above. All forms inside the originals are local simulations with submit disabled and PII `name` attributes omitted when JavaScript is disabled.

## Reordering and customizing content

See [types.d.ts](types.d.ts) for the full configuration contract and [content.default.mjs](content.default.mjs) for the default values. To reorder or omit sections, pass `sections`:

```json
{
  "theme": "editorial",
  "mode": "sale",
  "sections": ["hero", "comparison", "conversion", "faq"]
}
```

Valid section IDs: `hero`, `proof`, `showcase`, `comparison`, `architecture`, `conversion`, `faq`.

### Programmatic API

```js
import { buildLanding, renderPage, validateConfig, DEFAULT_CONFIG } from './templates/landing/build.mjs';

const result = await buildLanding(
  { theme: 'playful', mode: 'lead', sections: ['hero', 'showcase', 'conversion'] },
  { outDir: './public/landing', assetBase: '/landing/', showcase: false },
);
```

## Verification

Run the dependency-free Node test suite (requires Node 22+):

```bash
node --test templates/landing/*.test.mjs
```

It verifies standalone builds, `--asset-base /landing/`, strict CSP (`script-src 'self'`), all 12 theme × mode variants, noindex showcase exclusion/inclusion, semantic HTML without JS, accessibility attributes, demo vs live endpoint validation (`waitlist`, `lead`, `sale`, `pwyw`), billing interval toggle rendering and live `href` updates, HTTPS checkout enforcement, XSS escaping, section reordering, CSS variable parity across shells, and WCAG 2.2 AA contrast ratios for all 3 themes × light/dark palettes.
