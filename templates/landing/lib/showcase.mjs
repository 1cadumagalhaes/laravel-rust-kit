/**
 * Renders the noindex 3x4 showcase switcher (3 themes x 4 conversion modes).
 * Only emitted when build.mjs is invoked with explicit --showcase.
 * Includes desktop / mobile-375 viewport toggle and scheme preview toggle.
 * Strict CSP (`script-src 'self'`): uses external showcase.js and showcase.css.
 */

import { escapeAttr, escapeHtml } from './html.mjs';
import { normalizeAssetBase, VALID_MODES, VALID_THEMES } from './validate.mjs';

export function renderShowcaseIndex({ defaultTheme = 'precision', defaultMode = 'waitlist', assetBase = '../' } = {}) {
  const base = normalizeAssetBase(assetBase);
  const initialSrc = `variants/${defaultTheme}-${defaultMode}.html`;

  return `<!doctype html>
<html lang="en" data-lp-theme="precision" data-default-scheme="system">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="robots" content="noindex, nofollow">
  <title>Landing Page Showcase (3×4 Matrix · noindex)</title>
  <meta name="description" content="Internal preview switcher for 3 landing page themes and 4 conversion modes. Excluded from default production builds.">
  <link rel="icon" type="image/svg+xml" href="${escapeAttr(`${base}assets/favicon.svg`)}">
  <script src="${escapeAttr(`${base}assets/theme-init.js`)}"></script>
  <link rel="stylesheet" href="${escapeAttr(`${base}assets/theme.css`)}">
  <link rel="stylesheet" href="${escapeAttr(`${base}assets/showcase.css`)}">
</head>
<body class="showcase-body">
  <header class="showcase-bar">
    <div class="showcase-bar-inner">
      <div class="showcase-title-group">
        <h1>Landing Showcase</h1>
        <p class="showcase-meta">noindex, nofollow · 3 themes × 4 modes</p>
      </div>

      <div class="showcase-controls" role="group" aria-label="Variant controls">
        <div class="control-group" role="group" aria-label="Theme">
          <span class="control-label">Theme</span>
          ${VALID_THEMES.map(
            (theme) =>
              `<button type="button" class="sw-btn" data-select-theme="${escapeAttr(theme)}" aria-pressed="${theme === defaultTheme ? 'true' : 'false'}">${escapeHtml(theme)}</button>`,
          ).join('\n          ')}
        </div>

        <div class="control-group" role="group" aria-label="Mode">
          <span class="control-label">Mode</span>
          ${VALID_MODES.map(
            (mode) =>
              `<button type="button" class="sw-btn" data-select-mode="${escapeAttr(mode)}" aria-pressed="${mode === defaultMode ? 'true' : 'false'}">${escapeHtml(mode)}</button>`,
          ).join('\n          ')}
        </div>

        <div class="control-group" role="group" aria-label="Viewport width">
          <button type="button" class="sw-btn" data-viewport="desktop" aria-pressed="true">Desktop</button>
          <button type="button" class="sw-btn" data-viewport="mobile" aria-pressed="false">375px</button>
        </div>

        <div class="control-group">
          <button type="button" class="sw-btn" data-preview-scheme aria-pressed="false">Dark preview</button>
          <a class="sw-link" data-open-direct href="${escapeAttr(initialSrc)}">Open variant</a>
        </div>
      </div>
    </div>

    <div class="showcase-matrix-links" aria-label="All 12 variants direct links">
      ${VALID_THEMES.flatMap((theme) =>
        VALID_MODES.map(
          (mode) =>
            `<a class="matrix-pill" href="variants/${escapeAttr(`${theme}-${mode}.html`)}" data-matrix-link data-theme="${escapeAttr(theme)}" data-mode="${escapeAttr(mode)}">${escapeHtml(`${theme} · ${mode}`)}</a>`,
        ),
      ).join('\n      ')}
    </div>
    <!-- ORIGINALS_GALLERY_SLOT -->
  </header>

  <main class="showcase-stage" data-viewport-stage="desktop">
    <p class="sr-only" role="status" aria-live="polite" data-showcase-status></p>
    <div class="showcase-frame-wrap">
      <iframe
        title="Selected landing page variant preview"
        class="showcase-frame"
        data-preview-frame
        src="${escapeAttr(initialSrc)}"
        data-current-theme="${escapeAttr(defaultTheme)}"
        data-current-mode="${escapeAttr(defaultMode)}"
      ></iframe>
    </div>
  </main>

  <script src="${escapeAttr(`${base}assets/showcase.js`)}" defer></script>
</body>
</html>
`;
}
