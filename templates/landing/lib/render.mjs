/**
 * Pure semantic HTML renderer for compiled laravel-rust-kit landing pages.
 * Produces full readable content without JS, strict CSP (`script-src 'self'`),
 * zero inline scripts, zero inline event handlers, zero inline style attributes,
 * and configurable asset base URLs.
 *
 * Three genuinely distinct art-directed compositions:
 *   - precision: cinematic Pulse/Gobbi dark obsidian stage + luminous exploded
 *                glass hardware stack + interactive app UI zoom reveal
 *   - editorial: warm Arki rag-paper monograph + custom etched cutaway SaaS
 *                foundry + asymmetric illustrated story + annotated SVG diagram
 *   - playful:   FitFolio centered punchy type + custom inline doodles + 3-screen
 *                real UI fan + curved hand-drawn scrapbook journey
 */

import { escapeAttr, escapeHtml, formatAttrs, isHttpsUrl, safeId, safeJsonForScript, sanitizeHref } from './html.mjs';
import { normalizeAnalyticsProvider, normalizeAssetBase, resolveSections, VALID_SECTIONS, validateConfig } from './validate.mjs';

const THEME_COLORS = {
  precision: { light: '#f6f8fc', dark: '#05070e' },
  editorial: { light: '#f7f5f0', dark: '#131210' },
  playful: { light: '#faf8f4', dark: '#141210' },
};

function renderThemeColorMeta(theme, defaultScheme) {
  const palette = THEME_COLORS[theme] ?? THEME_COLORS.precision;
  if (defaultScheme === 'light') {
    return `<meta name="theme-color" content="${palette.light}">`;
  }
  if (defaultScheme === 'dark') {
    return `<meta name="theme-color" content="${palette.dark}">`;
  }
  return [
    `<meta name="theme-color" content="${palette.light}" media="(prefers-color-scheme: light)">`,
    `<meta name="theme-color" content="${palette.dark}" media="(prefers-color-scheme: dark)">`,
  ].join('\n  ');
}

const PRECISION_LAYERS = [
  { id: 'shell', label: 'Inertia Shell', title: 'Vue 3.5 · React 19 · Svelte 5', detail: 'Source-owned pages sharing one design token contract and layout shell.', x: '68%', y: '17%' },
  { id: 'dto', label: 'Typed DTO Bridge', title: 'Rust → TypeScript Contracts', detail: 'Generated Inertia prop shapes eliminate silent JSON drift across frontends.', x: '18%', y: '34%' },
  { id: 'modules', label: 'Modular Core', title: 'Auth · Tenancy · Admin · Flags · API', detail: 'Install only what you need into a plain modular monolith you edit directly.', x: '78%', y: '47%' },
  { id: 'billing', label: 'Billing Boundary', title: 'Stripe · Polar · AbacatePay · Woovi', detail: 'Explicit per-provider capability flags and one deduplicated webhook ledger.', x: '17%', y: '59%' },
  { id: 'rls', label: 'Postgres 17 RLS', title: 'Force Row-Level Security', detail: 'Transaction-local tenant context separates organizations inside the database.', x: '76%', y: '74%' },
  { id: 'base', label: 'Docker · TLS', title: 'Pure-Rust TLS & Self-Hosting', detail: 'Multi-stage container image with /up liveness, /ready readiness, and zero cloud lock-in.', x: '22%', y: '86%' },
];

function assetUrl(assetBase, filename) {
  return `${assetBase}assets/${filename}`;
}

function resolveHeroCopy(config) {
  const base = config.hero.default;
  const override = config.hero.byTheme?.[config.theme] ?? {};
  const modeCta =
    override.primaryCtaByMode?.[config.mode] ??
    override.primaryCtaLabel ??
    base.primaryCtaByMode?.[config.mode] ??
    base.primaryCtaLabel;
  const modeMicrocopy =
    override.microcopyByMode?.[config.mode] ??
    base.microcopyByMode?.[config.mode] ??
    override.microcopy ??
    base.microcopy;
  return {
    headline: override.headline ?? base.headline,
    subheadline: override.subheadline ?? base.subheadline,
    primaryCtaLabel: modeCta,
    secondaryCta: override.secondaryCta ?? base.secondaryCta,
    microcopy: modeMicrocopy,
  };
}

function filterActiveLinks(links, activeSectionSet) {
  const knownSections = new Set(VALID_SECTIONS);
  return (links || []).filter((link) => {
    const href = String(link?.href || '').trim();
    if (href.startsWith('#')) {
      const id = href.slice(1);
      if (knownSections.has(id)) return activeSectionSet.has(id);
    }
    return true;
  });
}

function resolveHeaderCtaLabel(mode, customLabel) {
  if (typeof customLabel === 'string' && customLabel.trim()) {
    return customLabel.trim();
  }
  if (mode === 'sale') return 'See pricing';
  if (mode === 'lead') return 'Walkthrough';
  if (mode === 'pwyw') return 'Choose your price';
  return 'Release notes';
}

function formatCurrencyAmount(amount, currency) {
  const code = String(currency || 'USD').trim().toUpperCase() || 'USD';
  const digits = Number.isInteger(amount) ? 0 : 2;
  try {
    return new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: code,
      minimumFractionDigits: digits,
      maximumFractionDigits: 2,
    }).format(amount);
  } catch {
    return `${code} ${amount}`;
  }
}

function isPlainRecord(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

function resolveActiveInterval(intervals, defaultInterval) {
  const ids = (Array.isArray(intervals) ? intervals : [])
    .map((option) => (isPlainRecord(option) ? option.id : undefined))
    .filter((id) => typeof id === 'string' && id.trim());
  if (typeof defaultInterval === 'string' && ids.includes(defaultInterval)) return defaultInterval;
  return ids[0] ?? null;
}

/* -------------------------------------------------------------------------- */
/* Original custom inline SVGs (no emoji, zero external assets, CSP-safe)     */
/* -------------------------------------------------------------------------- */

function renderDoodleShield() {
  return `<svg class="inline-doodle" viewBox="0 0 44 44" width="40" height="40" aria-hidden="true">
    <path d="M22 4c5.5 4.2 11.2 5.4 15 6.2-.4 12.8-5.4 22.8-15 29.8C12.4 33 7.4 23 7 10.2 10.8 9.4 16.5 8.2 22 4Z" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="2.6" stroke-linejoin="round"/>
    <path d="M16.5 22.2l4.2 4.3 7.8-9.2" fill="none" stroke="var(--lp-doodle-accent)" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>`;
}

function renderDoodleBolt() {
  return `<svg class="inline-doodle" viewBox="0 0 44 44" width="38" height="38" aria-hidden="true">
    <path d="M25.5 4.5 9.5 24h10.5l-2 15.5L34.5 20H24l1.5-15.5Z" fill="var(--lp-doodle-accent)" stroke="var(--foreground)" stroke-width="2.5" stroke-linejoin="round"/>
  </svg>`;
}

function renderFanDoodleKey() {
  return `<svg class="fan-doodle fan-doodle--left" viewBox="0 0 64 48" width="58" height="44" aria-hidden="true">
    <circle cx="20" cy="24" r="11" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="2.5"/>
    <circle cx="20" cy="24" r="3.5" fill="var(--foreground)"/>
    <path d="M31 24h24M46 24v9M53 24v7" stroke="var(--foreground)" stroke-width="2.6" stroke-linecap="round"/>
    <path d="M8 9l3 5M21 5v5M35 8l-3 5" stroke="var(--lp-doodle-accent)" stroke-width="2.2" stroke-linecap="round"/>
  </svg>`;
}

function renderFanDoodleBurst() {
  return `<svg class="fan-doodle fan-doodle--center" viewBox="0 0 68 34" width="64" height="32" aria-hidden="true">
    <path d="M12 29L6 14M26 25l-2-16M42 25l2-16M56 29l6-15" stroke="var(--foreground)" stroke-width="2.8" stroke-linecap="round"/>
    <circle cx="34" cy="9" r="3" fill="var(--lp-doodle-accent)"/>
  </svg>`;
}

function renderFanDoodleCard() {
  return `<svg class="fan-doodle fan-doodle--right" viewBox="0 0 64 48" width="58" height="44" aria-hidden="true">
    <rect x="8" y="12" width="44" height="29" rx="6" transform="rotate(-7 30 26)" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="2.5"/>
    <path d="M10 21l42-5" stroke="var(--foreground)" stroke-width="2.6"/>
    <rect x="16" y="29" width="12" height="6" rx="2" transform="rotate(-7 22 32)" fill="var(--lp-doodle-accent)"/>
    <path d="M51 7l4-4M55 15h5" stroke="var(--lp-svg-accent-alt)" stroke-width="2.4" stroke-linecap="round"/>
  </svg>`;
}

function renderCurvedJourneyArrow(variant = 'right') {
  if (variant === 'left') {
    return `<svg class="journey-arrow journey-arrow--left" viewBox="0 0 120 44" width="120" height="44" aria-hidden="true">
      <path d="M110 8 C78 6, 48 22, 16 34" fill="none" stroke="var(--foreground)" stroke-width="2.4" stroke-dasharray="6 5" stroke-linecap="round"/>
      <path d="M24 25 L14 35 L28 38" fill="none" stroke="var(--foreground)" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
    </svg>`;
  }
  return `<svg class="journey-arrow journey-arrow--right" viewBox="0 0 120 44" width="120" height="44" aria-hidden="true">
    <path d="M10 8 C42 6, 72 22, 104 34" fill="none" stroke="var(--foreground)" stroke-width="2.4" stroke-dasharray="6 5" stroke-linecap="round"/>
    <path d="M96 25 L106 35 L92 38" fill="none" stroke="var(--foreground)" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>`;
}

function renderPlayfulArchitectureSvg() {
  // Hand-drawn field-guide SVG diagram synced with the interactive 4-step scrapbook walkthrough.
  return `<div class="illustration-frame" data-illustration>
  <svg viewBox="0 0 640 380" width="640" height="380" role="img" aria-labelledby="lrk-svg-title lrk-svg-desc">
    <title id="lrk-svg-title">Interactive architecture map for laravel-rust-kit</title>
    <desc id="lrk-svg-desc">Four connected stations: choose shell and modules, enforce PostgreSQL 17 tenant walls, wire card and Pix billing adapters, and self-host one container.</desc>

    <!-- Hand-drawn dashed ink journey connectors -->
    <g fill="none" stroke="var(--foreground)" stroke-width="2.6" stroke-dasharray="7 6" stroke-linecap="round">
      <path d="M188 106 C206 94, 214 96, 228 106" />
      <path d="M412 106 C428 96, 438 96, 452 106" />
      <path d="M532 172 C536 188, 526 196, 514 206" />
      <path d="M148 206 C100 198, 92 184, 96 170" opacity="0.45" />
    </g>

    <!-- Node 1: Shell & Modules -->
    <g class="svg-node" data-svg-node="stack">
      <rect x="24" y="34" width="164" height="136" rx="16" fill="var(--card)" stroke="var(--foreground)" stroke-width="2.8" />
      <rect x="40" y="50" width="132" height="28" rx="8" fill="var(--primary)" />
      <text x="106" y="69" text-anchor="middle" font-size="12.5" font-weight="800" fill="var(--primary-foreground)">1. Pick your stack</text>
      <rect x="40" y="90" width="60" height="26" rx="7" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="70" y="108" text-anchor="middle" font-size="11" font-weight="700" fill="var(--lp-highlight-fg)">auth</text>
      <rect x="110" y="90" width="62" height="26" rx="7" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="141" y="108" text-anchor="middle" font-size="11" font-weight="700" fill="var(--lp-highlight-fg)">tenancy</text>
      <rect x="40" y="126" width="132" height="28" rx="7" fill="var(--secondary)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="106" y="145" text-anchor="middle" font-size="11" font-weight="700" fill="var(--foreground)">Vue · React · Svelte</text>
    </g>

    <!-- Node 2: Postgres 17 RLS -->
    <g class="svg-node" data-svg-node="rls">
      <rect x="228" y="34" width="184" height="136" rx="16" fill="var(--card)" stroke="var(--foreground)" stroke-width="2.8" />
      <rect x="244" y="50" width="152" height="28" rx="8" fill="var(--lp-svg-accent-alt)" />
      <text x="320" y="69" text-anchor="middle" font-size="12.5" font-weight="800" fill="var(--background)">2. Tenant walls</text>
      <rect x="244" y="90" width="68" height="64" rx="8" fill="var(--surface-subtle)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="278" y="118" text-anchor="middle" font-size="11.5" font-weight="800" fill="var(--foreground)">Org A</text>
      <text x="278" y="138" text-anchor="middle" font-size="10" fill="var(--muted-foreground)">isolated</text>
      <line x1="320" y1="88" x2="320" y2="156" stroke="var(--foreground)" stroke-width="3.5" stroke-linecap="round" />
      <rect x="328" y="90" width="68" height="64" rx="8" fill="var(--surface-subtle)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="362" y="118" text-anchor="middle" font-size="11.5" font-weight="800" fill="var(--foreground)">Org B</text>
      <text x="362" y="138" text-anchor="middle" font-size="10" fill="var(--muted-foreground)">isolated</text>
    </g>

    <!-- Node 3: Billing Adapters -->
    <g class="svg-node" data-svg-node="adapters">
      <rect x="452" y="34" width="164" height="136" rx="16" fill="var(--card)" stroke="var(--foreground)" stroke-width="2.8" />
      <rect x="468" y="50" width="132" height="28" rx="8" fill="var(--primary)" />
      <text x="534" y="69" text-anchor="middle" font-size="12.5" font-weight="800" fill="var(--primary-foreground)">3. Billing mix</text>
      <rect x="468" y="90" width="62" height="26" rx="7" fill="var(--secondary)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="499" y="108" text-anchor="middle" font-size="11" font-weight="700" fill="var(--foreground)">Stripe</text>
      <rect x="538" y="90" width="62" height="26" rx="7" fill="var(--secondary)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="569" y="108" text-anchor="middle" font-size="11" font-weight="700" fill="var(--foreground)">Polar</text>
      <rect x="468" y="126" width="62" height="28" rx="7" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="499" y="145" text-anchor="middle" font-size="10.5" font-weight="700" fill="var(--lp-highlight-fg)">Abacate</text>
      <rect x="538" y="126" width="62" height="28" rx="7" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="1.8" />
      <text x="569" y="145" text-anchor="middle" font-size="11" font-weight="700" fill="var(--lp-highlight-fg)">Woovi</text>
    </g>

    <!-- Node 4: Self-hosted binary -->
    <g class="svg-node" data-svg-node="ship">
      <rect x="36" y="208" width="568" height="136" rx="18" fill="var(--card)" stroke="var(--foreground)" stroke-width="2.8" />
      <rect x="60" y="230" width="166" height="32" rx="9" fill="var(--foreground)" />
      <text x="143" y="251" text-anchor="middle" font-size="12.5" font-weight="800" fill="var(--background)">4. Self-hosted ship</text>
      <text x="60" y="289" font-size="15" font-weight="800" fill="var(--foreground)">One hardened container · Source you own</text>
      <text x="60" y="315" font-size="12.5" fill="var(--muted-foreground)">/up liveness · /ready readiness · pure-Rust TLS · MIT</text>
      <rect x="454" y="230" width="126" height="88" rx="12" fill="var(--lp-highlight-bg)" stroke="var(--foreground)" stroke-width="2.4" />
      <path d="M474 256 H560 M474 274 H560 M474 292 H528" stroke="var(--primary)" stroke-width="4.5" stroke-linecap="round" />
      <circle cx="548" cy="292" r="8" fill="var(--lp-svg-accent-alt)" stroke="var(--foreground)" stroke-width="1.8" />
    </g>
  </svg>
</div>`;
}

function renderEditorialBoundaryDiagram() {
  // Annotated print-style architectural diagram illustrating the 4 independent controls.
  return `<figure class="editorial-diagram" aria-labelledby="ed-diag-caption">
  <svg viewBox="0 0 880 310" width="880" height="310" role="img" aria-labelledby="ed-diag-title ed-diag-desc">
    <title id="ed-diag-title">Four distinct architectural controls</title>
    <desc id="ed-diag-desc">Entitlements, Authorization, Release gates, and Experiments sit as four parallel independent columns feeding one request policy check.</desc>

    <!-- Top horizontal request bus -->
    <path d="M90 48 H790" stroke="var(--foreground)" stroke-width="2.2" stroke-linecap="round" />
    <text x="440" y="30" text-anchor="middle" font-size="12" font-weight="700" letter-spacing="0.06em" fill="var(--muted-foreground)">INCOMING REQUEST / BACKGROUND JOB</text>

    <!-- Four independent vertical control shafts -->
    <g>
      <path d="M135 48 V92" stroke="var(--foreground)" stroke-width="2" />
      <circle cx="135" cy="48" r="4.5" fill="var(--lp-etch-accent)" stroke="var(--foreground)" stroke-width="1.5" />
      <rect x="42" y="92" width="186" height="132" rx="4" fill="var(--card)" stroke="var(--foreground)" stroke-width="2" />
      <line x1="42" y1="126" x2="228" y2="126" stroke="var(--border)" stroke-width="1.4" />
      <text x="135" y="114" text-anchor="middle" font-size="13.5" font-weight="700" fill="var(--foreground)">Entitlements</text>
      <text x="135" y="154" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">Verified billing state</text>
      <text x="135" y="174" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">&amp; product policy</text>
      <text x="135" y="206" text-anchor="middle" font-size="11" font-weight="700" fill="var(--primary)">Never from redirects</text>
    </g>

    <g>
      <path d="M338 48 V92" stroke="var(--foreground)" stroke-width="2" />
      <circle cx="338" cy="48" r="4.5" fill="var(--primary)" stroke="var(--foreground)" stroke-width="1.5" />
      <rect x="245" y="92" width="186" height="132" rx="4" fill="var(--card)" stroke="var(--foreground)" stroke-width="2" />
      <line x1="245" y1="126" x2="431" y2="126" stroke="var(--border)" stroke-width="1.4" />
      <text x="338" y="114" text-anchor="middle" font-size="13.5" font-weight="700" fill="var(--foreground)">Authorization</text>
      <text x="338" y="154" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">Role &amp; module</text>
      <text x="338" y="174" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">permission checks</text>
      <text x="338" y="206" text-anchor="middle" font-size="11" font-weight="700" fill="var(--primary)">Never role-name strings</text>
    </g>

    <g>
      <path d="M542 48 V92" stroke="var(--foreground)" stroke-width="2" />
      <circle cx="542" cy="48" r="4.5" fill="var(--lp-etch-accent)" stroke="var(--foreground)" stroke-width="1.5" />
      <rect x="449" y="92" width="186" height="132" rx="4" fill="var(--card)" stroke="var(--foreground)" stroke-width="2" />
      <line x1="449" y1="126" x2="635" y2="126" stroke="var(--border)" stroke-width="1.4" />
      <text x="542" y="114" text-anchor="middle" font-size="13.5" font-weight="700" fill="var(--foreground)">Release gates</text>
      <text x="542" y="154" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">Account, user, or</text>
      <text x="542" y="174" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">percentage rollout</text>
      <text x="542" y="206" text-anchor="middle" font-size="11" font-weight="700" fill="var(--primary)">Decoupled from plans</text>
    </g>

    <g>
      <path d="M745 48 V92" stroke="var(--foreground)" stroke-width="2" />
      <circle cx="745" cy="48" r="4.5" fill="var(--primary)" stroke="var(--foreground)" stroke-width="1.5" />
      <rect x="652" y="92" width="186" height="132" rx="4" fill="var(--card)" stroke="var(--foreground)" stroke-width="2" />
      <line x1="652" y1="126" x2="838" y2="126" stroke="var(--border)" stroke-width="1.4" />
      <text x="745" y="114" text-anchor="middle" font-size="13.5" font-weight="700" fill="var(--foreground)">Experiments</text>
      <text x="745" y="154" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">Variant assignment</text>
      <text x="745" y="174" text-anchor="middle" font-size="11.5" fill="var(--muted-foreground)">+ separate exposure</text>
      <text x="745" y="206" text-anchor="middle" font-size="11" font-weight="700" fill="var(--primary)">Optional flags module</text>
    </g>

    <!-- Bottom independent evaluation collector -->
    <g stroke="var(--foreground)" stroke-width="1.8" stroke-dasharray="5 4">
      <path d="M135 224 V262" />
      <path d="M338 224 V262" />
      <path d="M542 224 V262" />
      <path d="M745 224 V262" />
    </g>
    <path d="M90 262 H790" stroke="var(--foreground)" stroke-width="2.2" stroke-linecap="round" />
    <text x="440" y="289" text-anchor="middle" font-size="12" font-weight="600" fill="var(--foreground)">Evaluated together at runtime · Never collapsed into one column or role check</text>
  </svg>
  <figcaption id="ed-diag-caption" class="figure-caption">Plate IV — Independent control boundaries inside the modular monolith.</figcaption>
</figure>`;
}

/* -------------------------------------------------------------------------- */
/* Reusable interactive console workbench (always BELOW hero, never hero!)    */
/* -------------------------------------------------------------------------- */

function renderConsoleWidget(config, { includeModuleBuilder = false, idPrefix = 'demo' } = {}) {
  const tabs = config.showcase.demoTabs;
  const tabButtons = tabs
    .map((tab, i) => {
      const tabId = `${idPrefix}-tab-${safeId(tab.id)}`;
      const panelId = `${idPrefix}-panel-${safeId(tab.id)}`;
      return `<button type="button" class="console-tab" role="tab" id="${tabId}" aria-controls="${panelId}" aria-selected="${i === 0 ? 'true' : 'false'}" tabindex="${i === 0 ? '0' : '-1'}">${escapeHtml(tab.label)}</button>`;
    })
    .join('\n          ');

  const panels = tabs
    .map((tab, i) => {
      const tabId = `${idPrefix}-tab-${safeId(tab.id)}`;
      const panelId = `${idPrefix}-panel-${safeId(tab.id)}`;
      const codeAttr = i === 0 && includeModuleBuilder ? ' data-cli-dynamic' : '';
      return `<div class="console-panel" role="tabpanel" id="${panelId}" aria-labelledby="${tabId}">
        <div class="console-panel-meta">
          <strong>${escapeHtml(tab.filename)}</strong>
          <span>${escapeHtml(tab.description)}</span>
        </div>
        <pre class="console-pre" tabindex="0" aria-label="${escapeAttr(`${tab.label} code example`)}"><code${codeAttr}>${escapeHtml(tab.code)}</code></pre>
        ${tab.commandNote ? `<p class="console-note">${escapeHtml(tab.commandNote)}</p>` : ''}
      </div>`;
    })
    .join('\n      ');

  const builderHtml =
    includeModuleBuilder && config.showcase.modules?.length
      ? `<div class="module-builder" data-module-builder>
      <div class="module-builder-head">
        <strong>Compose your generated app</strong>
        <span class="field-help tabular-nums" data-module-count>${config.showcase.modules.filter((m) => m.defaultEnabled).length} selected</span>
      </div>
      <div class="module-chips" role="group" aria-label="Optional starter modules">
        ${config.showcase.modules
          .map(
            (mod) =>
              `<button type="button" class="module-chip" data-module-chip="${escapeAttr(mod.id)}" aria-pressed="${mod.defaultEnabled ? 'true' : 'false'}">${escapeHtml(mod.label)}</button>`,
          )
          .join('\n        ')}
      </div>
    </div>`
      : '';

  return `<div class="console-shell" data-console data-ui>
      <div class="console-topbar">
        <div class="console-tabs" role="tablist" aria-label="Interactive architecture snippets">
          ${tabButtons}
        </div>
        <button type="button" class="console-copy-btn" data-copy-active>Copy snippet</button>
      </div>
      ${panels}
      <p class="sr-only" role="status" aria-live="polite" data-console-status></p>
    </div>
    ${builderHtml}`;
}

/* -------------------------------------------------------------------------- */
/* HERO SECTIONS — Three utterly distinct opening stages                      */
/* -------------------------------------------------------------------------- */

function renderPrecisionHero(config, hero, base) {
  const secondary = hero.secondaryCta;
  const layerBtns = PRECISION_LAYERS.map(
    (layer, idx) =>
      `<button type="button" class="stack-pill" data-stack-trigger="${escapeAttr(layer.id)}" aria-pressed="${idx === 0 ? 'true' : 'false'}">${escapeHtml(layer.label)}</button>`,
  ).join('\n          ');

  const layerDescriptions = PRECISION_LAYERS.map(
    (layer, idx) =>
      `<div class="stack-detail" data-stack-panel="${escapeAttr(layer.id)}"${idx === 0 ? '' : ' data-initially-hidden="true"'}>
          <strong>${escapeHtml(layer.title)}</strong>
          <span>${escapeHtml(layer.detail)}</span>
        </div>`,
  ).join('\n        ');

  return `<section class="hero hero--precision" id="top" aria-labelledby="hero-heading">
  <div class="stage-ambient" aria-hidden="true"></div>
  <div class="container precision-hero-inner">
    <div class="precision-hero-head">
      <h1 id="hero-heading">${escapeHtml(hero.headline)}</h1>
      <p class="hero-sub">${escapeHtml(hero.subheadline)}</p>
      <div class="hero-actions">
        <a class="btn btn-stage-primary" href="#conversion">${escapeHtml(hero.primaryCtaLabel)}</a>
        ${secondary ? `<a class="btn btn-stage-ghost" href="${escapeAttr(sanitizeHref(secondary.href, '#proof'))}">${escapeHtml(secondary.label)}</a>` : ''}
      </div>
      ${hero.microcopy ? `<p class="hero-micro">${escapeHtml(hero.microcopy)}</p>` : ''}
    </div>

    <div class="precision-stage-visual" data-stack-explorer>
      <figure class="precision-stack-figure" data-parallax="stack">
        <img
          class="precision-art precision-art--light"
          src="${escapeAttr(assetUrl(base, 'precision-stack-light.webp'))}"
          alt="Exploded isometric optical crystal glass stack of laravel-rust-kit layers on an ice surface: Inertia Shell, Typed DTO Bridge, Modular Core, Billing Boundary, PostgreSQL 17 RLS tenant vaults, and Docker pure-Rust TLS base."
          width="1400"
          height="1120"
          fetchpriority="high"
          decoding="async"
        >
        <img
          class="precision-art precision-art--dark"
          src="${escapeAttr(assetUrl(base, 'precision-stack.webp'))}"
          alt="Exploded isometric hardware-like glass stack of laravel-rust-kit layers: Inertia Shell, Typed DTO Bridge, Modular Core, Billing Boundary, PostgreSQL 17 RLS tenant vaults, and Docker pure-Rust TLS base."
          width="1400"
          height="1120"
          loading="eager"
          decoding="sync"
        >
      </figure>

      <div class="stack-controls" role="group" aria-label="Inspect architecture layers">
        ${layerBtns}
      </div>
      <div class="stack-detail-bar" role="status" aria-live="polite">
        ${layerDescriptions}
      </div>
    </div>
  </div>
</section>`;
}

function renderEditorialHero(config, hero, base) {
  const secondary = hero.secondaryCta;
  return `<section class="hero hero--editorial" id="top" aria-labelledby="hero-heading">
  <div class="container editorial-hero-grid">
    <div class="editorial-hero-copy">
      <h1 id="hero-heading">${escapeHtml(hero.headline)}</h1>
      <p class="hero-sub">${escapeHtml(hero.subheadline)}</p>
      <div class="hero-actions">
        <a class="btn btn-primary" href="#conversion">${escapeHtml(hero.primaryCtaLabel)}</a>
        ${secondary ? `<a class="btn btn-secondary" href="${escapeAttr(sanitizeHref(secondary.href, '#comparison'))}">${escapeHtml(secondary.label)}</a>` : ''}
      </div>
      ${hero.microcopy ? `<p class="hero-micro">${escapeHtml(hero.microcopy)}</p>` : ''}
    </div>

    <figure class="editorial-plate-hero">
      <img
        class="editorial-art editorial-art--light"
        src="${escapeAttr(assetUrl(base, 'editorial-factory.webp'))}"
        alt="Architectural ink etching cutaway of a SaaS assembly foundry: Vue, React, and Svelte window frames hoisted above a passkey gatehouse, Rust-to-TypeScript gear press, four-pipe billing manifold into a deduplication hopper, isolated Postgres 17 tenant cellar vaults, and a self-hosted Docker container on rails."
        width="1600"
        height="1120"
        fetchpriority="high"
        decoding="async"
      >
      <img
        class="editorial-art editorial-art--dark"
        src="${escapeAttr(assetUrl(base, 'editorial-factory-dark.webp'))}"
        alt="Dark slate architectural etching cutaway of a SaaS assembly foundry showing Vue, React, and Svelte shells, passkey gatehouse, typed contract press, four-adapter billing manifold, isolated Postgres 17 tenant vaults, and a self-hosted Docker container."
        width="1600"
        height="1120"
        loading="eager"
        decoding="sync"
      >
    </figure>
  </div>
</section>`;
}

function renderPlayfulHero(config, hero, base) {
  const secondary = hero.secondaryCta;
  return `<section class="hero hero--playful" id="top" aria-labelledby="hero-heading">
  <div class="container playful-hero-inner">
    <div class="playful-hero-head">
      <h1 id="hero-heading" class="playful-display">
        <span>Build the</span> ${renderDoodleBolt()} <span>product.</span>
        <br>
        <span>Not auth</span> ${renderDoodleShield()} <span>again.</span>
      </h1>
      <p class="hero-sub">${escapeHtml(hero.subheadline)}</p>
      <div class="hero-actions playful-hero-actions">
        <a class="btn btn-primary" href="#conversion">${escapeHtml(hero.primaryCtaLabel)}</a>
        ${secondary ? `<a class="btn btn-secondary" href="${escapeAttr(sanitizeHref(secondary.href, '#showcase'))}">${escapeHtml(secondary.label)}</a>` : ''}
      </div>
      ${hero.microcopy ? `<p class="hero-micro">${escapeHtml(hero.microcopy)}</p>` : ''}
    </div>

    <div class="playful-fan" role="group" aria-label="Sample app screens rendered from the Vue shell (fictional Northwind Labs preview data)">
      <div class="fan-slot fan-slot--left">
        ${renderFanDoodleKey()}
        <div class="device-frame device-frame--left">
          <img
            src="${escapeAttr(assetUrl(base, 'app-mobile-auth-light.webp'))}"
            alt="Mobile sign-in screen rendered from the generated Vue shell in Playful theme with email, password, Google, GitHub, passkey, and magic link options and no validation errors."
            width="520"
            height="1040"
            fetchpriority="high"
            decoding="async"
          >
        </div>
      </div>

      <div class="fan-slot fan-slot--center">
        ${renderFanDoodleBurst()}
        <div class="device-frame device-frame--center">
          <img
            src="${escapeAttr(assetUrl(base, 'app-mobile-dashboard-light.webp'))}"
            alt="Mobile dashboard screen rendered from the generated Vue shell in Playful theme for Northwind Labs showing $14,820.00 MRR, 12 active projects, and 8 members (sample preview data)."
            width="520"
            height="1040"
            fetchpriority="high"
            decoding="async"
          >
        </div>
      </div>

      <div class="fan-slot fan-slot--right">
        ${renderFanDoodleCard()}
        <div class="device-frame device-frame--right">
          <img
            src="${escapeAttr(assetUrl(base, 'app-mobile-analytics-light.webp'))}"
            alt="Mobile analytics screen rendered from the generated Vue shell in Playful theme showing period, provider, and granularity filters alongside MRR, ARPU, and churn rate (sample preview data)."
            width="520"
            height="1040"
            fetchpriority="high"
            decoding="async"
          >
        </div>
      </div>
    </div>
  </div>
</section>`;
}

function renderHeroSection(config, options) {
  const hero = resolveHeroCopy(config);
  const base = options.assetBase;
  if (config.theme === 'precision') return renderPrecisionHero(config, hero, base);
  if (config.theme === 'editorial') return renderEditorialHero(config, hero, base);
  return renderPlayfulHero(config, hero, base);
}

/* -------------------------------------------------------------------------- */
/* PROOF / PRODUCT REVEAL — Real UI Zooms & Zero Repo Counts                  */
/* -------------------------------------------------------------------------- */

function renderProofSection(config, options) {
  const { proof } = config;
  const base = options.assetBase;

  if (config.theme === 'precision') {
    return `<section class="lp-section lp-section--reveal" id="proof" aria-labelledby="proof-heading">
  <div class="container">
    <div class="section-header section-header--split">
      <div>
        <h2 id="proof-heading">${escapeHtml(proof.heading)}</h2>
        <p class="section-lead">${escapeHtml(proof.lead)}</p>
      </div>
      <div class="ui-switcher" role="tablist" aria-label="Switch preview application screen" data-screen-switcher>
        <button type="button" class="ui-switch-btn" role="tab" id="view-tab-dash" aria-controls="view-panel-dash" aria-selected="true" tabindex="0">Workspace UI</button>
        <button type="button" class="ui-switch-btn" role="tab" id="view-tab-bill" aria-controls="view-panel-bill" aria-selected="false" tabindex="-1">Analytics UI</button>
      </div>
    </div>

    <div class="app-zoom-stage" data-screen-panels data-reveal>
      <!-- Floating magnified detail callouts inspired by agentes2 continuity -->
      <div class="floating-detail floating-detail--left" aria-hidden="true">
        <span class="floating-detail-kicker">Webhook ledger</span>
        <strong class="tabular-nums">0 duplicate grants</strong>
        <span class="floating-detail-sub">UNIQUE (provider, env, dedup_key)</span>
      </div>
      <div class="floating-detail floating-detail--right" aria-hidden="true">
        <span class="floating-detail-kicker">Tenant wall</span>
        <strong>FORCE RLS active</strong>
        <span class="floating-detail-sub">app_user · NOBYPASSRLS</span>
      </div>

      <div class="app-zoom-panel" role="tabpanel" id="view-panel-dash" aria-labelledby="view-tab-dash">
        <div class="app-window-frame">
          <div class="app-window-bar" aria-hidden="true">
            <span class="win-dot"></span><span class="win-dot"></span><span class="win-dot"></span>
            <span class="win-title">northwind-labs / dashboard</span>
          </div>
          <img
            class="precision-art precision-art--light"
            src="${escapeAttr(assetUrl(base, 'app-dashboard-precision-light.webp'))}"
            alt="Light-mode dashboard rendered from the generated Vue shell in Precision theme for Northwind Labs showing MRR, active projects, revenue curve, provider share bars, cohort insights, and recent projects (sample preview data)."
            width="1280"
            height="1283"
            loading="eager"
            decoding="sync"
          >
          <img
            class="precision-art precision-art--dark"
            src="${escapeAttr(assetUrl(base, 'app-dashboard-dark.webp'))}"
            alt="Dark-mode dashboard rendered from the generated Vue shell in Precision theme for Northwind Labs showing MRR, active projects, revenue curve, provider share bars, cohort insights, and recent projects (sample preview data)."
            width="1280"
            height="1283"
            loading="eager"
            decoding="sync"
          >
        </div>
      </div>

      <div class="app-zoom-panel" role="tabpanel" id="view-panel-bill" aria-labelledby="view-tab-bill" data-initially-hidden="true">
        <div class="app-window-frame">
          <div class="app-window-bar" aria-hidden="true">
            <span class="win-dot"></span><span class="win-dot"></span><span class="win-dot"></span>
            <span class="win-title">northwind-labs / analytics</span>
          </div>
          <img
            class="precision-art precision-art--light"
            src="${escapeAttr(assetUrl(base, 'app-analytics-precision-light.webp'))}"
            alt="Light-mode analytics view rendered from the generated Vue shell in Precision theme showing period, provider, and granularity filters, KPI cards, and trend over time (sample preview data)."
            width="1280"
            height="920"
            loading="eager"
            decoding="sync"
          >
          <img
            class="precision-art precision-art--dark"
            src="${escapeAttr(assetUrl(base, 'app-analytics-dark.webp'))}"
            alt="Dark-mode analytics view rendered from the generated Vue shell in Precision theme showing period, provider, and granularity filters, KPI cards, and trend over time (sample preview data)."
            width="1280"
            height="920"
            loading="eager"
            decoding="sync"
          >
        </div>
      </div>
    </div>

    <ul class="spec-ledger" aria-label="Core architectural guarantees">
      ${proof.items
        .map(
          (item) => `<li class="spec-ledger-item">
        <span class="spec-ledger-key">${escapeHtml(item.value)}</span>
        <span class="spec-ledger-label">${escapeHtml(item.label)}</span>
        <p>${escapeHtml(item.detail)}</p>
      </li>`,
        )
        .join('\n      ')}
    </ul>
    <p class="proof-attribution">${escapeHtml(proof.attribution)}</p>
  </div>
</section>`;
  }

  if (config.theme === 'editorial') {
    return `<section class="lp-section lp-section--muted" id="proof" aria-labelledby="proof-heading">
  <div class="container">
    <div class="section-header">
      <h2 id="proof-heading">${escapeHtml(proof.heading)}</h2>
      <p class="section-lead">${escapeHtml(proof.lead)}</p>
    </div>

    <div class="editorial-plates">
      <figure class="editorial-plate editorial-plate--wide" data-reveal>
        <div class="plate-mat">
          <img
            src="${escapeAttr(assetUrl(base, 'app-dashboard-editorial-light.webp'))}"
            alt="Light-mode dashboard rendered from the generated Vue shell in Editorial theme showing Northwind Labs MRR, active projects, revenue curve, provider share bars, cohort insights, and recent projects (sample preview data)."
            width="1280"
            height="1283"
            loading="lazy"
            decoding="async"
          >
        </div>
        <figcaption class="figure-caption">Plate II — Organization workspace, tenant role context, and multi-provider revenue view (sample preview data).</figcaption>
      </figure>

      <figure class="editorial-plate editorial-plate--narrow" data-reveal>
        <div class="plate-mat">
          <img
            src="${escapeAttr(assetUrl(base, 'app-auth-light.webp'))}"
            alt="Light-mode sign-in screen rendered from the generated Vue shell in Editorial theme offering password login, Google, GitHub, passkeys, and email magic link authentication with no validation errors."
            width="860"
            height="780"
            loading="lazy"
            decoding="async"
          >
        </div>
        <figcaption class="figure-caption">Plate III — Passkeys, magic links, social sign-in, and session controls ready out of the box.</figcaption>
      </figure>
    </div>

    <ul class="editorial-pillars">
      ${proof.items
        .map(
          (item) => `<li>
        <span class="pillar-mark">${escapeHtml(item.value)}</span>
        <div>
          <strong>${escapeHtml(item.label)}</strong>
          <p>${escapeHtml(item.detail)}</p>
        </div>
      </li>`,
        )
        .join('\n      ')}
    </ul>
    <p class="proof-attribution">${escapeHtml(proof.attribution)}</p>
  </div>
</section>`;
  }

  // Playful: tilted desktop Polaroid frame flanked by taped field-guide stickers
  return `<section class="lp-section lp-section--paper-grid" id="proof" aria-labelledby="proof-heading">
  <div class="container">
    <div class="section-header section-header--center">
      <h2 id="proof-heading">${escapeHtml(proof.heading)}</h2>
      <p class="section-lead">${escapeHtml(proof.lead)}</p>
    </div>

    <div class="playful-board">
      <figure class="polaroid-frame" data-reveal>
        <span class="tape-strip" aria-hidden="true"></span>
        <img
          src="${escapeAttr(assetUrl(base, 'app-dashboard-playful-light.webp'))}"
          alt="Desktop dashboard rendered from the generated Vue shell in Playful theme for Northwind Labs showing rounded tactile borders, amber accents, revenue trend, provider share bars, and cohort insights (sample preview data)."
          width="1280"
          height="1283"
          loading="lazy"
          decoding="async"
        >
        <figcaption class="polaroid-caption">Full desktop workspace — Vue, React, or Svelte share one contract (sample preview data).</figcaption>
      </figure>

      <ul class="sticker-column" aria-label="Included product highlights">
        ${proof.items
          .map(
            (item, idx) => `<li class="sticker-note sticker-note--${idx % 2 === 0 ? 'a' : 'b'}">
          <span class="sticker-tag">${escapeHtml(item.value)}</span>
          <strong>${escapeHtml(item.label)}</strong>
          <p>${escapeHtml(item.detail)}</p>
        </li>`,
          )
          .join('\n        ')}
      </ul>
    </div>
    <p class="proof-attribution">${escapeHtml(proof.attribution)}</p>
  </div>
</section>`;
}

/* -------------------------------------------------------------------------- */
/* SHOWCASE — Interactive functional demos preserved BELOW hero               */
/* -------------------------------------------------------------------------- */

function renderShowcaseSection(config) {
  const { showcase } = config;
  if (config.theme === 'playful') {
    return `<section class="lp-section lp-section--accent" id="showcase" aria-labelledby="showcase-heading">
  <div class="container" data-walkthrough>
    <div class="section-header section-header--center">
      <h2 id="showcase-heading">${escapeHtml(showcase.walkthroughHeading)}</h2>
      <p class="section-lead">${escapeHtml(showcase.walkthroughLead || showcase.lead)}</p>
    </div>

    <div class="scrapbook-grid">
      <ol class="walkthrough-list scrapbook-list">
        ${showcase.walkthroughSteps
          .map(
            (step, index) => `<li class="walkthrough-step scrapbook-note scrapbook-note--${index % 2 === 0 ? 'left' : 'right'}" data-walkthrough-step data-svg-target="${escapeAttr(step.svgNodeId)}" data-active="${index === 0 ? 'true' : 'false'}">
          <span class="tape-strip tape-strip--mini" aria-hidden="true"></span>
          <button type="button" class="walkthrough-trigger" data-walkthrough-trigger data-svg-target="${escapeAttr(step.svgNodeId)}"${index === 0 ? ' aria-current="step"' : ''}>
            <span class="step-badge tabular-nums" aria-hidden="true">${index + 1}</span>
            <span class="step-title">${escapeHtml(step.title)}</span>
          </button>
          <p>${escapeHtml(step.summary)}</p>
          <p class="step-artifact">${escapeHtml(step.artifact)}</p>
          <pre class="step-code" tabindex="0" aria-label="${escapeAttr(`${step.title} command example`)}"><code>${escapeHtml(step.code)}</code></pre>
          ${index < showcase.walkthroughSteps.length - 1 ? renderCurvedJourneyArrow(index % 2 === 0 ? 'right' : 'left') : ''}
        </li>`,
          )
          .join('\n        ')}
      </ol>

      <div class="scrapbook-diagram-sticky">
        ${renderPlayfulArchitectureSvg()}
      </div>
    </div>

    ${
      showcase.playfulProof?.length
        ? `<div class="playful-mini-proof" aria-label="${escapeAttr(showcase.playfulProofHeading || 'Quick proof points')}">
      <h3>${escapeHtml(showcase.playfulProofHeading || 'What stays simple after day one')}</h3>
      <ul class="playful-mini-proof-grid">
        ${showcase.playfulProof
          .map(
            (item, idx) => `<li class="mini-proof-card mini-proof-card--${idx % 2 === 0 ? 'a' : 'b'}">
          <span class="mini-proof-tag">${escapeHtml(item.tag)}</span>
          <strong>${escapeHtml(item.title)}</strong>
          <p>${escapeHtml(item.detail)}</p>
        </li>`,
          )
          .join('\n        ')}
      </ul>
    </div>`
        : ''
    }
  </div>
</section>`;
  }

  return `<section class="lp-section" id="showcase" aria-labelledby="showcase-heading">
  <div class="container">
    <div class="section-header">
      <h2 id="showcase-heading">${escapeHtml(showcase.heading)}</h2>
      <p class="section-lead">${escapeHtml(showcase.lead)}</p>
    </div>
    ${renderConsoleWidget(config, { includeModuleBuilder: true, idPrefix: 'showcase-demo' })}
    ${
      config.theme === 'precision' && config.architecture?.items?.length
        ? `<div class="precision-controls-strip" aria-label="Separate runtime controls">
      ${config.architecture.items
        .map(
          (item) => `<div class="precision-control-cell">
        <strong>${escapeHtml(item.title)}</strong>
        <span>${escapeHtml(item.spec)}</span>
      </div>`,
        )
        .join('\n      ')}
    </div>`
        : ''
    }
  </div>
</section>`;
}

/* -------------------------------------------------------------------------- */
/* COMPARISON — Editorial asymmetric story + interactive ledger               */
/* -------------------------------------------------------------------------- */

function renderComparisonSection(config) {
  const { comparison } = config;
  const isEditorial = config.theme === 'editorial';

  return `<section class="lp-section lp-section--muted" id="comparison" aria-labelledby="comparison-heading">
  <div class="container" data-compare-root>
    <div class="section-header">
      <h2 id="comparison-heading">${escapeHtml(comparison.heading)}</h2>
      <p class="section-lead">${escapeHtml(comparison.lead)}</p>
    </div>

    <div class="${isEditorial ? 'editorial-story-layout' : 'story-layout'}">
      <div class="story-block">
        <h3>${escapeHtml(comparison.storyTitle)}</h3>
        ${comparison.storyParagraphs.map((p, i) => `<p${i === 0 && isEditorial ? ' class="editorial-dropcap"' : ''}>${escapeHtml(p.text)}</p>`).join('\n        ')}
      </div>

      <div class="compare-column">
        <div class="compare-controls" role="group" aria-label="Comparison view">
          <button type="button" class="compare-btn" data-compare-view="both" aria-pressed="true">Side-by-side</button>
          <button type="button" class="compare-btn" data-compare-view="before" aria-pressed="false">Focus before</button>
          <button type="button" class="compare-btn" data-compare-view="after" aria-pressed="false">Focus after</button>
        </div>
        <div class="compare-wrap table-wrap" data-compare-wrap data-view="both">
          <table class="compare-table">
            <thead>
              <tr>
                <th scope="col">Area</th>
                <th scope="col" class="col-before">${escapeHtml(comparison.beforeLabel)}</th>
                <th scope="col" class="col-after">${escapeHtml(comparison.afterLabel)}</th>
              </tr>
            </thead>
            <tbody>
              ${comparison.rows
                .map(
                  (row) => `<tr>
                <th scope="row">${escapeHtml(row.area)}</th>
                <td class="col-before">${escapeHtml(row.before)}</td>
                <td class="col-after">${escapeHtml(row.after)}</td>
              </tr>`,
                )
                .join('\n              ')}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  </div>
</section>`;
}

/* -------------------------------------------------------------------------- */
/* ARCHITECTURE — NO repetitive card grids! Horizontal strips + diagram       */
/* -------------------------------------------------------------------------- */

function renderArchitectureSection(config) {
  const { architecture } = config;
  return `<section class="lp-section" id="architecture" aria-labelledby="architecture-heading">
  <div class="container">
    <div class="section-header">
      <h2 id="architecture-heading">${escapeHtml(architecture.heading)}</h2>
      <p class="section-lead">${escapeHtml(architecture.lead)}</p>
    </div>

    ${config.theme === 'editorial' ? renderEditorialBoundaryDiagram() : ''}

    <div class="boundary-rows">
      ${architecture.items
        .map(
          (item) => `<article class="boundary-row">
        <h3>${escapeHtml(item.title)}</h3>
        <p>${escapeHtml(item.summary)}</p>
        <p class="arch-spec">${escapeHtml(item.spec)}</p>
      </article>`,
        )
        .join('\n      ')}
    </div>

    <aside class="deferred-box" aria-labelledby="deferred-heading">
      <div>
        <h3 id="deferred-heading">${escapeHtml(architecture.deferredHeading)}</h3>
        <p>${escapeHtml(architecture.deferredSummary)}</p>
      </div>
      <ul class="deferred-list">
        ${architecture.deferredItems.map((item) => `<li>${escapeHtml(item)}</li>`).join('\n        ')}
      </ul>
    </aside>
  </div>
</section>`;
}

/* -------------------------------------------------------------------------- */
/* CONVERSION — Honest demo defaults, live POST & HTTPS checkout validation   */
/* -------------------------------------------------------------------------- */

function renderHiddenFields(hiddenFields) {
  if (!hiddenFields || typeof hiddenFields !== 'object') return '';
  return Object.entries(hiddenFields)
    .map(
      ([name, value]) =>
        `<input type="hidden" name="${escapeAttr(name)}" value="${escapeAttr(value)}">`,
    )
    .join('\n        ');
}

/**
 * Accessible single-select billing interval switch (WAI-ARIA radiogroup pattern).
 * CSP-safe: only markup, keyboard/pointer behavior lives in `src/landing.js`.
 */
function renderBillingIntervalToggle(intervals, activeIntervalId, groupId, groupLabel) {
  if (!Array.isArray(intervals) || intervals.length < 2) return '';
  const ids = intervals.map((option) => (isPlainRecord(option) ? option.id : undefined));
  const activeId = ids.includes(activeIntervalId) ? activeIntervalId : ids[0];
  const buttons = intervals
    .map((option) => {
      const id = escapeAttr(option?.id);
      const selected = option?.id === activeId;
      const badge =
        typeof option?.badge === 'string' && option.badge.trim()
          ? ` <span class="billing-toggle-badge">${escapeHtml(option.badge)}</span>`
          : '';
      return `<button type="button" role="radio" class="billing-toggle-btn" aria-checked="${selected ? 'true' : 'false'}" tabindex="${selected ? '0' : '-1'}" data-billing-interval="${id}">${escapeHtml(option?.label)}${badge}</button>`;
    })
    .join('\n          ');

  return `<div class="billing-toggle" role="radiogroup" aria-label="${escapeAttr(groupLabel)}" data-billing-toggle data-billing-group="${escapeAttr(groupId)}">
          ${buttons}
        </div>
        <p class="sr-only" role="status" aria-live="polite" data-billing-status></p>`;
}

function resolvePlanIntervalIds(plan, saleIntervals) {
  const configured = (Array.isArray(saleIntervals) ? saleIntervals : [])
    .map((option) => (isPlainRecord(option) ? option.id : undefined))
    .filter((id) => typeof id === 'string' && id.trim());
  const mapKeys = isPlainRecord(plan?.pricesByInterval) ? Object.keys(plan.pricesByInterval) : [];
  if (configured.length === 0 && mapKeys.length === 0) return [];
  const ids = [];
  for (const id of [...configured, ...mapKeys]) {
    if (typeof id === 'string' && !ids.includes(id)) {
      ids.push(id);
    }
  }
  return ids;
}

function renderPresetLabel(amount, currency, allowZero) {
  const formatted = formatCurrencyAmount(amount, currency);
  return allowZero && amount === 0 ? `${formatted} · Free` : formatted;
}

function renderWaitlistConversion(waitlist) {
  const isDemo = waitlist.demo !== false;
  const method = (waitlist.method || 'post').toLowerCase();
  const formAttrs = isDemo
    ? 'data-lp-form data-demo="true"'
    : `method="${escapeAttr(method)}" action="${escapeAttr(sanitizeHref(waitlist.action, '#'))}" data-lp-form data-demo="false"`;
  const submitBtn = isDemo
    ? `<button type="submit" class="btn btn-primary" disabled data-demo-submit>${escapeHtml(waitlist.submitLabel)}</button>`
    : `<button type="submit" class="btn btn-primary">${escapeHtml(waitlist.submitLabel)}</button>`;

  return `<div class="conversion-shell">
      <div class="section-header">
        <h2 id="conversion-heading">${escapeHtml(waitlist.heading)}</h2>
        <p class="section-lead">${escapeHtml(waitlist.lead)}</p>
      </div>
      ${
        isDemo
          ? `<div class="demo-banner" role="note">
        <span class="demo-badge">Demo mode</span>
        <span>${escapeHtml(waitlist.demoNotice)}</span>
      </div>`
          : ''
      }
      <form class="lp-form lp-form--inline" ${formAttrs}>
        ${isDemo ? '' : renderHiddenFields(waitlist.hiddenFields)}
        <div class="form-row-inline">
          <div class="field">
            <label for="waitlist-email">${escapeHtml(waitlist.emailLabel)}<span class="field-req" aria-hidden="true">*</span></label>
            <input id="waitlist-email" name="email" type="email" inputmode="email" autocomplete="email" required aria-required="true" placeholder="${escapeAttr(waitlist.emailPlaceholder)}" data-error-id="waitlist-email-error" aria-describedby="waitlist-email-error waitlist-trigger">
          </div>
          ${submitBtn}
        </div>
        <p id="waitlist-email-error" class="field-error" aria-live="polite"></p>
        <p id="waitlist-trigger" class="click-trigger">${escapeHtml(waitlist.clickTrigger)}</p>
        <p class="field-help">${escapeHtml(waitlist.privacyNote)}</p>
        ${isDemo ? '<noscript><p class="field-help">JavaScript is disabled. This demo form cannot submit or send data.</p></noscript>' : ''}
        <div class="form-status" role="status" aria-live="polite" data-form-status></div>
      </form>
    </div>`;
}

function renderLeadField(field, index) {
  const id = `lead-${safeId(field.name, `field-${index}`)}`;
  const errId = `${id}-error`;
  const helpId = field.helpText ? `${id}-help` : '';
  const describedBy = [errId, helpId].filter(Boolean).join(' ');
  const commonAttrs = {
    id,
    name: field.name,
    required: field.required ? true : undefined,
    'aria-required': field.required ? 'true' : undefined,
    'aria-describedby': describedBy,
    'data-error-id': errId,
  };

  let control = '';
  if (field.type === 'textarea') {
    control = `<textarea ${formatAttrs({ ...commonAttrs, placeholder: field.placeholder })}></textarea>`;
  } else if (field.type === 'select') {
    const optionsHtml = (field.options ?? [])
      .map(
        (opt) => `<option value="${escapeAttr(opt.value)}">${escapeHtml(opt.label)}</option>`,
      )
      .join('\n          ');
    control = `<select ${formatAttrs(commonAttrs)}>${optionsHtml}</select>`;
  } else {
    control = `<input ${formatAttrs({
      ...commonAttrs,
      type: field.type,
      placeholder: field.placeholder,
      autocomplete: field.autocomplete,
      inputmode: field.inputmode,
    })}>`;
  }

  return `<div class="field">
          <label for="${id}">${escapeHtml(field.label)}${field.required ? '<span class="field-req" aria-hidden="true">*</span>' : ''}</label>
          ${control}
          ${field.helpText ? `<p id="${helpId}" class="field-help">${escapeHtml(field.helpText)}</p>` : ''}
          <p id="${errId}" class="field-error" aria-live="polite"></p>
        </div>`;
}

function renderLeadConversion(lead) {
  const isDemo = lead.demo !== false;
  const method = (lead.method || 'post').toLowerCase();
  const formAttrs = isDemo
    ? 'data-lp-form data-demo="true"'
    : `method="${escapeAttr(method)}" action="${escapeAttr(sanitizeHref(lead.action, '#'))}" data-lp-form data-demo="false"`;
  const submitBtn = isDemo
    ? `<button type="submit" class="btn btn-primary" disabled data-demo-submit>${escapeHtml(lead.submitLabel)}</button>`
    : `<button type="submit" class="btn btn-primary">${escapeHtml(lead.submitLabel)}</button>`;

  return `<div class="conversion-shell">
      <div class="section-header">
        <h2 id="conversion-heading">${escapeHtml(lead.heading)}</h2>
        <p class="section-lead">${escapeHtml(lead.lead)}</p>
      </div>
      ${
        isDemo
          ? `<div class="demo-banner" role="note">
        <span class="demo-badge">Demo mode</span>
        <span>${escapeHtml(lead.demoNotice)}</span>
      </div>`
          : ''
      }
      <form class="lp-form" ${formAttrs}>
        ${isDemo ? '' : renderHiddenFields(lead.hiddenFields)}
        ${lead.fields.map((field, i) => renderLeadField(field, i)).join('\n        ')}
        <div>
          ${submitBtn}
        </div>
        <p class="click-trigger">${escapeHtml(lead.clickTrigger)}</p>
        <p class="field-help">${escapeHtml(lead.privacyNote)}</p>
        ${isDemo ? '<noscript><p class="field-help">JavaScript is disabled. This demo form cannot submit or send data.</p></noscript>' : ''}
        <div class="form-status" role="status" aria-live="polite" data-form-status></div>
      </form>
    </div>`;
}

function renderSaleConversion(sale) {
  const isDemo = sale.demo !== false;
  const intervals = Array.isArray(sale.pricingIntervals) ? sale.pricingIntervals : [];
  const activeInterval = resolveActiveInterval(intervals, sale.defaultInterval);
  const billingToggle = renderBillingIntervalToggle(
    intervals,
    activeInterval,
    'sale-billing',
    'Billing interval',
  );
  const hasDetails =
    (Array.isArray(sale.audienceItems) && sale.audienceItems.length > 0) ||
    (Array.isArray(sale.deliverables) && sale.deliverables.length > 0) ||
    (Array.isArray(sale.formatSpecs) && sale.formatSpecs.length > 0);

  const sampleCta =
    sale.sampleLabel && sale.sampleHref
      ? `<a class="btn btn-secondary offer-sample-link" href="${escapeAttr(sanitizeHref(sale.sampleHref, '#proof'))}">${escapeHtml(sale.sampleLabel)}</a>`
      : '';

  const offerDetailsHtml = hasDetails
    ? `<div class="offer-breakdown">
        ${
          sale.deliverables?.length
            ? `<div class="offer-col">
          <h3>${escapeHtml(sale.deliverablesHeading || 'What you receive')}</h3>
          <ul class="offer-list">
            ${sale.deliverables.map((item) => `<li>${escapeHtml(item)}</li>`).join('\n            ')}
          </ul>
        </div>`
            : ''
        }
        ${
          sale.audienceItems?.length
            ? `<div class="offer-col">
          <h3>${escapeHtml(sale.audienceHeading || 'Who it is for')}</h3>
          <ul class="offer-list">
            ${sale.audienceItems.map((item) => `<li>${escapeHtml(item)}</li>`).join('\n            ')}
          </ul>
        </div>`
            : ''
        }
        ${
          sale.formatSpecs?.length
            ? `<div class="offer-col offer-col--specs">
          <h3>${escapeHtml(sale.formatHeading || 'Format & delivery')}</h3>
          <dl class="offer-specs">
            ${sale.formatSpecs
              .map(
                (spec) => `<div>
              <dt>${escapeHtml(spec.label)}</dt>
              <dd>${escapeHtml(spec.value)}</dd>
            </div>`,
              )
              .join('\n            ')}
          </dl>
        </div>`
            : ''
        }
      </div>`
    : '';

  return `<div class="conversion-shell conversion-shell--sale">
      <div class="sale-top-row">
        <div class="section-header">
          ${sale.offerKindLabel ? `<p class="offer-kind">${escapeHtml(sale.offerKindLabel)}</p>` : ''}
          <h2 id="conversion-heading">${escapeHtml(sale.heading)}</h2>
          <p class="section-lead">${escapeHtml(sale.lead)}</p>
        </div>
        ${sampleCta}
      </div>
      ${
        isDemo
          ? `<div class="demo-banner" role="note">
        <span class="demo-badge">Demo pricing</span>
        <span>${escapeHtml(sale.demoNotice)}</span>
      </div>`
          : ''
      }
      ${offerDetailsHtml}
      ${billingToggle}
      <div class="plans-grid">
        ${sale.plans
          .map((plan) => {
            const intervalIds = resolvePlanIntervalIds(plan, intervals);
            const planActiveInterval = intervalIds.includes(activeInterval)
              ? activeInterval
              : (intervalIds[0] ?? null);

            const entryFor = (intervalId) =>
              isPlainRecord(plan.pricesByInterval?.[intervalId])
                ? plan.pricesByInterval[intervalId]
                : {};
            const effectiveCheckoutUrl = (intervalId) => {
              const candidate =
                String(entryFor(intervalId).checkoutUrl ?? '').trim() ||
                String(plan.checkoutUrl ?? '').trim();
              return isHttpsUrl(candidate) ? candidate : '';
            };

            const liveUrl =
              !isDemo && intervalIds.length > 0
                ? effectiveCheckoutUrl(planActiveInterval)
                : !isDemo && isHttpsUrl(plan.checkoutUrl)
                  ? plan.checkoutUrl
                  : '';

            // Demo mode must never serialize a live checkout URL into any attribute.
            const checkoutAttrs =
              !isDemo && intervalIds.length > 0
                ? intervalIds
                    .map((intervalId) => {
                      const url = effectiveCheckoutUrl(intervalId);
                      return url
                        ? ` data-checkout-${escapeAttr(intervalId)}="${escapeAttr(sanitizeHref(url, '#demo-checkout-status'))}"`
                        : '';
                    })
                    .join('')
                : '';

            const ctaClass = `btn ${plan.recommended ? 'btn-primary' : 'btn-secondary'}`;
            const cta = liveUrl
              ? `<a class="${ctaClass}" href="${escapeAttr(sanitizeHref(liveUrl, '#demo-checkout-status'))}" rel="noopener noreferrer" data-plan-cta>${escapeHtml(plan.ctaLabel)}</a>`
              : `<a class="${ctaClass}" href="#demo-checkout-status" data-demo-checkout data-plan-cta data-plan-name="${escapeAttr(plan.name)}" data-status-id="demo-checkout-status">${escapeHtml(plan.ctaLabel)}</a>`;

            const priceNodes = intervalIds.map((intervalId) => {
              const entry = entryFor(intervalId);
              const active = intervalId === planActiveInterval;
              const cycle =
                typeof entry.billingCycle === 'string' && entry.billingCycle.trim()
                  ? entry.billingCycle
                  : plan.billingCycle;
              return {
                price: `<span class="plan-price tabular-nums" data-price-${escapeAttr(intervalId)}${active ? '' : ' hidden'}>${escapeHtml(entry.priceDisplay ?? plan.priceDisplay)}</span>`,
                cycle: `<span class="plan-cycle" data-cycle-${escapeAttr(intervalId)}${active ? '' : ' hidden'}>${escapeHtml(cycle ?? '')}</span>`,
              };
            });

            const priceMarkup =
              priceNodes.length > 0
                ? priceNodes.map((node) => node.price).join('\n            ')
                + '\n            '
                + priceNodes.map((node) => node.cycle).join('\n            ')
                : `<span class="plan-price tabular-nums">${escapeHtml(plan.priceDisplay)}</span>
            <span class="plan-cycle">${escapeHtml(plan.billingCycle)}</span>`;

            const hasIntervalNotes = intervalIds.some((intervalId) => {
              const note = entryFor(intervalId).note;
              return typeof note === 'string' && note.trim().length > 0;
            });
            const noteMarkup = hasIntervalNotes
              ? intervalIds
                  .map((intervalId) => {
                    const note = entryFor(intervalId).note;
                    const text = typeof note === 'string' ? note.trim() : '';
                    const active = intervalId === planActiveInterval;
                    return `<p class="field-help plan-note" data-note-${escapeAttr(intervalId)}${active ? '' : ' hidden'}>${escapeHtml(text)}</p>`;
                  })
                  .join('\n            ')
              : plan.note
                ? `<p class="field-help plan-note" data-plan-note>${escapeHtml(plan.note)}</p>`
                : '';

            return `<article class="plan-card${plan.recommended ? ' plan-card--recommended' : ''}" data-plan-card data-plan-id="${escapeAttr(plan.id)}"${checkoutAttrs}>
          <div class="plan-head">
            <h3>${escapeHtml(plan.name)}</h3>
            <p class="field-help">${escapeHtml(plan.summary)}</p>
          </div>
          <div class="plan-price-wrap"${priceNodes.length > 0 ? ' data-plan-price' : ''}>
            ${priceMarkup}
          </div>
          <ul class="plan-features">
            ${plan.features.map((f) => `<li>${escapeHtml(f)}</li>`).join('\n            ')}
          </ul>
          <div class="plan-foot">
            ${cta}
            ${noteMarkup}
          </div>
        </article>`;
          })
          .join('\n        ')}
      </div>
      <div id="demo-checkout-status" class="form-status" role="status" aria-live="polite"></div>
      ${isDemo ? '<noscript><p class="form-status form-status--demo">Demo pricing preview: checkout is disabled until live https:// checkout URLs are configured.</p></noscript>' : ''}
      <div class="sale-notes">
        <p>${escapeHtml(sale.transparencyNote)}</p>
        <p>${escapeHtml(sale.providerNote)}</p>
        <p>${escapeHtml(sale.refundPolicy)}</p>
      </div>
    </div>`;
}

function renderPwywConversion(pwyw) {
  const isDemo = pwyw.demo !== false;
  const method = String(pwyw.method || 'post').toLowerCase();
  const currency = String(pwyw.currency || 'USD').trim().toUpperCase() || 'USD';
  const allowZero = pwyw.allowZero === true;
  const minAmount = Number.isFinite(pwyw.minAmount) && pwyw.minAmount >= 0 ? pwyw.minAmount : 0;
  const suggested = Number.isFinite(pwyw.suggestedAmount) ? pwyw.suggestedAmount : minAmount;

  const intervalOptions = Array.isArray(pwyw.pricingIntervals) ? pwyw.pricingIntervals : [];
  const intervalIds = intervalOptions
    .map((option) => (isPlainRecord(option) ? option.id : undefined))
    .filter((id) => typeof id === 'string' && id.trim());
  const hasIntervalToggle = intervalIds.length > 1;
  const presetsByInterval = isPlainRecord(pwyw.presetsByInterval) ? pwyw.presetsByInterval : null;
  const activeInterval =
    resolveActiveInterval(intervalOptions, pwyw.defaultInterval) ??
    (presetsByInterval ? (Object.keys(presetsByInterval)[0] ?? null) : null);

  const billingToggle = renderBillingIntervalToggle(
    intervalOptions,
    activeInterval,
    'pwyw-billing',
    'Billing interval',
  );

  const finitePresets = (list) =>
    (Array.isArray(list) ? list : []).filter(
      (value) => typeof value === 'number' && Number.isFinite(value) && value >= 0,
    );
  const intervalLabels = new Map(
    intervalOptions
      .filter((option) => isPlainRecord(option) && typeof option.id === 'string')
      .map((option) => [
        option.id,
        typeof option.label === 'string' && option.label.trim() ? option.label.trim() : option.id,
      ]),
  );
  const basePresets = finitePresets(pwyw.presets);
  const presetGroups =
    hasIntervalToggle
      ? intervalIds.map((intervalId) => ({
          id: intervalId,
          label: intervalLabels.get(intervalId) ?? intervalId,
          presets:
            presetsByInterval && Array.isArray(presetsByInterval[intervalId])
              ? finitePresets(presetsByInterval[intervalId])
              : basePresets,
        }))
      : [
          {
            id: '',
            label: '',
            presets:
              activeInterval && presetsByInterval && Array.isArray(presetsByInterval[activeInterval])
                ? finitePresets(presetsByInterval[activeInterval])
                : basePresets,
          },
        ];

  const presetsMarkup = presetGroups
    .map((group, index) => {
      const buttons = group.presets
        .map(
          (amount) =>
            `<button type="button" class="pwyw-preset-btn tabular-nums" data-pwyw-preset data-amount="${escapeAttr(String(amount))}" aria-pressed="${amount === suggested ? 'true' : 'false'}">${escapeHtml(renderPresetLabel(amount, currency, allowZero))}</button>`,
        )
        .join('\n            ');
      if (presetGroups.length === 1) return buttons;
      const active =
        group.id === activeInterval || (index === 0 && !intervalIds.includes(activeInterval));
      return `<span class="pwyw-preset-group" role="group" aria-label="${escapeAttr(`Suggested amounts (${group.label})`)}" data-pwyw-preset-group="${escapeAttr(group.id)}"${active ? '' : ' hidden'}>
            ${buttons}
          </span>`;
    })
    .join('\n          ');

  const presetsJsonAttr = presetsByInterval
    ? ` data-presets-by-interval="${escapeAttr(JSON.stringify(presetsByInterval))}"`
    : '';
  const minLabel = formatCurrencyAmount(minAmount, currency);
  const amountHelp = !allowZero
    ? `Enter an amount of at least ${minLabel}.`
    : minAmount > 0
      ? `Enter ${formatCurrencyAmount(0, currency)} for the free option, or any amount from ${minLabel} up.`
      : `Enter ${formatCurrencyAmount(0, currency)} for the free option, or any amount you choose.`;

  const demoAttrs = isDemo ? 'data-lp-form data-lp-pwyw data-demo="true"' : '';
  const liveAttrs = isDemo
    ? ''
    : `method="${escapeAttr(method)}" action="${escapeAttr(sanitizeHref(pwyw.action, '#'))}" data-lp-form data-lp-pwyw data-demo="false"`;
  const formAttrs = isDemo ? demoAttrs : liveAttrs;

  const liveHiddenFields = isDemo
    ? ''
    : `${renderHiddenFields(pwyw.hiddenFields)}
        <input type="hidden" name="currency" value="${escapeAttr(currency)}">
        ${
          hasIntervalToggle && activeInterval
            ? `<input type="hidden" name="billing_interval" value="${escapeAttr(activeInterval)}" data-pwyw-interval-input>`
            : ''
        }`;

  const initialCtaLabel = allowZero && suggested === 0 ? pwyw.freeCtaLabel : pwyw.ctaLabel;
  const submitButton = `<button type="submit" class="btn btn-primary" ${isDemo ? 'disabled data-demo-submit' : ''} data-pwyw-submit data-cta-label="${escapeAttr(pwyw.ctaLabel)}" data-free-cta-label="${escapeAttr(pwyw.freeCtaLabel)}" data-success-message="${escapeAttr(pwyw.successMessage)}">${escapeHtml(initialCtaLabel)}</button>`;

  const consentField = pwyw.consentLabel
    ? `<div class="field field--checkbox">
            <input id="pwyw-consent" name="marketing_consent" type="checkbox" value="true">
            <label for="pwyw-consent">${escapeHtml(pwyw.consentLabel)}</label>
          </div>`
    : '';

  return `<div class="conversion-shell conversion-shell--pwyw">
      <div class="section-header">
        <h2 id="conversion-heading">${escapeHtml(pwyw.heading)}</h2>
        <p class="section-lead">${escapeHtml(pwyw.lead)}</p>
      </div>
      ${
        isDemo
          ? `<div class="demo-banner" role="note">
        <span class="demo-badge">Demo PWYW</span>
        <span>${escapeHtml(pwyw.demoNotice)}</span>
      </div>`
          : ''
      }
      ${billingToggle}
      <form class="lp-form lp-form--pwyw" ${formAttrs}>
        ${liveHiddenFields}
        <div class="pwyw-card">
          <div class="pwyw-presets" role="group" aria-label="Suggested amounts" data-pwyw-presets${presetsJsonAttr}>
          ${presetsMarkup}
          </div>
          <div class="field">
            <label for="pwyw-amount">Choose an amount<span class="field-req" aria-hidden="true">*</span></label>
            <input id="pwyw-amount" name="amount" type="number" inputmode="decimal" step="any" min="${escapeAttr(String(allowZero ? 0 : minAmount))}" required aria-required="true" value="${escapeAttr(String(suggested))}" data-pwyw-amount data-min-amount="${escapeAttr(String(minAmount))}" data-allow-zero="${allowZero ? 'true' : 'false'}" data-currency="${escapeAttr(currency)}" data-error-id="pwyw-amount-error" aria-describedby="pwyw-amount-error pwyw-amount-help">
            <p id="pwyw-amount-help" class="field-help">${escapeHtml(amountHelp)}</p>
            <p id="pwyw-amount-error" class="field-error" aria-live="polite"></p>
          </div>
          <div class="field">
            <label for="pwyw-email">${escapeHtml(pwyw.emailLabel)}<span class="field-req" aria-hidden="true">*</span></label>
            <input id="pwyw-email" name="email" type="email" inputmode="email" autocomplete="email" required aria-required="true" placeholder="${escapeAttr(pwyw.emailPlaceholder ?? '')}" data-error-id="pwyw-email-error" aria-describedby="pwyw-email-error pwyw-email-help">
            <p id="pwyw-email-help" class="field-help">Used only to deliver the download link and receipt.</p>
            <p id="pwyw-email-error" class="field-error" aria-live="polite"></p>
          </div>
          ${consentField}
          <div class="pwyw-actions">
            ${submitButton}
          </div>
        </div>
        <p class="field-help">${escapeHtml(pwyw.privacyNote ?? '')}</p>
        ${isDemo ? '<noscript><p class="field-help">JavaScript is disabled. This demo form cannot submit or send data.</p></noscript>' : ''}
        <div class="form-status" role="status" aria-live="polite" data-form-status></div>
      </form>
    </div>`;
}

function renderConversionSection(config) {
  let inner = '';
  if (config.mode === 'waitlist') inner = renderWaitlistConversion(config.conversion.waitlist);
  else if (config.mode === 'lead') inner = renderLeadConversion(config.conversion.lead);
  else if (config.mode === 'pwyw') inner = renderPwywConversion(config.conversion.pwyw);
  else inner = renderSaleConversion(config.conversion.sale);

  return `<section class="lp-section lp-section--muted" id="conversion" aria-labelledby="conversion-heading">
  <div class="container">
    ${inner}
  </div>
</section>`;
}

function renderFaqSection(config) {
  const { faq } = config;
  return `<section class="lp-section" id="faq" aria-labelledby="faq-heading">
  <div class="container faq-layout">
    <div class="section-header">
      <h2 id="faq-heading">${escapeHtml(faq.heading)}</h2>
      <p class="section-lead">${escapeHtml(faq.lead)}</p>
    </div>
    <div class="faq-list">
      ${faq.items
        .map(
          (item) => `<details class="faq-item">
        <summary>${escapeHtml(item.question)}</summary>
        <div class="faq-answer">
          <p>${escapeHtml(item.answer)}</p>
        </div>
      </details>`,
        )
        .join('\n      ')}
    </div>
  </div>
</section>`;
}

const SECTION_RENDERERS = {
  hero: renderHeroSection,
  proof: renderProofSection,
  showcase: renderShowcaseSection,
  comparison: renderComparisonSection,
  architecture: renderArchitectureSection,
  conversion: renderConversionSection,
  faq: renderFaqSection,
};

function buildAnalyticsHtmlAttrs(analytics) {
  if (!analytics || typeof analytics !== 'object') return '';
  const provider = normalizeAnalyticsProvider(analytics.provider) ?? 'none';
  const attrs = {};
  if (provider !== 'none') {
    attrs['data-analytics-provider'] = provider;
    if (analytics.scriptUrl) attrs['data-analytics-script-url'] = analytics.scriptUrl;
    if (analytics.siteId) attrs['data-analytics-site-id'] = analytics.siteId;
    if (analytics.apiHost) attrs['data-analytics-api-host'] = analytics.apiHost;
    if (analytics.policyVersion) attrs['data-analytics-policy-version'] = analytics.policyVersion;
  }
  if (analytics.configEndpoint) {
    attrs['data-analytics-config-endpoint'] = analytics.configEndpoint;
  }
  const formatted = formatAttrs(attrs);
  return formatted ? ` ${formatted}` : '';
}

function buildStructuredData(config) {
  const ld = {
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: config.brand.name,
    description: config.seo.description,
    applicationCategory: config.seo.applicationCategory || 'DeveloperApplication',
    operatingSystem: config.seo.operatingSystem || 'Cross-platform',
  };
  if (config.seo.canonicalUrl) ld.url = config.seo.canonicalUrl;
  if (config.seo.license) ld.license = config.seo.license;
  return ld;
}

/**
 * Render a full standalone HTML5 landing page document.
 * @param {import('../types.d.ts').LandingConfig} rawConfig
 * @param {{ assetBase?: string, noindex?: boolean }} [options]
 */
export function renderPage(rawConfig, options = {}) {
  const config = validateConfig(rawConfig);
  const assetBase = normalizeAssetBase(options.assetBase ?? './');
  const rootSchemeClass =
    config.defaultScheme === 'dark' ? ' class="dark"' : config.defaultScheme === 'light' ? ' class="light"' : '';
  const logoMark = config.brand.logoMarkText || config.brand.name.trim().charAt(0).toUpperCase() || 'K';

  const activeSections = resolveSections(config);
  const activeSectionSet = new Set(activeSections);
  const navLinks = filterActiveLinks(config.nav, activeSectionSet);
  const footerLinks = filterActiveLinks(config.footerLinks, activeSectionSet);

  const renderedSections = activeSections
    .map((id) => SECTION_RENDERERS[id](config, { assetBase }))
    .join('\n\n');

  const metaTags = [
    `<meta name="description" content="${escapeAttr(config.seo.description)}">`,
    `<meta property="og:title" content="${escapeAttr(config.seo.title)}">`,
    `<meta property="og:description" content="${escapeAttr(config.seo.description)}">`,
    '<meta property="og:type" content="website">',
    `<meta name="twitter:card" content="${escapeAttr(config.seo.twitterCard || 'summary')}">`,
    `<meta name="twitter:title" content="${escapeAttr(config.seo.title)}">`,
    `<meta name="twitter:description" content="${escapeAttr(config.seo.description)}">`,
  ];

  if (options.noindex) {
    metaTags.push('<meta name="robots" content="noindex, nofollow">');
  }
  if (config.seo.canonicalUrl) {
    metaTags.push(`<link rel="canonical" href="${escapeAttr(config.seo.canonicalUrl)}">`);
    metaTags.push(`<meta property="og:url" content="${escapeAttr(config.seo.canonicalUrl)}">`);
  }
  if (config.seo.ogImage) {
    metaTags.push(`<meta property="og:image" content="${escapeAttr(config.seo.ogImage)}">`);
  }

  const themeColorMeta = renderThemeColorMeta(config.theme, config.defaultScheme);
  const analyticsAttrs = buildAnalyticsHtmlAttrs(config.analytics);

  return `<!doctype html>
<html lang="${escapeAttr(config.seo.lang)}" data-lp-theme="${escapeAttr(config.theme)}" data-lp-mode="${escapeAttr(config.mode)}" data-default-scheme="${escapeAttr(config.defaultScheme)}"${rootSchemeClass}${analyticsAttrs}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  ${themeColorMeta}
  <title>${escapeHtml(config.seo.title)}</title>
  ${metaTags.join('\n  ')}
  <link rel="icon" type="image/svg+xml" href="${escapeAttr(`${assetBase}assets/favicon.svg`)}">
  <script src="${escapeAttr(`${assetBase}assets/theme-init.js`)}"></script>
  <link rel="stylesheet" href="${escapeAttr(`${assetBase}assets/theme.css`)}">
  <link rel="stylesheet" href="${escapeAttr(`${assetBase}assets/landing.css`)}">
  <script type="application/ld+json">${safeJsonForScript(buildStructuredData(config))}</script>
</head>
<body>
  <a class="skip-link" href="#main">Skip to content</a>

  <header class="site-header">
    <div class="container header-inner">
      <a class="brand" href="${escapeAttr(sanitizeHref(config.brand.homeHref, '#top'))}">
        <span class="brand-mark" aria-hidden="true">${escapeHtml(logoMark)}</span>
        <span>${escapeHtml(config.brand.name)}</span>
      </a>
      <nav class="site-nav" aria-label="Primary navigation">
        ${navLinks
          .map(
            (link) =>
              `<a href="${escapeAttr(sanitizeHref(link.href, '#'))}">${escapeHtml(link.label)}</a>`,
          )
          .join('\n        ')}
      </nav>
      <div class="header-actions">
        <button type="button" class="btn btn-ghost theme-toggle" data-scheme-toggle aria-label="Toggle color scheme" aria-pressed="false">
          <svg class="theme-toggle-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="4"></circle>
            <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"></path>
          </svg>
          <span data-scheme-label>Dark</span>
        </button>
        <a class="btn btn-primary header-cta" href="#conversion">${escapeHtml(resolveHeaderCtaLabel(config.mode, config.headerCtaLabel))}</a>
      </div>
    </div>
  </header>

  <main id="main">
${renderedSections}
  </main>

  <footer class="site-footer">
    <div class="container footer-inner">
      <div class="footer-brand">
        <strong>${escapeHtml(config.brand.name)}</strong>
        <p>${escapeHtml(config.brand.tagline)}</p>
        <p class="footer-legal">${escapeHtml(config.brand.legalNote)}</p>
      </div>
      <ul class="footer-links" aria-label="Footer navigation">
        ${footerLinks
          .map(
            (link) =>
              `<li><a href="${escapeAttr(sanitizeHref(link.href, '#'))}">${escapeHtml(link.label)}</a></li>`,
          )
          .join('\n        ')}
      </ul>
    </div>
    <div class="container footer-wordmark" aria-hidden="true">${escapeHtml(config.brand.name)}</div>
  </footer>

  <script src="${escapeAttr(`${assetBase}assets/landing.js`)}" defer></script>
</body>
</html>
`;
}
