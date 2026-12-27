import test from 'node:test';
import assert from 'node:assert/strict';
import { cp, mkdir, mkdtemp, readFile, readdir, rm, stat, symlink, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import vm from 'node:vm';

import { buildLanding, DEFAULT_CONFIG, renderPage, validateConfig } from './build.mjs';
import { sanitizeHref } from './lib/html.mjs';
import { VALID_MODES, VALID_THEMES } from './lib/validate.mjs';

const execFileAsync = promisify(execFile);
const MODULE_DIR = path.dirname(fileURLToPath(import.meta.url));
const BUILD_SCRIPT = path.join(MODULE_DIR, 'build.mjs');

const CANONICAL_SHELL_VARS = [
  '--radius',
  '--background',
  '--foreground',
  '--card',
  '--card-foreground',
  '--popover',
  '--popover-foreground',
  '--primary',
  '--primary-foreground',
  '--secondary',
  '--secondary-foreground',
  '--muted',
  '--muted-foreground',
  '--accent',
  '--accent-foreground',
  '--destructive',
  '--destructive-foreground',
  '--success',
  '--success-foreground',
  '--warning',
  '--warning-foreground',
  '--info',
  '--info-foreground',
  '--sidebar',
  '--sidebar-foreground',
  '--sidebar-border',
  '--sidebar-accent',
  '--sidebar-accent-foreground',
  '--surface-subtle',
  '--border',
  '--input',
  '--ring',
  '--overlay',
  '--font-sans',
  '--font-serif',
];

async function withTempDir(fn) {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'lrk-landing-test-'));
  try {
    return await fn(dir);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

function createVmElement(tag, attrs = {}, props = {}) {
  const attrMap = new Map(Object.entries(attrs));
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    attrs: attrMap,
    listeners,
    className: '',
    textContent: props.textContent ?? '',
    focused: false,
    noValidate: false,
    hidden: Boolean(props.hidden),
    disabled: Boolean(props.disabled),
    value: props.value ?? '',
    type: attrs.type ?? props.type ?? '',
    style: {},
    classList: {
      contains: () => false,
      toggle: () => {},
    },
    getAttribute: (name) => (attrMap.has(name) ? attrMap.get(name) : null),
    setAttribute: (name, val) => attrMap.set(name, String(val)),
    removeAttribute: (name) => attrMap.delete(name),
    hasAttribute: (name) => attrMap.has(name),
    addEventListener: (ev, fn) => {
      if (!listeners.has(ev)) listeners.set(ev, []);
      listeners.get(ev).push(fn);
    },
    dispatch: (ev, eventObj = {}) => {
      let defaultPrevented = false;
      const evt = {
        ...eventObj,
        preventDefault: () => {
          defaultPrevented = true;
        },
        get defaultPrevented() {
          return defaultPrevented;
        },
      };
      for (const fn of listeners.get(ev) || []) fn(evt);
      return evt;
    },
    focus() {
      el.focused = true;
    },
    querySelector: (sel) => (props.querySelector ? props.querySelector(sel) : null),
    querySelectorAll: (sel) => (props.querySelectorAll ? props.querySelectorAll(sel) : []),
  };
  return el;
}

function assertStrictCspAndNoExternalAssets(html, label) {
  // No executable inline <script> blocks (allow application/ld+json non-executable data)
  const scriptRegex = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
  let match;
  while ((match = scriptRegex.exec(html)) !== null) {
    const attrs = match[1];
    const body = match[2].trim();
    const isJsonLd = /type=["']application\/ld\+json["']/i.test(attrs);
    const hasSrc = /\bsrc=/i.test(attrs);
    if (!isJsonLd) {
      assert.ok(hasSrc, `${label}: inline executable <script> found (violates script-src 'self')`);
      assert.equal(body, '', `${label}: <script src> must have empty body`);
    } else {
      const parsed = JSON.parse(body);
      assert.equal(parsed['@type'], 'SoftwareApplication', `${label}: JSON-LD type`);
      assert.equal(parsed.aggregateRating, undefined, `${label}: must not invent aggregateRating`);
      assert.equal(parsed.review, undefined, `${label}: must not invent reviews`);
    }
  }

  // No inline event handlers (onclick, onsubmit, onload, etc.)
  assert.doesNotMatch(html, /\son[a-z]+\s*=/i, `${label}: inline event handler found`);

  // No external CDN stylesheet/script/image requests
  assert.doesNotMatch(
    html,
    /<link[^>]+rel=["']stylesheet["'][^>]+href=["']https?:\/\//i,
    `${label}: external stylesheet CDN forbidden`,
  );
  assert.doesNotMatch(
    html,
    /<script[^>]+src=["']https?:\/\//i,
    `${label}: external script CDN forbidden`,
  );
  assert.doesNotMatch(
    html,
    /<img[^>]+src=["']https?:\/\//i,
    `${label}: external image URL forbidden`,
  );
}

function assertSemanticAndA11yHtml(html, label) {
  assert.match(html, /^<!doctype html>/i, `${label}: missing doctype`);
  assert.match(html, /class="skip-link"\s+href="#main"/, `${label}: missing skip link`);
  assert.equal((html.match(/<main\b/gi) || []).length, 1, `${label}: expected exactly one <main>`);
  assert.equal((html.match(/<header\b/gi) || []).length, 1, `${label}: expected exactly one <header>`);
  assert.equal((html.match(/<footer\b/gi) || []).length, 1, `${label}: expected exactly one <footer>`);
  assert.equal((html.match(/<h1\b/gi) || []).length, 1, `${label}: expected exactly one <h1>`);
  assert.match(html, /<nav[^>]+aria-label=/i, `${label}: nav must have aria-label`);
  assert.match(html, /<title>[^<]+<\/title>/i, `${label}: missing <title>`);
  assert.match(html, /<meta name="description" content="[^"]+"/i, `${label}: missing meta description`);

  // Heading hierarchy: no skipped levels
  const headings = [...html.matchAll(/<h([1-6])\b/gi)].map((m) => Number(m[1]));
  let prev = 0;
  for (const level of headings) {
    assert.ok(level <= prev + 1, `${label}: heading skipped from h${prev} to h${level}`);
    prev = level;
  }

  // No positive tabindex
  assert.doesNotMatch(html, /tabindex=["'](?:[1-9]\d*)["']/i, `${label}: positive tabindex forbidden`);

  // Every visible form input/select/textarea has a matching <label for="id">
  const controlRegex = /<(input|select|textarea)\b([^>]*)>/gi;
  let match;
  while ((match = controlRegex.exec(html)) !== null) {
    const attrs = match[2];
    if (/type=["']hidden["']/i.test(attrs)) continue;
    const idMatch = attrs.match(/\bid=["']([^"']+)["']/i);
    assert.ok(idMatch, `${label}: form control missing id: ${match[0]}`);
    const id = idMatch[1];
    assert.match(
      html,
      new RegExp(`<label\\b[^>]*\\bfor=["']${id}["']`, 'i'),
      `${label}: form control #${id} missing matching <label for>`,
    );
  }

  // No invented vanity social proof markers
  assert.doesNotMatch(html, /★|10,000\+|trusted by fortune/i, `${label}: invented social proof forbidden`);
}

function hexToRgb(hex) {
  const clean = hex.replace('#', '');
  const num = parseInt(clean, 16);
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

function luminance(hex) {
  const [r, g, b] = hexToRgb(hex).map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(hexA, hexB) {
  const l1 = luminance(hexA);
  const l2 = luminance(hexB);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

function parseCssBlockVars(css, selectorPattern) {
  const match = css.match(selectorPattern);
  assert.ok(match, `CSS block not found for pattern ${selectorPattern}`);
  const vars = {};
  for (const m of match[1].matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    vars[m[1]] = m[2].trim();
  }
  return vars;
}

test('default build emits index.html + local assets and excludes showcase/', async () => {
  await withTempDir(async (outDir) => {
    const { stdout } = await execFileAsync(process.execPath, [BUILD_SCRIPT, outDir]);
    assert.match(stdout, /showcase=false/);

    const entries = await readdir(outDir);
    assert.ok(entries.includes('index.html'));
    assert.ok(entries.includes('assets'));
    assert.ok(!entries.includes('showcase'), 'showcase/ must NOT be emitted by default');

    const assets = await readdir(path.join(outDir, 'assets'));
    for (const file of ['theme.css', 'landing.css', 'landing.js', 'theme-init.js', 'favicon.svg']) {
      assert.ok(assets.includes(file), `missing local asset ${file}`);
    }

    const html = await readFile(path.join(outDir, 'index.html'), 'utf8');
    assert.doesNotMatch(
      html,
      /<meta[^>]+name=["']robots["'][^>]+noindex/i,
      'production index.html must be indexable',
    );
    assertStrictCspAndNoExternalAssets(html, 'default');
    assertSemanticAndA11yHtml(html, 'default');
  });
});

test('supports --asset-base /landing/ for serving index.html at / with assets under /landing/', async () => {
  await withTempDir(async (outDir) => {
    await execFileAsync(process.execPath, [BUILD_SCRIPT, outDir, '--asset-base', '/landing/']);
    const html = await readFile(path.join(outDir, 'index.html'), 'utf8');
    assert.match(html, /href="\/landing\/assets\/theme\.css"/);
    assert.match(html, /href="\/landing\/assets\/landing\.css"/);
    assert.match(html, /src="\/landing\/assets\/theme-init\.js"/);
    assert.match(html, /src="\/landing\/assets\/landing\.js"/);
    assert.match(html, /href="\/landing\/assets\/favicon\.svg"/);
    assertStrictCspAndNoExternalAssets(html, 'asset-base /landing/');
  });
});

test('explicit --showcase emits noindex switcher and all 12 valid variants', async () => {
  await withTempDir(async (outDir) => {
    await execFileAsync(process.execPath, [BUILD_SCRIPT, outDir, '--showcase']);

    const showcaseHtml = await readFile(path.join(outDir, 'showcase', 'index.html'), 'utf8');
    assert.match(showcaseHtml, /<meta name="robots" content="noindex, nofollow">/i);
    assert.match(showcaseHtml, /3 themes × 4 modes/);
    assert.match(showcaseHtml, /All 12 variants direct links/);
    assert.match(showcaseHtml, /data-mode="pwyw"/);
    assertStrictCspAndNoExternalAssets(showcaseHtml, 'showcase/index.html');

    const variants = await readdir(path.join(outDir, 'showcase', 'variants'));
    assert.equal(variants.length, 12, 'expected exactly 12 variant HTML files');

    for (const theme of VALID_THEMES) {
      for (const mode of VALID_MODES) {
        const filename = `${theme}-${mode}.html`;
        assert.ok(variants.includes(filename), `missing variant ${filename}`);
        const html = await readFile(path.join(outDir, 'showcase', 'variants', filename), 'utf8');
        assert.match(html, new RegExp(`data-lp-theme="${theme}"`));
        assert.match(html, new RegExp(`data-lp-mode="${mode}"`));
        assert.match(html, /<meta name="robots" content="noindex, nofollow">/i);
        assertStrictCspAndNoExternalAssets(html, filename);
        assertSemanticAndA11yHtml(html, filename);

        // Theme-specific centerpiece & curated section assertions
        if (theme === 'precision') {
          assert.match(html, /data-console/, `${filename}: missing interactive console`);
          assert.match(html, /data-module-builder/, `${filename}: missing module builder`);
          assert.match(html, /precision-controls-strip/, `${filename}: missing compact controls strip`);
          assert.doesNotMatch(html, /id="comparison"/, `${filename}: precision must omit long comparison wall by default`);
          assert.doesNotMatch(html, /id="architecture"/, `${filename}: precision must omit long architecture wall by default`);
        } else if (theme === 'editorial') {
          assert.match(html, /class="story-block"/, `${filename}: missing editorial story`);
          assert.match(html, /data-compare-root/, `${filename}: missing before/after comparison`);
          assert.match(html, /id="architecture"/, `${filename}: editorial must include blueprint/architecture`);
          assert.doesNotMatch(html, /id="showcase"/, `${filename}: editorial must omit dark CLI showcase by default`);
        } else if (theme === 'playful') {
          assert.match(html, /data-illustration/, `${filename}: missing original SVG illustration`);
          assert.match(html, /data-walkthrough/, `${filename}: missing numbered walkthrough`);
          assert.match(html, /playful-mini-proof/, `${filename}: missing short concrete proof cards`);
          assert.doesNotMatch(html, /id="comparison"/, `${filename}: playful must omit comparison table wall by default`);
          assert.doesNotMatch(html, /id="architecture"/, `${filename}: playful must omit boundaries table wall by default`);
        }

        // No dead internal navigation links to omitted sections
        const navMatch = html.match(/<nav[^>]*>([\s\S]*?)<\/nav>/i);
        assert.ok(navMatch, `${filename}: missing <nav>`);
        for (const hrefMatch of navMatch[1].matchAll(/href="#([^"]+)"/g)) {
          const targetId = hrefMatch[1];
          assert.match(html, new RegExp(`id="${targetId}"`), `${filename}: dead nav link #${targetId}`);
        }

        // Mode-aware hero CTAs and zero generic filler/meta template copy
        assert.doesNotMatch(html, /Jump to next step/i, `${filename}: generic filler CTA forbidden`);
        if (mode === 'waitlist') {
          assert.match(html, /id="waitlist-email"/, `${filename}: missing waitlist email input`);
          assert.match(html, /data-demo="true"/, `${filename}: default must be demo mode`);
          assert.match(html, /Demo mode/, `${filename}: demo mode must be visibly labeled`);
          assert.match(html, /Get release notes/, `${filename}: waitlist hero CTA should match release notes destination`);
        } else if (mode === 'lead') {
          assert.match(html, /id="lead-name"/, `${filename}: missing lead name input`);
          assert.match(html, /id="lead-email"/, `${filename}: missing lead email input`);
          assert.match(html, /data-demo="true"/, `${filename}: default must be demo mode`);
          assert.match(html, /Demo mode/, `${filename}: demo mode must be visibly labeled`);
          assert.match(html, /Request walkthrough/, `${filename}: lead hero CTA should match walkthrough destination`);
        } else if (mode === 'sale') {
          assert.match(html, /class="plans-grid"/, `${filename}: missing pricing plans`);
          assert.match(html, /data-demo-checkout/, `${filename}: default sale must use safe demo checkout`);
          assert.match(html, /Demo pricing/, `${filename}: demo pricing must be visibly labeled`);
          assert.match(html, /See plans &amp; pricing/, `${filename}: sale hero CTA should match pricing destination`);
          assert.match(html, /data-billing-toggle/, `${filename}: sale must render the billing interval toggle`);
          assert.doesNotMatch(html, /data-checkout-/, `${filename}: demo sale must not emit live checkout data attributes`);
          assert.doesNotMatch(html, /Clear upfront offer|adapt for templates|Open Starter Example|Complete Kit Example/i, `${filename}: meta template copy forbidden`);
        } else if (mode === 'pwyw') {
          assert.match(html, /data-lp-pwyw/, `${filename}: missing PWYW form hook`);
          assert.match(html, /data-pwyw-amount/, `${filename}: missing PWYW amount input`);
          assert.match(html, /Demo PWYW/, `${filename}: PWYW demo must be visibly labeled`);
          assert.match(html, /Choose your price/, `${filename}: PWYW hero CTA should match the pricing destination`);
          assert.match(html, /\$0 · Free/, `${filename}: PWYW must render a free preset`);
          assert.match(html, /data-billing-toggle/, `${filename}: PWYW must render the billing interval toggle`);
          assert.match(html, /data-demo-submit/, `${filename}: PWYW demo must disable submit without JS`);
          assert.doesNotMatch(html, /<form[^>]*\bmethod=/i, `${filename}: PWYW demo form must not emit method`);
          assert.doesNotMatch(html, /<form[^>]*\baction=/i, `${filename}: PWYW demo form must not emit action`);
        }
      }
    }
  });
});

test('non-showcase rebuild removes only known generated showcase files and preserves unrelated files', async () => {
  await withTempDir(async (outDir) => {
    await buildLanding({}, { outDir, showcase: true });
    assert.ok((await stat(path.join(outDir, 'showcase', 'index.html'))).isFile());
    assert.ok((await stat(path.join(outDir, 'assets', 'showcase.css'))).isFile());
    assert.ok((await stat(path.join(outDir, 'assets', 'showcase.js'))).isFile());

    // Clean rebuild with no unrelated files removes generated files and empty dirs
    await buildLanding({}, { outDir, showcase: false });
    assert.equal(existsSync(path.join(outDir, 'showcase')), false);
    assert.equal(existsSync(path.join(outDir, 'assets', 'showcase.css')), false);
    assert.equal(existsSync(path.join(outDir, 'assets', 'showcase.js')), false);

    // Rebuild with showcase, then add unrelated preexisting files/dirs before non-showcase rebuild
    await buildLanding({}, { outDir, showcase: true });
    const customShowcaseFile = path.join(outDir, 'showcase', 'custom.html');
    const customNestedDir = path.join(outDir, 'showcase', 'media');
    const customNestedFile = path.join(customNestedDir, 'keep.txt');
    const customVariantFile = path.join(outDir, 'showcase', 'variants', 'custom-note.html');
    const customAssetFile = path.join(outDir, 'assets', 'custom.css');
    await mkdir(customNestedDir, { recursive: true });
    await writeFile(customShowcaseFile, '<h1>Keep me</h1>', 'utf8');
    await writeFile(customNestedFile, 'unrelated media', 'utf8');
    await writeFile(customVariantFile, '<p>Keep variant note</p>', 'utf8');
    await writeFile(customAssetFile, '/* keep */', 'utf8');

    await buildLanding({}, { outDir, showcase: false });

    // Known generated showcase artifacts are removed
    assert.equal(existsSync(path.join(outDir, 'showcase', 'index.html')), false);
    assert.equal(existsSync(path.join(outDir, 'assets', 'showcase.css')), false);
    assert.equal(existsSync(path.join(outDir, 'assets', 'showcase.js')), false);
    for (const theme of VALID_THEMES) {
      for (const mode of VALID_MODES) {
        assert.equal(
          existsSync(path.join(outDir, 'showcase', 'variants', `${theme}-${mode}.html`)),
          false,
          `stale variant ${theme}-${mode}.html must be removed`,
        );
      }
    }

    // Unrelated preexisting files remain untouched
    assert.equal(await readFile(customShowcaseFile, 'utf8'), '<h1>Keep me</h1>');
    assert.equal(await readFile(customNestedFile, 'utf8'), 'unrelated media');
    assert.equal(await readFile(customVariantFile, 'utf8'), '<p>Keep variant note</p>');
    assert.equal(await readFile(customAssetFile, 'utf8'), '/* keep */');
  });

  // Never follow a symlinked showcase directory
  await withTempDir(async (tempRoot) => {
    const outDir = path.join(tempRoot, 'out');
    const externalDir = path.join(tempRoot, 'external-showcase');
    const externalIndex = path.join(externalDir, 'index.html');
    await mkdir(outDir, { recursive: true });
    await mkdir(externalDir, { recursive: true });
    await writeFile(externalIndex, '<h1>External</h1>', 'utf8');
    await symlink(externalDir, path.join(outDir, 'showcase'));

    await buildLanding({}, { outDir, showcase: false });
    assert.equal(await readFile(externalIndex, 'utf8'), '<h1>External</h1>');
  });
});

test('standalone copy without sibling repo files builds cleanly', async () => {
  await withTempDir(async (tempRoot) => {
    const standaloneDir = path.join(tempRoot, 'landing');
    const outDir = path.join(tempRoot, 'out');
    await cp(MODULE_DIR, standaloneDir, { recursive: true });
    await execFileAsync(process.execPath, [
      path.join(standaloneDir, 'build.mjs'),
      outDir,
      '--asset-base',
      '/landing/',
      '--showcase',
    ]);
    const html = await readFile(path.join(outDir, 'index.html'), 'utf8');
    assert.match(html, /href="\/landing\/assets\/theme\.css"/);
    assert.ok((await stat(path.join(outDir, 'showcase', 'index.html'))).isFile());
  });
});

test('live conversion endpoints and strict HTTPS checkout validation', () => {
  const liveWaitlist = structuredClone(DEFAULT_CONFIG);
  liveWaitlist.mode = 'waitlist';
  liveWaitlist.conversion.waitlist.demo = false;
  liveWaitlist.conversion.waitlist.action = '/api/waitlist';
  const waitlistHtml = renderPage(liveWaitlist);
  assert.match(waitlistHtml, /action="\/api\/waitlist"/);
  assert.match(waitlistHtml, /data-demo="false"/);
  assert.doesNotMatch(waitlistHtml, /class="demo-banner"/);

  // Live waitlist without action must fail closed
  const badWaitlist = structuredClone(liveWaitlist);
  badWaitlist.conversion.waitlist.action = '';
  assert.throws(() => validateConfig(badWaitlist), /Live waitlist mode requires/);

  // Live sale rejects insecure http:// checkoutUrl
  const insecureSale = structuredClone(DEFAULT_CONFIG);
  insecureSale.mode = 'sale';
  insecureSale.conversion.sale.demo = false;
  insecureSale.conversion.sale.plans[0].checkoutUrl = 'http://insecure.example/pay';
  insecureSale.conversion.sale.plans[1].checkoutUrl = 'https://pay.example/team';
  assert.throws(() => validateConfig(insecureSale), /requires an https:\/\/ checkoutUrl/);

  // Live sale accepts https:// checkoutUrl
  const liveSale = structuredClone(insecureSale);
  liveSale.conversion.sale.plans[0].checkoutUrl = 'https://pay.example/core';
  const saleHtml = renderPage(liveSale);
  assert.match(saleHtml, /href="https:\/\/pay\.example\/core"/);
  assert.match(saleHtml, /rel="noopener noreferrer"/);
  assert.doesNotMatch(saleHtml, /data-demo-checkout/);
});

test('live waitlist and lead enforce POST only and default absent method to post', () => {
  for (const mode of ['waitlist', 'lead']) {
    // Absent method defaults to post
    const omitted = structuredClone(DEFAULT_CONFIG);
    omitted.mode = mode;
    omitted.conversion[mode].demo = false;
    omitted.conversion[mode].action = `/api/${mode}`;
    delete omitted.conversion[mode].method;
    assert.doesNotThrow(() => validateConfig(omitted), `${mode}: omitted method must pass`);
    assert.match(renderPage(omitted), /<form[^>]*\bmethod="post"/i, `${mode}: omitted method must render POST`);

    // Explicit lowercase and uppercase POST accepted
    for (const validMethod of ['post', 'POST']) {
      const ok = structuredClone(omitted);
      ok.conversion[mode].method = validMethod;
      assert.doesNotThrow(() => validateConfig(ok), `${mode}: method=${validMethod} must pass`);
      assert.match(renderPage(ok), /<form[^>]*\bmethod="post"/i, `${mode}: method=${validMethod} must render POST`);
    }

    // Non-POST and invalid values fail closed at build time
    for (const badMethod of ['get', 'GET', 'put', 'PATCH', 'delete', '', '   ', 42]) {
      const bad = structuredClone(omitted);
      bad.conversion[mode].method = badMethod;
      assert.throws(
        () => validateConfig(bad),
        new RegExp(`Live ${mode} mode only allows HTTP POST`),
        `${mode}: method=${JSON.stringify(badMethod)} must fail`,
      );
    }

    // Demo mode ignores method completely and never emits method attribute
    const demo = structuredClone(DEFAULT_CONFIG);
    demo.mode = mode;
    demo.conversion[mode].demo = true;
    demo.conversion[mode].method = 'get';
    assert.doesNotThrow(() => validateConfig(demo), `${mode}: demo mode must ignore non-POST method`);
    assert.doesNotMatch(renderPage(demo), /<form[^>]*\bmethod=/i, `${mode}: demo form must not emit method`);
  }
});

test('demo forms never emit endpoints or enable submit without JS; live forms retain native validation', () => {
  for (const mode of ['waitlist', 'lead']) {
    for (const demoValue of [true, undefined]) {
      const cfg = structuredClone(DEFAULT_CONFIG);
      cfg.mode = mode;
      cfg.conversion[mode].demo = demoValue;
      cfg.conversion[mode].action = 'https://api.example.com/submit';
      cfg.conversion[mode].hiddenFields = { _token: 'secret-csrf-token', form_type: mode };

      const html = renderPage(cfg);
      const formMatch = html.match(/<form\b([^>]*)>([\s\S]*?)<\/form>/i);
      assert.ok(formMatch, `${mode} (demo=${demoValue}): missing <form>`);
      const [, formAttrs, formBody] = formMatch;

      assert.match(formAttrs, /data-demo="true"/, `${mode}: must stay in demo mode`);
      assert.doesNotMatch(formAttrs, /\baction=/i, `${mode}: demo form must not emit action`);
      assert.doesNotMatch(formAttrs, /\bmethod=/i, `${mode}: demo form must not emit method`);
      assert.doesNotMatch(formAttrs, /\bnovalidate\b/i, `${mode}: novalidate must only be set by JS`);
      assert.doesNotMatch(formBody, /api\.example\.com\/submit/, `${mode}: configured action URL leaked in demo HTML`);
      assert.doesNotMatch(formBody, /secret-csrf-token/, `${mode}: hidden fields must not emit in demo mode`);
      assert.match(
        formBody,
        /<button[^>]*type="submit"[^>]*\bdisabled\b[^>]*data-demo-submit/i,
        `${mode}: demo submit button must be disabled without JS`,
      );
      assert.match(formBody, /<noscript>/i, `${mode}: demo form should explain JS requirement with <noscript>`);
    }

    // Live mode retains native HTML5 validation without JS
    const liveCfg = structuredClone(DEFAULT_CONFIG);
    liveCfg.mode = mode;
    liveCfg.conversion[mode].demo = false;
    liveCfg.conversion[mode].action = `/api/${mode}`;
    liveCfg.conversion[mode].hiddenFields = { _token: 'csrf-live' };

    const liveHtml = renderPage(liveCfg);
    const liveFormMatch = liveHtml.match(/<form\b([^>]*)>([\s\S]*?)<\/form>/i);
    assert.ok(liveFormMatch, `${mode} live: missing <form>`);
    const [, liveAttrs, liveBody] = liveFormMatch;

    assert.match(liveAttrs, /data-demo="false"/);
    assert.match(liveAttrs, new RegExp(`action="/api/${mode}"`));
    assert.match(liveAttrs, /method="post"/i);
    assert.doesNotMatch(liveAttrs, /\bnovalidate\b/i, `${mode} live: must retain native validation without JS`);
    assert.match(liveBody, /name="_token"\s+value="csrf-live"/);
    assert.match(liveBody, /\brequired\b/);
    assert.doesNotMatch(liveBody, /data-demo-submit/);
    assert.doesNotMatch(liveBody, /<button[^>]*type="submit"[^>]*\bdisabled\b/i);
  }
});

test('sale demo never navigates to configured checkoutUrl even when demo is true or omitted', () => {
  for (const demoValue of [true, undefined]) {
    const cfg = structuredClone(DEFAULT_CONFIG);
    cfg.mode = 'sale';
    cfg.conversion.sale.demo = demoValue;
    cfg.conversion.sale.plans[0].checkoutUrl = 'https://checkout.stripe.com/pay/cs_live_123';
    cfg.conversion.sale.plans[1].checkoutUrl = 'https://polar.sh/checkout/secret_456';

    const html = renderPage(cfg);
    assert.doesNotMatch(html, /checkout\.stripe\.com/, `demo=${demoValue}: leaked Stripe checkout URL`);
    assert.doesNotMatch(html, /polar\.sh\/checkout/, `demo=${demoValue}: leaked Polar checkout URL`);
    assert.doesNotMatch(html, /rel="noopener noreferrer"/, `demo=${demoValue}: must not render live checkout link`);
    assert.match(html, /href="#demo-checkout-status"\s+data-demo-checkout/);
    assert.match(html, /<noscript><p class="form-status form-status--demo">/);
  }
});

test('landing.js progressively enhances forms and blocks demo submit and checkout navigation', async () => {
  const scriptSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');

  const createEl = createVmElement;

  // Demo form with configured action (defense-in-depth)
  const demoErr = createEl('p', { id: 'demo-email-err' });
  const demoStatus = createEl('div', { 'data-form-status': '' });
  const demoEmail = createEl(
    'input',
    { id: 'demo-email', type: 'email', required: '', 'data-error-id': 'demo-email-err' },
    { value: 'valid@example.com' },
  );
  const demoBtn = createEl('button', { type: 'submit', 'data-demo-submit': '' }, { disabled: true });
  const demoForm = createEl(
    'form',
    { 'data-lp-form': '', 'data-demo': 'true', action: 'https://api.example.com/must-not-send' },
    {
      querySelector: (sel) => (sel === '[data-form-status]' ? demoStatus : null),
      querySelectorAll: (sel) => {
        if (sel === '[data-demo-submit]') return [demoBtn];
        if (sel === 'input, select, textarea') return [demoEmail];
        return [];
      },
    },
  );

  // Live form
  const liveErr = createEl('p', { id: 'live-email-err' });
  const liveStatus = createEl('div', { 'data-form-status': '' });
  const liveEmail = createEl(
    'input',
    { id: 'live-email', type: 'email', required: '', 'data-error-id': 'live-email-err' },
    { value: 'bad-email' },
  );
  const liveForm = createEl(
    'form',
    { 'data-lp-form': '', 'data-demo': 'false', action: '/api/waitlist' },
    {
      querySelector: (sel) => (sel === '[data-form-status]' ? liveStatus : null),
      querySelectorAll: (sel) => (sel === 'input, select, textarea') ? [liveEmail] : [],
    },
  );

  // Demo checkout links: one with statusEl, one without (must still preventDefault)
  const checkoutStatus = createEl('div', { id: 'demo-checkout-status' });
  const checkoutWithStatus = createEl('a', {
    href: 'https://checkout.stripe.com/must-not-navigate',
    'data-demo-checkout': '',
    'data-plan-name': 'Team',
    'data-status-id': 'demo-checkout-status',
  });
  const checkoutNoStatus = createEl('a', {
    href: 'https://checkout.stripe.com/must-not-navigate',
    'data-demo-checkout': '',
    'data-plan-name': 'Solo',
    'data-status-id': 'missing-id',
  });

  const byId = new Map([
    ['demo-email-err', demoErr],
    ['live-email-err', liveErr],
    ['demo-checkout-status', checkoutStatus],
  ]);

  const doc = {
    documentElement: createEl('html', { 'data-scheme-preference': 'light' }),
    getElementById: (id) => byId.get(id) || null,
    querySelector: () => null,
    querySelectorAll: (sel) => {
      if (sel === 'form[data-lp-form]') return [demoForm, liveForm];
      if (sel === '[data-demo-checkout]') return [checkoutWithStatus, checkoutNoStatus];
      return [];
    },
  };

  vm.runInNewContext(scriptSrc, {
    document: doc,
    window: { localStorage: { setItem: () => {} }, setTimeout: () => {} },
    navigator: {},
    URL,
  });

  // Progressive enhancement flags
  assert.equal(demoForm.noValidate, true, 'JS must enable custom validation on demo form');
  assert.equal(liveForm.noValidate, true, 'JS must enable custom validation on live form');
  assert.equal(demoBtn.disabled, false, 'JS must enable demo submit button for local validation');

  // Demo form valid submit: MUST preventDefault and report nothing sent
  const demoValidEvt = demoForm.dispatch('submit');
  assert.equal(demoValidEvt.defaultPrevented, true, 'valid demo submit must call preventDefault');
  assert.match(demoStatus.textContent, /NOTHING was sent or saved/);

  // Live form invalid submit: preventDefault, aria-invalid, error text, focus
  const liveInvalidEvt = liveForm.dispatch('submit');
  assert.equal(liveInvalidEvt.defaultPrevented, true, 'invalid live submit must call preventDefault');
  assert.equal(liveEmail.getAttribute('aria-invalid'), 'true');
  assert.match(liveErr.textContent, /valid email/i);
  assert.equal(liveEmail.focused, true);

  // Live form valid submit: MUST allow native POST
  liveEmail.value = 'dev@example.com';
  const liveValidEvt = liveForm.dispatch('submit');
  assert.equal(liveValidEvt.defaultPrevented, false, 'valid live submit must allow native POST');
  assert.equal(liveEmail.getAttribute('aria-invalid'), null);

  // Demo checkout links: MUST preventDefault even if status element is missing
  const coEvt1 = checkoutWithStatus.dispatch('click');
  assert.equal(coEvt1.defaultPrevented, true);
  assert.match(checkoutStatus.textContent, /not connected to a live checkout URL/);

  const coEvt2 = checkoutNoStatus.dispatch('click');
  assert.equal(coEvt2.defaultPrevented, true, 'demo checkout must preventDefault even without statusEl');
});

test('reordering and omitting sections plus XSS escaping work cleanly', () => {
  const custom = structuredClone(DEFAULT_CONFIG);
  custom.sections = ['hero', 'faq', 'conversion'];
  custom.hero.byTheme.precision.headline = 'Safe <script>alert(1)</script> & "quoted"';
  custom.footerLinks = [{ label: 'Bad', href: 'javascript:alert(1)' }];

  const html = renderPage(custom);
  assert.ok(html.indexOf('id="faq"') < html.indexOf('id="conversion"'), 'sections must follow config order');
  assert.doesNotMatch(html, /id="proof"/, 'omitted section must not render');
  assert.match(html, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.doesNotMatch(html, /javascript:alert/);
  assertStrictCspAndNoExternalAssets(html, 'xss-escaped');
});

test('unsafe schemes in waitlist, lead, and checkout URLs are neutralized and rejected', () => {
  for (const unsafe of ['javascript:alert(1)', 'data:text/html,<script>alert(1)</script>', 'vbscript:msgbox(1)', '//evil.example/steal']) {
    assert.equal(sanitizeHref(unsafe, '#'), '#', `sanitizeHref must neutralize ${unsafe}`);
    assert.equal(
      sanitizeHref(unsafe, '#demo-checkout-status'),
      '#demo-checkout-status',
      `sanitizeHref must neutralize checkout ${unsafe}`,
    );
  }
  assert.equal(sanitizeHref('/api/waitlist', '#'), '/api/waitlist');
  assert.equal(sanitizeHref('https://pay.example.com/checkout', '#'), 'https://pay.example.com/checkout');

  const badWaitlist = structuredClone(DEFAULT_CONFIG);
  badWaitlist.mode = 'waitlist';
  badWaitlist.conversion.waitlist.demo = false;
  badWaitlist.conversion.waitlist.action = 'javascript:alert(1)';
  assert.throws(() => renderPage(badWaitlist), /conversion\.waitlist\.action/);

  const badLead = structuredClone(DEFAULT_CONFIG);
  badLead.mode = 'lead';
  badLead.conversion.lead.demo = false;
  badLead.conversion.lead.action = 'javascript:alert(2)';
  assert.throws(() => renderPage(badLead), /conversion\.lead\.action/);

  const badSale = structuredClone(DEFAULT_CONFIG);
  badSale.mode = 'sale';
  badSale.conversion.sale.demo = false;
  badSale.conversion.sale.plans[0].checkoutUrl = 'javascript:alert(3)';
  assert.throws(() => renderPage(badSale), /checkoutUrl/);
});

test('theme.css maps all app shell CSS variables and satisfies WCAG 2.2 AA contrast', async () => {
  const themeCss = await readFile(path.join(MODULE_DIR, 'src', 'theme.css'), 'utf8');
  for (const varName of CANONICAL_SHELL_VARS) {
    assert.ok(themeCss.includes(`${varName}:`), `theme.css missing shell variable ${varName}`);
  }

  // Cross-check against sibling vue-shell/resources/css/app.css when running inside the monorepo
  const vueAppCssPath = path.resolve(MODULE_DIR, '..', 'vue-shell', 'resources', 'css', 'app.css');
  if (existsSync(vueAppCssPath)) {
    const vueCss = await readFile(vueAppCssPath, 'utf8');
    const vueVars = parseCssBlockVars(vueCss, /:root\s*\{([\s\S]*?)\}/);
    for (const key of Object.keys(vueVars)) {
      assert.ok(themeCss.includes(`${key}:`), `theme.css missing vue-shell variable ${key}`);
    }
  }

  // Verify WCAG 2.2 AA contrast across all 3 themes x light & dark palettes (6 total)
  for (const theme of VALID_THEMES) {
    const light = parseCssBlockVars(
      themeCss,
      new RegExp(`:root\\[data-lp-theme='${theme}'\\]\\s*\\{([\\s\\S]*?)\\}`),
    );
    const dark = parseCssBlockVars(
      themeCss,
      new RegExp(`:root\\.dark\\[data-lp-theme='${theme}'\\]\\s*\\{([\\s\\S]*?)\\}`),
    );

    for (const [scheme, palette] of [
      ['light', light],
      ['dark', dark],
    ]) {
      const checks = [
        ['foreground / background', palette['--foreground'], palette['--background'], 4.5],
        ['foreground / card', palette['--foreground'], palette['--card'], 4.5],
        ['muted-foreground / background', palette['--muted-foreground'], palette['--background'], 4.5],
        ['muted-foreground / card', palette['--muted-foreground'], palette['--card'], 4.5],
        ['primary-foreground / primary', palette['--primary-foreground'], palette['--primary'], 4.5],
        ['input / background (UI)', palette['--input'], palette['--background'], 3.0],
        ['ring / background (focus)', palette['--ring'], palette['--background'], 3.0],
      ];
      for (const [label, fg, bg, min] of checks) {
        const ratio = contrastRatio(fg, bg);
        assert.ok(
          ratio >= min,
          `${theme}/${scheme} ${label} contrast ${ratio.toFixed(2)}:1 < ${min}:1 (${fg} on ${bg})`,
        );
      }
    }
  }

  // CSS hygiene checks on landing.css
  const landingCss = await readFile(path.join(MODULE_DIR, 'src', 'landing.css'), 'utf8');
  assert.doesNotMatch(landingCss, /transition\s*:\s*all\b/i, 'avoid transition: all');
  assert.doesNotMatch(landingCss, /outline\s*:\s*none\b/i, 'avoid removing focus outline');
  assert.match(landingCss, /@media\s*\(hover:\s*hover\)/, 'gate hover inside @media (hover: hover)');
  assert.match(landingCss, /@media\s*\(prefers-reduced-motion:\s*reduce\)/, 'honor reduced motion');
  assert.match(landingCss, /tabular-nums/, 'use tabular-nums for aligned metrics/prices');
});

function readWebpDimensions(buf) {
  assert.equal(buf.subarray(0, 4).toString('ascii'), 'RIFF', 'expected RIFF WebP header');
  assert.equal(buf.subarray(8, 12).toString('ascii'), 'WEBP', 'expected WEBP signature');
  const chunkType = buf.subarray(12, 16).toString('ascii');
  if (chunkType === 'VP8X') {
    const width = 1 + buf.readUIntLE(24, 3);
    const height = 1 + buf.readUIntLE(27, 3);
    return { width, height };
  }
  if (chunkType === 'VP8 ') {
    const width = buf.readUInt16LE(26) & 0x3fff;
    const height = buf.readUInt16LE(28) & 0x3fff;
    return { width, height };
  }
  if (chunkType === 'VP8L') {
    const bits = buf.readUInt32LE(21);
    const width = (bits & 0x3fff) + 1;
    const height = ((bits >> 14) & 0x3fff) + 1;
    return { width, height };
  }
  throw new Error(`Unsupported WebP chunk type: ${chunkType}`);
}

test('themes use distinct app dashboard screenshots and match intrinsic WebP dimensions', async () => {
  const assetsDir = path.join(MODULE_DIR, 'src', 'assets');
  const diskAppAssets = new Set(
    (await readdir(assetsDir)).filter((name) => name.startsWith('app-') && name.endsWith('.webp')),
  );
  const referencedAppAssets = new Set();
  const dashboardByTheme = new Map();

  for (const theme of VALID_THEMES) {
    const cfg = structuredClone(DEFAULT_CONFIG);
    cfg.theme = theme;
    cfg.mode = 'waitlist';
    const html = renderPage(cfg, { assetBase: './' });

    const imgTags = [...html.matchAll(/<img\b[^>]*>/gi)].map((m) => m[0]);
    const proofImgs = [];
    for (const tag of imgTags) {
      const srcMatch = tag.match(/\bsrc=["']\.\/assets\/(app-[^"']+\.webp)["']/i);
      if (!srcMatch) continue;
      const filename = srcMatch[1];
      referencedAppAssets.add(filename);
      if (filename.includes('dashboard') && !filename.includes('mobile')) {
        proofImgs.push(filename);
      }

      const wMatch = tag.match(/\bwidth=["'](\d+)["']/i);
      const hMatch = tag.match(/\bheight=["'](\d+)["']/i);
      assert.ok(wMatch && hMatch, `${theme}: ${filename} must declare width and height`);

      const bytes = await readFile(path.join(assetsDir, filename));
      const actual = readWebpDimensions(bytes);
      assert.equal(Number(wMatch[1]), actual.width, `${theme}: ${filename} width attribute mismatch`);
      assert.equal(Number(hMatch[1]), actual.height, `${theme}: ${filename} height attribute mismatch`);
    }

    const expectedDashCount = theme === 'precision' ? 2 : 1;
    assert.equal(
      proofImgs.length,
      expectedDashCount,
      `${theme}: expected ${expectedDashCount} desktop dashboard screenshot(s)`,
    );
    dashboardByTheme.set(theme, proofImgs);
  }

  const allDashAssets = [...dashboardByTheme.values()].flat();
  assert.equal(
    new Set(allDashAssets).size,
    allDashAssets.length,
    `Precision, Editorial, and Playful must not share dashboard images: ${JSON.stringify([...dashboardByTheme])}`,
  );
  assert.ok(
    dashboardByTheme.get('precision').includes('app-dashboard-precision-light.webp'),
    'precision must ship its own light dashboard screenshot',
  );
  assert.ok(
    dashboardByTheme.get('precision').includes('app-dashboard-dark.webp'),
    'precision must preserve its dark dashboard screenshot',
  );
  assert.ok(!diskAppAssets.has('app-dashboard-light.webp'), 'legacy shared app-dashboard-light.webp must be removed');
  for (const asset of diskAppAssets) {
    assert.ok(
      referencedAppAssets.has(asset),
      `unreferenced app asset ${asset} left in templates/landing/src/assets/`,
    );
  }
});

test('pwyw demo build isolates endpoints, hidden fields, and submit state', () => {
  const demo = structuredClone(DEFAULT_CONFIG);
  demo.mode = 'pwyw';
  // Defense in depth: a configured endpoint must never leak in demo mode.
  demo.conversion.pwyw.action = 'https://pay.example.com/secret-pwyw';
  demo.conversion.pwyw.hiddenFields = { _token: 'secret-pwyw-token', form_type: 'pwyw' };

  const html = renderPage(demo);
  const formMatch = html.match(/<form\b([^>]*)>([\s\S]*?)<\/form>/i);
  assert.ok(formMatch, 'pwyw demo: missing <form>');
  const [, formAttrs, formBody] = formMatch;

  assert.match(formAttrs, /data-lp-pwyw/, 'pwyw demo: missing PWYW hook');
  assert.match(formAttrs, /data-demo="true"/);
  assert.doesNotMatch(formAttrs, /\baction=/i, 'pwyw demo: form must not emit action');
  assert.doesNotMatch(formAttrs, /\bmethod=/i, 'pwyw demo: form must not emit method');
  assert.doesNotMatch(html, /pay\.example\.com/, 'pwyw demo: endpoint URL leaked');
  assert.doesNotMatch(html, /secret-pwyw-token/, 'pwyw demo: hidden fields must not emit');
  assert.match(formBody, /<button[^>]*type="submit"[^>]*\bdisabled\b[^>]*data-demo-submit/i);
  assert.match(formBody, /<noscript>/i);
  assert.match(html, /Demo PWYW/, 'pwyw demo: banner must be visible');
  assert.match(html, /data-pwyw-amount/);
  assert.match(html, /data-allow-zero="true"/);
  assert.match(html, /data-min-amount="0"/);
  assert.match(html, /\$0 · Free/, 'pwyw demo: free preset must render');
  assert.match(html, /data-presets-by-interval=/);
  assert.match(html, /data-pwyw-preset-group="monthly"/);
  assert.match(html, /\$9/, 'pwyw demo: monthly presets must render');
  assert.match(html, /name="amount"/);
  assert.match(html, /id="pwyw-email"/);
  assert.match(html, /id="pwyw-consent"/);
  assert.match(html, /data-cta-label="Continue to checkout"/);
  assert.match(html, /data-free-cta-label="Get it free \(\$0\)"/);
  assert.doesNotMatch(html, /name="billing_interval"/, 'pwyw demo: no hidden interval input');
  assertStrictCspAndNoExternalAssets(html, 'pwyw-demo');
  assertSemanticAndA11yHtml(html, 'pwyw-demo');
});

test('live pwyw requires a relative or https:// endpoint and HTTP POST only', () => {
  const live = structuredClone(DEFAULT_CONFIG);
  live.mode = 'pwyw';
  live.conversion.pwyw.demo = false;
  live.conversion.pwyw.action = '/checkout/public';

  const html = renderPage(live);
  const formMatch = html.match(/<form\b([^>]*)>([\s\S]*?)<\/form>/i);
  assert.ok(formMatch, 'pwyw live: missing <form>');
  const [, formAttrs, formBody] = formMatch;
  assert.match(formAttrs, /action="\/checkout\/public"/);
  assert.match(formAttrs, /method="post"/);
  assert.match(formAttrs, /data-demo="false"/);
  assert.doesNotMatch(html, /Demo PWYW/);
  assert.doesNotMatch(html, /data-demo-submit/);
  assert.match(formBody, /name="currency" value="USD"/);
  assert.match(formBody, /name="billing_interval" value="one_time" data-pwyw-interval-input/);
  assert.match(formBody, /name="form_type" value="pwyw"/);

  const https = structuredClone(live);
  https.conversion.pwyw.action = 'https://pay.example.com/checkout';
  assert.match(renderPage(https), /action="https:\/\/pay\.example\.com\/checkout"/);

  const omittedMethod = structuredClone(live);
  delete omittedMethod.conversion.pwyw.method;
  assert.doesNotThrow(() => validateConfig(omittedMethod), 'pwyw: omitted method must pass');
  assert.match(renderPage(omittedMethod), /<form[^>]*\bmethod="post"/i);

  for (const unsafe of [
    'javascript:alert(1)',
    'http://pay.example.com/insecure',
    'data:text/html,<script>alert(1)</script>',
    '//evil.example/steal',
    '',
  ]) {
    const bad = structuredClone(live);
    bad.conversion.pwyw.action = unsafe;
    assert.throws(
      () => renderPage(bad),
      /conversion\.pwyw\.action/,
      `pwyw live must reject endpoint ${JSON.stringify(unsafe)}`,
    );
  }

  for (const badMethod of ['get', 'GET', 'put', 'PATCH', 'delete']) {
    const bad = structuredClone(live);
    bad.conversion.pwyw.method = badMethod;
    assert.throws(
      () => validateConfig(bad),
      /Live pwyw mode only allows HTTP POST/,
      `pwyw live must reject method ${badMethod}`,
    );
  }

  // Demo mode still neutralizes unsafe schemes in a configured action.
  const demoScheme = structuredClone(DEFAULT_CONFIG);
  demoScheme.mode = 'pwyw';
  demoScheme.conversion.pwyw.action = 'javascript:alert(1)';
  assert.throws(() => validateConfig(demoScheme), /conversion\.pwyw\.action/);
});

test('pwyw allowZero, minAmount, suggestedAmount, and preset rules fail closed', () => {
  const base = structuredClone(DEFAULT_CONFIG);
  base.mode = 'pwyw';

  const zeroPreset = structuredClone(base);
  zeroPreset.conversion.pwyw.allowZero = false;
  assert.throws(() => validateConfig(zeroPreset), /must not include 0/);

  const zeroMin = structuredClone(base);
  zeroMin.conversion.pwyw.allowZero = false;
  zeroMin.conversion.pwyw.presets = [15, 29];
  zeroMin.conversion.pwyw.minAmount = 0;
  assert.throws(() => validateConfig(zeroMin), /greater than 0 when conversion\.pwyw\.allowZero is false/);

  const zeroSuggested = structuredClone(base);
  zeroSuggested.conversion.pwyw.allowZero = false;
  zeroSuggested.conversion.pwyw.minAmount = 5;
  zeroSuggested.conversion.pwyw.presets = [5, 15];
  zeroSuggested.conversion.pwyw.suggestedAmount = 0;
  assert.throws(() => validateConfig(zeroSuggested), /may be 0 only when conversion\.pwyw\.allowZero is true/);

  const belowMinPreset = structuredClone(base);
  belowMinPreset.conversion.pwyw.minAmount = 10;
  belowMinPreset.conversion.pwyw.suggestedAmount = 10;
  belowMinPreset.conversion.pwyw.presets = [5];
  assert.throws(() => validateConfig(belowMinPreset), /must be 0 \(free\) or at least/);

  const belowMinSuggested = structuredClone(base);
  belowMinSuggested.conversion.pwyw.minAmount = 10;
  belowMinSuggested.conversion.pwyw.suggestedAmount = 5;
  belowMinSuggested.conversion.pwyw.presets = [10];
  assert.throws(() => validateConfig(belowMinSuggested), /must be at least conversion\.pwyw\.minAmount/);

  const nonBoolean = structuredClone(base);
  nonBoolean.conversion.pwyw.allowZero = 'yes';
  assert.throws(() => validateConfig(nonBoolean), /allowZero" must be a boolean/);

  const nonNumeric = structuredClone(base);
  nonNumeric.conversion.pwyw.minAmount = 'free';
  assert.throws(() => validateConfig(nonNumeric), /minAmount" must be a finite number/);

  const badPresetsByInterval = structuredClone(base);
  badPresetsByInterval.conversion.pwyw.presetsByInterval.weekly = [1, 2];
  assert.throws(() => validateConfig(badPresetsByInterval), /Unknown billing interval "weekly"/);

  // A free preset must not be rendered when allowZero is false.
  const minOnly = structuredClone(base);
  minOnly.conversion.pwyw.allowZero = false;
  minOnly.conversion.pwyw.minAmount = 5;
  minOnly.conversion.pwyw.suggestedAmount = 15;
  minOnly.conversion.pwyw.presets = [5, 15];
  minOnly.conversion.pwyw.presetsByInterval = { one_time: [5, 15] };
  const minOnlyHtml = renderPage(minOnly);
  assert.doesNotMatch(minOnlyHtml, /\$0 · Free/);
  assert.match(minOnlyHtml, /data-allow-zero="false"/);
  assert.match(minOnlyHtml, /data-min-amount="5"/);
});

test('sale billing intervals validate ids, defaults, and live checkout URLs', () => {
  const sale = structuredClone(DEFAULT_CONFIG);
  sale.mode = 'sale';

  const html = renderPage(sale);
  assert.match(html, /data-billing-toggle/);
  assert.match(html, /data-billing-interval="one_time"/);
  assert.match(html, /data-billing-interval="monthly"/);
  assert.match(html, /data-billing-interval="annual"/);
  assert.match(html, /data-price-monthly/);
  assert.match(html, /data-cycle-monthly/);
  assert.match(html, /data-price-annual/);
  assert.match(html, /aria-checked="true"[^>]*data-billing-interval="one_time"|data-billing-interval="one_time"[^>]*aria-checked="true"/);
  assert.match(html, /\$149/, 'one_time default must keep the plan priceDisplay');
  assert.match(html, /one-time · unlimited projects/, 'one_time default must keep the plan billingCycle');

  // Demo must never emit live checkout data, even when interval URLs are configured.
  sale.conversion.sale.plans[1].pricesByInterval.monthly.checkoutUrl = 'https://pay.example.com/monthly';
  sale.conversion.sale.plans[1].pricesByInterval.monthly.note = 'Monthly note';
  const demoHtml = renderPage(sale);
  assert.doesNotMatch(demoHtml, /pay\.example\.com/);
  assert.doesNotMatch(demoHtml, /data-checkout-/, 'demo sale must not emit data-checkout-* attributes');
  assert.match(demoHtml, /data-note-monthly[^>]*>Monthly note</);

  const badIntervalId = structuredClone(DEFAULT_CONFIG);
  badIntervalId.conversion.sale.plans[0].pricesByInterval.weekly = { priceDisplay: '$3' };
  assert.throws(() => renderPage(badIntervalId), /Unknown billing interval "weekly"/);

  const badDefault = structuredClone(DEFAULT_CONFIG);
  badDefault.conversion.sale.defaultInterval = 'weekly';
  assert.throws(() => renderPage(badDefault), /defaultInterval "weekly"/);

  const badDisplay = structuredClone(DEFAULT_CONFIG);
  badDisplay.conversion.sale.plans[1].pricesByInterval.annual.priceDisplay = '  ';
  assert.throws(() => renderPage(badDisplay), /requires a non-empty "priceDisplay"/);

  const live = structuredClone(DEFAULT_CONFIG);
  live.mode = 'sale';
  live.conversion.sale.demo = false;
  for (const plan of live.conversion.sale.plans) {
    plan.checkoutUrl = 'https://pay.example.com/one-time';
  }
  live.conversion.sale.plans[1].pricesByInterval.monthly.checkoutUrl = 'https://pay.example.com/monthly';
  const liveHtml = renderPage(live);
  assert.match(liveHtml, /data-checkout-one_time="https:\/\/pay\.example\.com\/one-time"/);
  assert.match(liveHtml, /data-checkout-monthly="https:\/\/pay\.example\.com\/monthly"/);
  assert.match(liveHtml, /href="https:\/\/pay\.example\.com\/one-time"/);
  assert.doesNotMatch(liveHtml, /data-demo-checkout/);

  const insecure = structuredClone(live);
  insecure.conversion.sale.plans[0].pricesByInterval.annual.checkoutUrl = 'http://pay.example.com/insecure';
  assert.throws(() => renderPage(insecure), /interval "annual" requires an https:\/\/ checkoutUrl/);
});

function createPwywHarness({ demo, allowZero, minAmount, presets, amount, email, endpoint }) {
  const byId = new Map();
  const statusEl = createVmElement('div', { 'data-form-status': '' });
  const amountInput = createVmElement(
    'input',
    {
      id: 'pwyw-amount',
      name: 'amount',
      type: 'number',
      required: '',
      'data-pwyw-amount': '',
      'data-min-amount': String(minAmount),
      'data-allow-zero': allowZero ? 'true' : 'false',
      'data-error-id': 'pwyw-amount-error',
    },
    { value: String(amount) },
  );
  const emailInput = createVmElement(
    'input',
    {
      id: 'pwyw-email',
      name: 'email',
      type: 'email',
      required: '',
      'data-error-id': 'pwyw-email-error',
    },
    { value: email },
  );
  const amountError = createVmElement('p', { id: 'pwyw-amount-error' });
  const emailError = createVmElement('p', { id: 'pwyw-email-error' });
  byId.set('pwyw-amount-error', amountError);
  byId.set('pwyw-email-error', emailError);

  const submitAttrs = {
    type: 'submit',
    'data-pwyw-submit': '',
    'data-cta-label': 'Continue to checkout',
    'data-free-cta-label': 'Get it free ($0)',
  };
  if (demo) submitAttrs['data-demo-submit'] = '';
  const submitBtn = createVmElement('button', submitAttrs, { disabled: demo });

  const presetEls = presets.map((value) =>
    createVmElement('button', {
      type: 'button',
      'data-pwyw-preset': '',
      'data-amount': String(value),
      'aria-pressed': value === Number(amount) ? 'true' : 'false',
    }),
  );

  const form = createVmElement(
    'form',
    {
      'data-lp-form': '',
      'data-lp-pwyw': '',
      'data-demo': demo ? 'true' : 'false',
      ...(endpoint ? { action: endpoint } : {}),
    },
    {
      querySelector: (sel) => {
        if (sel === '[data-form-status]') return statusEl;
        if (sel === '[data-pwyw-amount]') return amountInput;
        if (sel === '[data-pwyw-submit]') return submitBtn;
        return null;
      },
      querySelectorAll: (sel) => {
        if (sel === 'input, select, textarea') return [amountInput, emailInput];
        if (sel === '[data-pwyw-preset]') return presetEls;
        if (sel === '[data-demo-submit]') return demo ? [submitBtn] : [];
        return [];
      },
    },
  );

  return { form, byId, statusEl, amountInput, emailInput, amountError, emailError, submitBtn, presetEls };
}

function runLandingScript(scriptSrc, harness) {
  const doc = {
    documentElement: createVmElement('html', { 'data-scheme-preference': 'light' }),
    getElementById: (id) => harness.byId.get(id) || null,
    querySelector: () => null,
    querySelectorAll: (sel) => {
      if (sel === 'form[data-lp-form]') return [harness.form];
      if (sel === 'form[data-lp-pwyw]') return [harness.form];
      return [];
    },
  };
  vm.runInNewContext(scriptSrc, {
    document: doc,
    window: { localStorage: { setItem: () => {} }, setTimeout: () => {} },
    navigator: {},
    URL,
  });
}

test('landing.js drives PWYW presets, free CTA label, and demo submit blocking', async () => {
  const scriptSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');

  const demo = createPwywHarness({
    demo: true,
    allowZero: true,
    minAmount: 0,
    presets: [0, 15, 29, 79],
    amount: 29,
    email: 'valid@example.com',
  });
  runLandingScript(scriptSrc, demo);

  assert.equal(demo.form.noValidate, true, 'PWYW form must enable custom validation');
  assert.equal(demo.submitBtn.disabled, false, 'demo submit must be enabled by JS');
  assert.equal(demo.submitBtn.textContent, 'Continue to checkout');
  assert.equal(demo.presetEls[0].getAttribute('aria-pressed'), 'false');
  assert.equal(demo.presetEls[2].getAttribute('aria-pressed'), 'true', 'suggested amount must be preselected');

  // Free preset swaps the CTA label and syncs aria-pressed.
  demo.presetEls[0].dispatch('click');
  assert.equal(demo.amountInput.value, '0');
  assert.equal(demo.presetEls[0].getAttribute('aria-pressed'), 'true');
  assert.equal(demo.presetEls[2].getAttribute('aria-pressed'), 'false');
  assert.equal(demo.submitBtn.textContent, 'Get it free ($0)');

  // Typing a custom amount restores the paid CTA label.
  demo.amountInput.value = '15';
  demo.amountInput.dispatch('input');
  assert.equal(demo.presetEls[1].getAttribute('aria-pressed'), 'true');
  assert.equal(demo.submitBtn.textContent, 'Continue to checkout');

  // Demo submit must be blocked and must never claim data was sent.
  const demoEvt = demo.form.dispatch('submit');
  assert.equal(demoEvt.defaultPrevented, true, 'demo PWYW submit must call preventDefault');
  assert.match(demo.statusEl.textContent, /NOTHING was sent or saved/);

  const live = createPwywHarness({
    demo: false,
    allowZero: false,
    minAmount: 10,
    presets: [10, 30],
    amount: 0,
    email: 'valid@example.com',
    endpoint: '/checkout/public',
  });
  runLandingScript(scriptSrc, live);

  live.amountInput.value = '0';
  const zeroEvt = live.form.dispatch('submit');
  assert.equal(zeroEvt.defaultPrevented, true, 'allowZero=false must reject 0');
  assert.equal(live.amountInput.getAttribute('aria-invalid'), 'true');
  assert.match(live.amountError.textContent, /no free option/i);
  assert.equal(live.amountInput.focused, true);

  live.amountInput.value = '5';
  live.form.dispatch('submit');
  assert.match(live.amountError.textContent, /at least 10/);

  live.amountInput.value = '-5';
  live.form.dispatch('submit');
  assert.match(live.amountError.textContent, /0 or more/);

  live.amountInput.value = 'abc';
  live.form.dispatch('submit');
  assert.match(live.amountError.textContent, /numeric amount/);

  live.amountInput.value = '10';
  const liveEvt = live.form.dispatch('submit');
  assert.equal(liveEvt.defaultPrevented, false, 'valid live PWYW submit must allow native POST');
  assert.equal(live.amountInput.getAttribute('aria-invalid'), null);
  assert.equal(live.amountError.textContent, '');
});

test('landing.js billing toggle updates prices, ARIA state, and live checkout href', async () => {
  const scriptSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');
  const IDs = ['one_time', 'monthly', 'annual'];

  const statusEl = createVmElement('p', { 'data-billing-status': '' });
  const intervalInput = createVmElement('input', { 'data-pwyw-interval-input': '' }, { value: 'one_time' });
  const presetGroupOneTime = createVmElement('span', { 'data-pwyw-preset-group': 'one_time' });
  const presetGroupMonthly = createVmElement('span', { 'data-pwyw-preset-group': 'monthly' }, { hidden: true });

  const cta = createVmElement('a', { href: '#demo-checkout-status', 'data-plan-cta': '' });
  const priceNodes = {};
  const cycleNodes = {};
  for (const id of IDs) {
    priceNodes[id] = createVmElement('span', { [`data-price-${id}`]: '' }, { hidden: id !== 'one_time' });
    cycleNodes[id] = createVmElement('span', { [`data-cycle-${id}`]: '' }, { hidden: id !== 'one_time' });
  }
  const noteMonthly = createVmElement('p', { 'data-note-monthly': '' }, { hidden: true });

  const card = createVmElement(
    'article',
    {
      'data-plan-card': '',
      'data-plan-id': 'team',
      'data-checkout-one_time': 'http://insecure.example/one-time',
      'data-checkout-monthly': 'https://pay.example.com/monthly',
      'data-checkout-annual': 'javascript:alert(1)',
    },
    {
      querySelector: (sel) => {
        if (sel === '[data-plan-cta]') return cta;
        if (sel === '[data-note-monthly]') return noteMonthly;
        for (const id of IDs) {
          if (sel === `[data-price-${id}]`) return priceNodes[id];
          if (sel === `[data-cycle-${id}]`) return cycleNodes[id];
        }
        return null;
      },
    },
  );

  const buttons = IDs.map((id, index) =>
    createVmElement(
      'button',
      {
        type: 'button',
        role: 'radio',
        'data-billing-interval': id,
        'aria-checked': index === 0 ? 'true' : 'false',
        tabindex: index === 0 ? '0' : '-1',
      },
      { textContent: id },
    ),
  );

  const group = createVmElement(
    'div',
    { 'data-billing-toggle': '', role: 'radiogroup' },
    {
      querySelectorAll: (sel) => (sel === '[data-billing-interval]' ? buttons : []),
    },
  );

  const scope = createVmElement(
    'div',
    { class: 'conversion-shell' },
    {
      querySelector: (sel) => {
        if (sel === '[data-billing-status]') return statusEl;
        if (sel === '[data-pwyw-interval-input]') return intervalInput;
        return null;
      },
      querySelectorAll: (sel) => {
        if (sel === '[data-plan-card]') return [card];
        if (sel === '[data-pwyw-preset-group]') return [presetGroupOneTime, presetGroupMonthly];
        return [];
      },
    },
  );
  group.closest = (sel) => (sel === '.conversion-shell' ? scope : null);
  group.parentNode = scope;

  const doc = {
    documentElement: createVmElement('html', { 'data-scheme-preference': 'light' }),
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: (sel) => (sel === '[data-billing-toggle]' ? [group] : []),
  };

  vm.runInNewContext(scriptSrc, {
    document: doc,
    window: { localStorage: { setItem: () => {} }, setTimeout: () => {} },
    navigator: {},
    URL,
  });

  buttons[1].dispatch('click');
  assert.equal(buttons[1].getAttribute('aria-checked'), 'true');
  assert.equal(buttons[0].getAttribute('aria-checked'), 'false');
  assert.equal(buttons[1].getAttribute('tabindex'), '0');
  assert.equal(buttons[0].getAttribute('tabindex'), '-1');
  assert.equal(priceNodes.monthly.hidden, false, 'monthly price must become visible');
  assert.equal(priceNodes.one_time.hidden, true);
  assert.equal(cycleNodes.monthly.hidden, false);
  assert.equal(noteMonthly.hidden, false);
  assert.equal(cta.getAttribute('href'), 'https://pay.example.com/monthly');
  assert.equal(statusEl.textContent, 'Billing interval: monthly');
  assert.equal(intervalInput.value, 'monthly');
  assert.equal(presetGroupMonthly.hidden, false);
  assert.equal(presetGroupOneTime.hidden, true);

  // Roving keyboard: ArrowRight moves to annual and must not adopt a javascript: URL.
  const rightEvt = buttons[1].dispatch('keydown', { key: 'ArrowRight' });
  assert.equal(rightEvt.defaultPrevented, true);
  assert.equal(buttons[2].getAttribute('aria-checked'), 'true');
  assert.equal(buttons[2].focused, true);
  assert.equal(priceNodes.annual.hidden, false);
  assert.equal(priceNodes.monthly.hidden, true);
  assert.equal(cta.getAttribute('href'), 'https://pay.example.com/monthly', 'unsafe scheme must be ignored');

  // Home jumps to the first radio.
  const homeEvt = buttons[2].dispatch('keydown', { key: 'Home' });
  assert.equal(homeEvt.defaultPrevented, true);
  assert.equal(buttons[0].getAttribute('aria-checked'), 'true');
  assert.equal(buttons[0].focused, true);

  // Plain http:// must never be adopted as a live checkout href.
  buttons[0].dispatch('click');
  assert.equal(cta.getAttribute('href'), 'https://pay.example.com/monthly');
  assert.equal(statusEl.textContent, 'Billing interval: one_time');

  // End jumps to the last radio without rewriting the href.
  buttons[0].dispatch('keydown', { key: 'End' });
  assert.equal(buttons[2].getAttribute('aria-checked'), 'true');
  assert.equal(cta.getAttribute('href'), 'https://pay.example.com/monthly');
});

test('review regressions: PWYW min=0 with allowZero, human aria-labels, partial sale intervals, and preset error clear', async () => {
  // 1. allowZero: true + minAmount: 5 must emit HTML5 min="0" and data-min-amount="5",
  // and preset group aria-label must use the human label instead of raw id.
  const pwywCfg = structuredClone(DEFAULT_CONFIG);
  pwywCfg.mode = 'pwyw';
  pwywCfg.conversion.pwyw.allowZero = true;
  pwywCfg.conversion.pwyw.minAmount = 5;
  pwywCfg.conversion.pwyw.suggestedAmount = 0;
  pwywCfg.conversion.pwyw.presets = [0, 5, 15];
  pwywCfg.conversion.pwyw.presetsByInterval = {
    one_time: [0, 5, 15],
    monthly: [0, 5, 10],
    annual: [0, 50, 100],
  };
  const pwywHtml = renderPage(pwywCfg);
  assert.match(pwywHtml, /id="pwyw-amount"[^>]*\bmin="0"/);
  assert.match(pwywHtml, /id="pwyw-amount"[^>]*data-min-amount="5"/);
  assert.match(pwywHtml, /aria-label="Suggested amounts \(One-time\)"/);
  assert.doesNotMatch(pwywHtml, /aria-label="Suggested amounts \(one_time\)"/);

  // 2. Partial pricesByInterval must keep all sale.pricingIntervals in sync and fall back cleanly.
  const partialSaleLive = structuredClone(DEFAULT_CONFIG);
  partialSaleLive.mode = 'sale';
  partialSaleLive.conversion.sale.demo = false;
  partialSaleLive.conversion.sale.pricingIntervals = [
    { id: 'one_time', label: 'One-time' },
    { id: 'monthly', label: 'Monthly' },
  ];
  partialSaleLive.conversion.sale.defaultInterval = 'one_time';
  partialSaleLive.conversion.sale.plans = [
    {
      id: 'starter',
      name: 'Starter',
      priceDisplay: '$99',
      billingCycle: 'one-time',
      summary: 'Base offer',
      features: ['Source code'],
      ctaLabel: 'Buy',
      checkoutUrl: 'https://pay.example.com/one-time',
      pricesByInterval: {
        monthly: {
          priceDisplay: '$19',
          billingCycle: 'per month',
          checkoutUrl: 'https://pay.example.com/monthly',
        },
      },
    },
  ];
  const liveSaleHtml = renderPage(partialSaleLive);
  assert.match(liveSaleHtml, /data-price-one_time>\$99<\/span>/);
  assert.match(liveSaleHtml, /data-price-monthly hidden>\$19<\/span>/);
  assert.match(liveSaleHtml, /data-checkout-one_time="https:\/\/pay\.example\.com\/one-time"/);
  assert.match(liveSaleHtml, /data-checkout-monthly="https:\/\/pay\.example\.com\/monthly"/);
  assert.match(liveSaleHtml, /href="https:\/\/pay\.example\.com\/one-time"[^>]*data-plan-cta/);

  const partialSaleDemo = structuredClone(partialSaleLive);
  partialSaleDemo.conversion.sale.demo = true;
  const demoSaleHtml = renderPage(partialSaleDemo);
  assert.doesNotMatch(demoSaleHtml, /data-checkout-/);
  assert.doesNotMatch(demoSaleHtml, /pay\.example\.com/);

  // 3. Clicking a PWYW preset clears prior aria-invalid and error message.
  const scriptSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');
  const amountErr = createVmElement('p', { id: 'pwyw-amount-error' });
  amountErr.textContent = 'Enter a valid amount.';
  const amountInput = createVmElement(
    'input',
    {
      type: 'number',
      'data-pwyw-amount': '',
      'data-min-amount': '5',
      'data-allow-zero': 'true',
      'data-error-id': 'pwyw-amount-error',
      'aria-invalid': 'true',
    },
    { value: '2' },
  );
  const presetBtn = createVmElement('button', {
    type: 'button',
    'data-pwyw-preset': '',
    'data-amount': '15',
    'aria-pressed': 'false',
  });
  const submitBtn = createVmElement('button', {
    type: 'submit',
    'data-pwyw-submit': '',
    'data-cta-label': 'Continue',
    'data-free-cta-label': 'Get free',
  });
  const pwywForm = createVmElement(
    'form',
    { 'data-lp-form': '', 'data-lp-pwyw': '', 'data-demo': 'true' },
    {
      querySelector: (sel) => {
        if (sel === '[data-pwyw-amount]') return amountInput;
        if (sel === '[data-pwyw-submit]') return submitBtn;
        return null;
      },
      querySelectorAll: (sel) => (sel === '[data-pwyw-preset]' ? [presetBtn] : []),
    },
  );
  const doc = {
    documentElement: createVmElement('html', { 'data-scheme-preference': 'light' }),
    getElementById: (id) => (id === 'pwyw-amount-error' ? amountErr : null),
    querySelector: () => null,
    querySelectorAll: (sel) => (sel === 'form[data-lp-pwyw]' ? [pwywForm] : []),
  };
  vm.runInNewContext(scriptSrc, {
    document: doc,
    window: { localStorage: { setItem: () => {} }, setTimeout: () => {} },
    navigator: {},
    URL,
  });

  presetBtn.dispatch('click');
  assert.equal(amountInput.value, '15');
  assert.equal(amountInput.getAttribute('aria-invalid'), null, 'preset click must clear aria-invalid');
  assert.equal(amountErr.textContent, '', 'preset click must clear prior error message');
});

test('renderPage emits theme-accurate meta theme-color for every theme and defaultScheme', () => {
  const expected = {
    precision: { light: '#f6f8fc', dark: '#05070e' },
    editorial: { light: '#f7f5f0', dark: '#131210' },
    playful: { light: '#faf8f4', dark: '#141210' },
  };

  for (const theme of VALID_THEMES) {
    const lightCfg = structuredClone(DEFAULT_CONFIG);
    lightCfg.theme = theme;
    lightCfg.defaultScheme = 'light';
    const lightHtml = renderPage(lightCfg);
    const lightTags = lightHtml.match(/<meta\s+name="theme-color"[^>]*>/gi) || [];
    assert.equal(lightTags.length, 1, `${theme}/light must emit a single theme-color tag`);
    assert.equal(
      lightTags[0],
      `<meta name="theme-color" content="${expected[theme].light}">`,
      `${theme}/light theme-color mismatch`,
    );

    const darkCfg = structuredClone(DEFAULT_CONFIG);
    darkCfg.theme = theme;
    darkCfg.defaultScheme = 'dark';
    const darkHtml = renderPage(darkCfg);
    const darkTags = darkHtml.match(/<meta\s+name="theme-color"[^>]*>/gi) || [];
    assert.equal(darkTags.length, 1, `${theme}/dark must emit a single theme-color tag`);
    assert.equal(
      darkTags[0],
      `<meta name="theme-color" content="${expected[theme].dark}">`,
      `${theme}/dark theme-color mismatch`,
    );

    const systemCfg = structuredClone(DEFAULT_CONFIG);
    systemCfg.theme = theme;
    systemCfg.defaultScheme = 'system';
    const systemHtml = renderPage(systemCfg);
    const systemTags = systemHtml.match(/<meta\s+name="theme-color"[^>]*>/gi) || [];
    assert.equal(systemTags.length, 2, `${theme}/system must emit media-scoped light and dark tags`);
    assert.equal(
      systemTags[0],
      `<meta name="theme-color" content="${expected[theme].light}" media="(prefers-color-scheme: light)">`,
      `${theme}/system light tag mismatch`,
    );
    assert.equal(
      systemTags[1],
      `<meta name="theme-color" content="${expected[theme].dark}" media="(prefers-color-scheme: dark)">`,
      `${theme}/system dark tag mismatch`,
    );
    assertStrictCspAndNoExternalAssets(systemHtml, `${theme}/system theme-color`);
  }
});

test('theme-init.js and landing.js sync a single theme-color meta and root backgroundColor', async () => {
  const initSrc = await readFile(path.join(MODULE_DIR, 'src', 'theme-init.js'), 'utf8');
  const landingSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');

  function makeDom({ theme, defaultScheme, preference, initialMetas }) {
    const classes = new Set();
    const root = createVmElement('html', {
      'data-lp-theme': theme,
      'data-default-scheme': defaultScheme,
      ...(preference ? { 'data-scheme-preference': preference } : {}),
    });
    root.classList = {
      contains: (cls) => classes.has(cls),
      toggle: (cls, force) => {
        if (force) classes.add(cls);
        else classes.delete(cls);
      },
    };
    const metas = initialMetas.map((attrs) => {
      const m = createVmElement('meta', attrs);
      m.remove = () => {
        const idx = metas.indexOf(m);
        if (idx >= 0) metas.splice(idx, 1);
      };
      return m;
    });
    const head = {
      querySelectorAll: (sel) => (sel === 'meta[name="theme-color"]' ? [...metas] : []),
      appendChild: (el) => {
        el.remove = () => {
          const idx = metas.indexOf(el);
          if (idx >= 0) metas.splice(idx, 1);
        };
        metas.push(el);
        return el;
      },
    };
    const doc = {
      documentElement: root,
      head,
      createElement: (tag) => createVmElement(tag),
      getElementById: () => null,
      querySelector: () => null,
      querySelectorAll: () => [],
    };
    return { root, metas, doc };
  }

  // 1. theme-init.js consolidates media-scoped duplicates for editorial dark
  const initDom = makeDom({
    theme: 'editorial',
    defaultScheme: 'system',
    initialMetas: [
      { name: 'theme-color', content: '#f7f5f0', media: '(prefers-color-scheme: light)' },
      { name: 'theme-color', content: '#131210', media: '(prefers-color-scheme: dark)' },
    ],
  });
  vm.runInNewContext(initSrc, {
    document: initDom.doc,
    window: {
      localStorage: { getItem: () => 'dark' },
      matchMedia: () => ({ matches: false }),
    },
  });
  assert.equal(initDom.root.style.backgroundColor, '#131210');
  assert.equal(initDom.metas.length, 1, 'theme-init.js must remove duplicate theme-color tags');
  assert.equal(initDom.metas[0].getAttribute('content'), '#131210');
  assert.equal(initDom.metas[0].getAttribute('media'), null);

  // 2. landing.js updates backgroundColor and meta when toggling scheme for playful
  const toggleBtn = createVmElement('button', { 'data-scheme-toggle': '' });
  const toggleDom = makeDom({
    theme: 'playful',
    defaultScheme: 'light',
    preference: 'light',
    initialMetas: [
      { name: 'theme-color', content: '#faf8f4', media: '(prefers-color-scheme: light)' },
      { name: 'theme-color', content: '#141210', media: '(prefers-color-scheme: dark)' },
    ],
  });
  toggleDom.doc.querySelectorAll = (sel) => (sel === '[data-scheme-toggle]' ? [toggleBtn] : []);

  vm.runInNewContext(landingSrc, {
    document: toggleDom.doc,
    window: {
      localStorage: { setItem: () => {} },
      matchMedia: () => ({ matches: false, addEventListener: () => {} }),
      setTimeout: () => {},
    },
    navigator: {},
    URL,
  });
  assert.equal(toggleDom.root.style.backgroundColor, '#faf8f4');
  assert.equal(toggleDom.metas.length, 1);
  assert.equal(toggleDom.metas[0].getAttribute('content'), '#faf8f4');
  assert.equal(toggleDom.metas[0].getAttribute('media'), null);

  toggleBtn.dispatch('click');
  assert.equal(toggleDom.root.style.backgroundColor, '#141210');
  assert.equal(toggleDom.metas.length, 1);
  assert.equal(toggleDom.metas[0].getAttribute('content'), '#141210');
  assert.equal(toggleDom.metas[0].getAttribute('media'), null);

  // 3. landing.js creates meta if head had none (precision dark)
  const emptyDom = makeDom({
    theme: 'precision',
    defaultScheme: 'dark',
    preference: 'dark',
    initialMetas: [],
  });
  vm.runInNewContext(landingSrc, {
    document: emptyDom.doc,
    window: {
      localStorage: { setItem: () => {} },
      matchMedia: () => ({ matches: true, addEventListener: () => {} }),
      setTimeout: () => {},
    },
    navigator: {},
    URL,
  });
  assert.equal(emptyDom.root.style.backgroundColor, '#05070e');
  assert.equal(emptyDom.metas.length, 1);
  assert.equal(emptyDom.metas[0].getAttribute('content'), '#05070e');
});

test('hero microcopyByMode resolves pwyw click trigger across themes and preserves other modes', () => {
  const expectedDefaultByTheme = {
    precision: 'MIT licensed · PostgreSQL 17 · Pure-Rust TLS',
    editorial: 'Plain Rust &amp; Inertia source. Zero runtime plugins. Zero cloud lock-in.',
    playful: 'MIT license · Docker-ready · Zero SaaS tax',
  };

  for (const theme of VALID_THEMES) {
    const pwywCfg = structuredClone(DEFAULT_CONFIG);
    pwywCfg.theme = theme;
    pwywCfg.mode = 'pwyw';
    const pwywHtml = renderPage(pwywCfg);
    assert.match(
      pwywHtml,
      /<p class="hero-micro">Start from \$0 · No credit card · MIT source-owned<\/p>/,
      `${theme}/pwyw must render microcopyByMode.pwyw`,
    );

    for (const mode of ['waitlist', 'lead', 'sale']) {
      const cfg = structuredClone(DEFAULT_CONFIG);
      cfg.theme = theme;
      cfg.mode = mode;
      const html = renderPage(cfg);
      assert.ok(
        html.includes(`<p class="hero-micro">${expectedDefaultByTheme[theme]}</p>`),
        `${theme}/${mode} must keep its existing theme microcopy`,
      );
    }
  }

  // Theme-level microcopyByMode overrides hero.default.microcopyByMode
  const overrideCfg = structuredClone(DEFAULT_CONFIG);
  overrideCfg.theme = 'precision';
  overrideCfg.mode = 'pwyw';
  overrideCfg.hero.byTheme.precision.microcopyByMode = {
    pwyw: 'Pay $0 to evaluate · Full source owned',
  };
  const overrideHtml = renderPage(overrideCfg);
  assert.match(
    overrideHtml,
    /<p class="hero-micro">Pay \$0 to evaluate · Full source owned<\/p>/,
  );
});

test('headerCtaLabel overrides mode default with HTML escaping and preserves fallback when blank', () => {
  const customCfg = structuredClone(DEFAULT_CONFIG);
  customCfg.theme = 'precision';
  customCfg.mode = 'pwyw';
  customCfg.headerCtaLabel = '  Escolher meu preço <agora> & já  ';
  const customHtml = renderPage(customCfg);
  assert.match(
    customHtml,
    /<a class="btn btn-primary header-cta" href="#conversion">Escolher meu preço &lt;agora&gt; &amp; já<\/a>/,
  );

  for (const blank of [undefined, '', '   ']) {
    const fallbackCfg = structuredClone(DEFAULT_CONFIG);
    fallbackCfg.theme = 'precision';
    fallbackCfg.mode = 'pwyw';
    if (blank === undefined) {
      delete fallbackCfg.headerCtaLabel;
    } else {
      fallbackCfg.headerCtaLabel = blank;
    }
    const fallbackHtml = renderPage(fallbackCfg);
    assert.match(
      fallbackHtml,
      /<a class="btn btn-primary header-cta" href="#conversion">Choose your price<\/a>/,
    );
  }
});

// ---------------------------------------------------------------------------
// W4-B: Consent-gated analytics (GA4, PostHog, Plausible, Umami, Custom)
// ---------------------------------------------------------------------------

function flushMicrotasks(ticks = 6) {
  let p = Promise.resolve();
  for (let i = 0; i < ticks; i += 1) {
    p = p.then(() => {});
  }
  return p;
}

function createAnalyticsHarness({
  lang = 'en',
  mode = 'sale',
  htmlAttrs = {},
  fetchImpl = null,
  storageSeed = {},
  location = { protocol: 'https:', origin: 'https://example.com', pathname: '/pricing', search: '?email=leak@example.com', hash: '#top' },
  extraWindow = {},
  domElements = {},
} = {}) {
  const storage = new Map(Object.entries(storageSeed));
  const cookies = [];

  const root = createVmElement('html', {
    lang,
    'data-lp-theme': 'precision',
    'data-lp-mode': mode,
    'data-default-scheme': 'light',
    'data-scheme-preference': 'light',
    ...htmlAttrs,
  });

  function wireNode(el) {
    if (!el.children) el.children = [];
    el.parentNode = null;
    if (!el.appendChild) {
      el.appendChild = (child) => {
        child.parentNode = el;
        el.children.push(child);
        return child;
      };
    }
    if (!el.removeChild) {
      el.removeChild = (child) => {
        const idx = el.children.indexOf(child);
        if (idx >= 0) el.children.splice(idx, 1);
        child.parentNode = null;
      };
    }
    if (!el.remove) {
      el.remove = () => {
        if (el.parentNode) el.parentNode.removeChild(el);
      };
    }
    return el;
  }

  function findByAttr(nodes, attrName) {
    for (const node of nodes) {
      if (node.hasAttribute && node.hasAttribute(attrName)) return node;
      if (node.children) {
        const found = findByAttr(node.children, attrName);
        if (found) return found;
      }
    }
    return null;
  }

  function findAllBySelector(sel) {
    if (domElements[sel]) return domElements[sel];
    if (sel === '[data-consent-bar]') {
      const bar = findByAttr(bodyChildren, 'data-consent-bar');
      return bar ? [bar] : [];
    }
    if (sel === 'script[data-lrk-telemetry="analytics"]') {
      return headChildren.filter((el) => el.tagName === 'SCRIPT' && el.getAttribute('data-lrk-telemetry') === 'analytics');
    }
    return [];
  }

  const head = wireNode(createVmElement('head'));
  const headChildren = head.children;
  head.querySelectorAll = (sel) => (sel === 'meta[name="theme-color"]' ? [] : []);

  const body = wireNode(createVmElement('body'));
  const bodyChildren = body.children;

  let cookieValue = '';
  const doc = {
    documentElement: root,
    head,
    body,
    get cookie() {
      return cookieValue;
    },
    set cookie(val) {
      cookieValue = String(val);
      cookies.push(cookieValue);
    },
    createElement: (tag) => wireNode(createVmElement(tag)),
    getElementById: (id) => domElements[`#${id}`] ?? null,
    querySelector: (sel) => {
      const list = findAllBySelector(sel);
      return list[0] ?? null;
    },
    querySelectorAll: (sel) => findAllBySelector(sel),
  };

  const win = {
    location,
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
    },
    matchMedia: () => ({ matches: false, addEventListener: () => {} }),
    setTimeout: () => {},
    ...(fetchImpl ? { fetch: fetchImpl } : {}),
    ...extraWindow,
  };

  return {
    root,
    doc,
    win,
    storage,
    headChildren,
    bodyChildren,
    cookies,
    getConsentBar: () => findByAttr(bodyChildren, 'data-consent-bar'),
    getAcceptBtn: () => findByAttr(bodyChildren, 'data-consent-accept'),
    getDeclineBtn: () => findByAttr(bodyChildren, 'data-consent-decline'),
    getAnalyticsScripts: () =>
      headChildren.filter((el) => el.tagName === 'SCRIPT' && el.getAttribute('data-lrk-telemetry') === 'analytics'),
  };
}

test('validateConfig validates optional analytics configs for all providers and rejects unsafe values', () => {
  // Absent analytics stays valid (backwards compatible)
  const base = structuredClone(DEFAULT_CONFIG);
  delete base.analytics;
  assert.doesNotThrow(() => validateConfig(base));

  // Valid configs for all 5 providers + none + google_analytics alias
  const validAnalytics = [
    { provider: 'none' },
    { provider: 'none', configEndpoint: '/telemetry/config.json' },
    { provider: 'ga4', siteId: 'G-ABCD1234', policyVersion: '2026-12' },
    { provider: 'google_analytics', siteId: 'G-ZYX987654' },
    { provider: 'plausible', siteId: 'example.com' },
    { provider: 'plausible', siteId: 'example.com', scriptUrl: 'https://stats.example.com/js/script.js' },
    { provider: 'umami', siteId: 'site-uuid-123', scriptUrl: 'https://umami.example.com/script.js' },
    { provider: 'posthog', siteId: 'phc_abc123', apiHost: 'https://us.i.posthog.com' },
    { provider: 'posthog', siteId: 'phc_abc123', apiHost: 'https://ph.example.com:8443' },
    { provider: 'posthog', scriptUrl: 'https://cdn.example.com/posthog.js' },
    { provider: 'custom', scriptUrl: 'https://cdn.example.com/analytics.js' },
  ];
  for (const analytics of validAnalytics) {
    const cfg = structuredClone(DEFAULT_CONFIG);
    cfg.analytics = analytics;
    assert.doesNotThrow(() => validateConfig(cfg), `Expected valid analytics: ${JSON.stringify(analytics)}`);
  }

  // Invalid configs must throw
  const invalidAnalytics = [
    'ga4',
    { provider: 'mixpanel' },
    { provider: 'ga4' },
    { provider: 'ga4', siteId: 'UA-12345-1' },
    { provider: 'ga4', siteId: 'G-12' },
    { provider: 'plausible' },
    { provider: 'plausible', siteId: '   ' },
    { provider: 'umami', siteId: 'abc' },
    { provider: 'umami', scriptUrl: 'https://umami.example.com/script.js' },
    { provider: 'umami', siteId: 'abc', scriptUrl: 'http://umami.example.com/script.js' },
    { provider: 'posthog' },
    { provider: 'custom', scriptUrl: 'http://cdn.example.com/a.js' },
    { provider: 'custom', scriptUrl: 'https://user:pass@cdn.example.com/a.js' },
    { provider: 'custom', scriptUrl: 'https://cdn.example.com/a b.js' },
    { provider: 'custom', scriptUrl: 'https://cdn.example.com/a\nb.js' },
    { provider: 'posthog', siteId: 'phc_1', apiHost: 'https://ph.example.com/path' },
    { provider: 'posthog', siteId: 'phc_1', apiHost: 'https://ph.example.com/' },
    { provider: 'posthog', siteId: 'phc_1', apiHost: 'https://ph.example.com?a=1' },
    { provider: 'posthog', siteId: 'phc_1', apiHost: 'https://ph.example.com#frag' },
    { provider: 'posthog', siteId: 'phc_1', apiHost: 'https://u:p@ph.example.com' },
    { provider: 'none', configEndpoint: '//evil.com/config.json' },
    { provider: 'none', configEndpoint: 'https://evil.com/config.json' },
    { provider: 'none', configEndpoint: '/telemetry/config json' },
    { provider: 'none', configEndpoint: '/telemetry/config\n.json' },
    { provider: 'none', policyVersion: '' },
    { provider: 'none', policyVersion: '2026\n12' },
  ];
  for (const analytics of invalidAnalytics) {
    const cfg = structuredClone(DEFAULT_CONFIG);
    cfg.analytics = analytics;
    assert.throws(() => validateConfig(cfg), `Expected invalid analytics: ${JSON.stringify(analytics)}`);
  }
});

test('renderPage emits escaped data-analytics-* attributes with strict CSP and zero inline scripts', () => {
  // Without analytics: no data-analytics-* emitted
  const plainHtml = renderPage(DEFAULT_CONFIG);
  assert.doesNotMatch(plainHtml, /data-analytics-/);

  // provider: 'none' with configEndpoint emits only configEndpoint
  const noneCfg = structuredClone(DEFAULT_CONFIG);
  noneCfg.analytics = {
    provider: 'none',
    configEndpoint: '/custom/telemetry.json',
    policyVersion: '2026-12',
  };
  const noneHtml = renderPage(noneCfg);
  assert.match(noneHtml, /data-analytics-config-endpoint="\/custom\/telemetry\.json"/);
  assert.doesNotMatch(noneHtml, /data-analytics-provider=/);
  assert.doesNotMatch(noneHtml, /data-analytics-policy-version=/);
  assertStrictCspAndNoExternalAssets(noneHtml, 'analytics-none');

  // google_analytics normalizes to ga4 and escapes attributes safely
  const gaCfg = structuredClone(DEFAULT_CONFIG);
  gaCfg.analytics = {
    provider: 'google_analytics',
    siteId: 'G-TEST1234',
    scriptUrl: 'https://www.googletagmanager.com/gtag/js?id=G-TEST1234&x="y"',
    apiHost: 'https://analytics.example.com',
    policyVersion: 'v1"<&>',
    configEndpoint: '/telemetry/config.json',
  };
  const gaHtml = renderPage(gaCfg);
  assert.match(gaHtml, /data-analytics-provider="ga4"/);
  assert.match(gaHtml, /data-analytics-site-id="G-TEST1234"/);
  assert.match(gaHtml, /data-analytics-script-url="https:\/\/www\.googletagmanager\.com\/gtag\/js\?id=G-TEST1234&amp;x=&quot;y&quot;"/);
  assert.match(gaHtml, /data-analytics-api-host="https:\/\/analytics\.example\.com"/);
  assert.match(gaHtml, /data-analytics-policy-version="v1&quot;&lt;&amp;&gt;"/);
  assert.match(gaHtml, /data-analytics-config-endpoint="\/telemetry\/config\.json"/);
  assertStrictCspAndNoExternalAssets(gaHtml, 'analytics-ga4');
});

test('landing.js runtime telemetry flow: unconfigured, decline, accept + re-fetch + GA4 + funnel + PII strip', async () => {
  const landingSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');

  // 1. Unconfigured runtime and no static fallback -> zero banner, zero scripts
  const uncfgHarness = createAnalyticsHarness({
    fetchImpl: () =>
      Promise.resolve({
        ok: true,
        json: () =>
          Promise.resolve({
            enabled: false,
            configured: false,
            consentPolicyVersion: '2026-12',
            sentryDsn: null,
            sentryEnvironment: null,
            sentryTracesSampleRate: 0.0,
            analyticsProvider: 'none',
            analyticsScriptUrl: null,
            analyticsSiteId: null,
            analyticsApiHost: null,
          }),
      }),
  });
  vm.runInNewContext(landingSrc, { document: uncfgHarness.doc, window: uncfgHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  assert.equal(uncfgHarness.getConsentBar(), null);
  assert.equal(uncfgHarness.getAnalyticsScripts().length, 0);

  // 2. Configured runtime without consent + pt-BR copy + Essential only -> denied, zero scripts
  const declineHarness = createAnalyticsHarness({
    lang: 'pt-BR',
    fetchImpl: () =>
      Promise.resolve({
        ok: true,
        json: () =>
          Promise.resolve({
            enabled: false,
            configured: true,
            consentPolicyVersion: '2026-12',
            sentryDsn: null,
            sentryEnvironment: null,
            sentryTracesSampleRate: 0.0,
            analyticsProvider: 'none',
            analyticsScriptUrl: null,
            analyticsSiteId: null,
            analyticsApiHost: null,
          }),
      }),
  });
  vm.runInNewContext(landingSrc, { document: declineHarness.doc, window: declineHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  const ptBar = declineHarness.getConsentBar();
  assert.ok(ptBar, 'Consent bar must render when runtime is configured without saved consent');
  assert.equal(ptBar.getAttribute('role'), 'region');
  assert.equal(declineHarness.getAcceptBtn().textContent, 'Aceitar');
  assert.equal(declineHarness.getDeclineBtn().textContent, 'Somente essenciais');
  assert.equal(declineHarness.getAnalyticsScripts().length, 0);

  // Unconsented lrkTrackEvent is a safe no-op
  declineHarness.win.lrkTrackEvent('lp_cta_click', { location: 'header' });
  declineHarness.getDeclineBtn().dispatch('click');
  await flushMicrotasks();
  assert.equal(declineHarness.getConsentBar(), null);
  const savedDecline = JSON.parse(declineHarness.storage.get('lrk-telemetry-consent:2026-12'));
  assert.equal(savedDecline.essential, true);
  assert.equal(savedDecline.analytics, false);
  assert.equal(savedDecline.errorReporting, false);
  assert.equal(savedDecline.policyVersion, '2026-12');
  assert.ok(declineHarness.cookies.some((c) => c.startsWith('kit_consent=denied; Path=/; Max-Age=31536000; SameSite=Lax; Secure')));
  assert.equal(declineHarness.getAnalyticsScripts().length, 0);

  // 3. Accept flow -> saves consent, sets granted cookie, re-fetches, loads GA4, fires page_view + funnel + strips PII
  const fetchCalls = [];
  const headerCta = createVmElement('a', { class: 'btn btn-primary header-cta' });
  const heroPrimary = createVmElement('a', { class: 'btn btn-stage-primary' });
  const heroSecondary = createVmElement('a', { class: 'btn btn-stage-ghost' });
  const planCta = createVmElement('a', { class: 'btn btn-primary', 'data-plan-cta': '' });
  const planCard = createVmElement('article', { 'data-plan-card': '', 'data-plan-id': 'pro' });
  const billingChecked = createVmElement('button', { 'data-billing-interval': 'annual', 'aria-checked': 'true' });
  const convShell = createVmElement('div', { class: 'conversion-shell' }, {
    querySelector: (sel) =>
      sel === '[data-billing-toggle] [data-billing-interval][aria-checked="true"]' ? billingChecked : null,
  });
  planCard.closest = (sel) => (sel === '.conversion-shell' ? convShell : sel === '[data-plan-card]' ? planCard : null);
  planCta.closest = (sel) => (sel === '[data-plan-card]' ? planCard : sel === '.conversion-shell' ? convShell : null);

  const acceptHarness = createAnalyticsHarness({
    lang: 'en',
    mode: 'sale',
    location: {
      protocol: 'https:',
      origin: 'https://example.com',
      pathname: '/checkout/public/thanks/secret_tok_999',
      search: '?email=user@example.com',
      hash: '#done',
    },
    domElements: {
      '.header-cta': [headerCta],
      '.hero-actions a': [heroPrimary, heroSecondary],
      '[data-plan-cta]': [planCta],
    },
    fetchImpl: (url, opts) => {
      fetchCalls.push({ url, opts });
      if (fetchCalls.length === 1) {
        return Promise.resolve({
          ok: true,
          json: () =>
            Promise.resolve({
              enabled: false,
              configured: true,
              consentPolicyVersion: '2026-12',
              sentryDsn: null,
              sentryEnvironment: null,
              sentryTracesSampleRate: 0.0,
              analyticsProvider: 'none',
              analyticsScriptUrl: null,
              analyticsSiteId: null,
              analyticsApiHost: null,
            }),
        });
      }
      return Promise.resolve({
        ok: true,
        json: () =>
          Promise.resolve({
            enabled: true,
            configured: true,
            consentPolicyVersion: '2026-12',
            sentryDsn: null,
            sentryEnvironment: null,
            sentryTracesSampleRate: 0.0,
            analyticsProvider: 'ga4',
            analyticsScriptUrl: null,
            analyticsSiteId: 'G-TEST1234',
            analyticsApiHost: null,
          }),
      });
    },
  });
  vm.runInNewContext(landingSrc, { document: acceptHarness.doc, window: acceptHarness.win, navigator: {}, URL });
  await flushMicrotasks();

  assert.equal(acceptHarness.getAcceptBtn().textContent, 'Accept');
  assert.equal(acceptHarness.getDeclineBtn().textContent, 'Essential only');
  // Unconsented click must NOT be queued or sent
  headerCta.dispatch('click');
  assert.equal(acceptHarness.win.dataLayer, undefined);

  acceptHarness.getAcceptBtn().dispatch('click');
  await flushMicrotasks(12);

  assert.equal(fetchCalls.length, 2, 'Accept must re-fetch runtime config');
  assert.equal(fetchCalls[0].url, '/telemetry/config.json');
  assert.equal(fetchCalls[0].opts.credentials, 'same-origin');
  assert.equal(fetchCalls[1].opts.credentials, 'same-origin');
  assert.equal(acceptHarness.getConsentBar(), null);
  const savedAccept = JSON.parse(acceptHarness.storage.get('lrk-telemetry-consent:2026-12'));
  assert.equal(savedAccept.analytics, true);
  assert.equal(savedAccept.errorReporting, true);
  assert.ok(acceptHarness.cookies.some((c) => c.startsWith('kit_consent=granted; Path=/; Max-Age=31536000; SameSite=Lax; Secure')));

  const scripts = acceptHarness.getAnalyticsScripts();
  assert.equal(scripts.length, 1);
  assert.equal(scripts[0].src, 'https://www.googletagmanager.com/gtag/js?id=G-TEST1234');

  const dl = acceptHarness.win.dataLayer.map((args) => Array.from(args));
  const plain = (v) => JSON.parse(JSON.stringify(v));
  assert.equal(dl[0][0], 'js');
  assert.deepEqual(plain(dl[1]), ['config', 'G-TEST1234', { send_page_view: false }]);
  assert.equal(dl[2][0], 'event');
  assert.equal(dl[2][1], 'page_view');
  assert.equal(dl[2][2].page_path, '/checkout/public/thanks/[redacted]');
  assert.equal(dl[2][2].page_location, 'https://example.com/checkout/public/thanks/[redacted]');

  headerCta.dispatch('click');
  heroPrimary.dispatch('click');
  heroSecondary.dispatch('click');
  planCta.dispatch('click');
  acceptHarness.win.lrkTrackEvent('custom_ev', {
    ok: true,
    count: 3,
    badNum: NaN,
    nested: { a: 1 },
    email: 'a@b.com',
    password: 'pw',
    token: 't',
    secret: 's',
    cpf: '000',
    cnpj: '00',
    tax_id: '1',
    phone: '999',
    credit_card: '4111',
    card_number: '4111',
    authorization: 'Bearer x',
    cookie: 'sid=1',
    path: '/checkout/public/thanks/tok_xyz?secret=1#h',
    longText: 'x'.repeat(250),
  });

  const events = acceptHarness.win.dataLayer.map((a) => Array.from(a)).filter((a) => a[0] === 'event');
  assert.deepEqual(plain(events[1]), ['event', 'lp_cta_click', { location: 'header', mode: 'sale' }]);
  assert.deepEqual(plain(events[2]), ['event', 'lp_cta_click', { location: 'hero_primary', mode: 'sale' }]);
  assert.deepEqual(plain(events[3]), ['event', 'lp_cta_click', { location: 'hero_secondary', mode: 'sale' }]);
  assert.deepEqual(plain(events[4]), ['event', 'lp_plan_click', { plan_id: 'pro', interval: 'annual' }]);
  assert.equal(events[5][1], 'custom_ev');
  assert.deepEqual(plain(events[5][2]), {
    ok: true,
    count: 3,
    path: '/checkout/public/thanks/[redacted]',
    longText: 'x'.repeat(200),
  });
});

test('landing.js supports PostHog, Plausible, Umami, Custom providers, form funnel events, and static 404 fallback', async () => {
  const landingSrc = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');
  const consentedSeed = {
    'lrk-telemetry-consent:2026-12': JSON.stringify({
      essential: true,
      analytics: true,
      errorReporting: true,
      policyVersion: '2026-12',
      updatedAt: '2026-12-27T00:00:00.000Z',
    }),
  };

  // PostHog: script load triggers init + $pageview + queued event flush
  const phInitCalls = [];
  const phCaptures = [];
  const phHarness = createAnalyticsHarness({
    storageSeed: consentedSeed,
    htmlAttrs: {
      'data-analytics-provider': 'posthog',
      'data-analytics-site-id': 'phc_12345',
      'data-analytics-api-host': 'https://eu.i.posthog.com',
      'data-analytics-policy-version': '2026-12',
    },
    fetchImpl: () => Promise.resolve({ ok: false, status: 404 }),
  });
  vm.runInNewContext(landingSrc, { document: phHarness.doc, window: phHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  assert.equal(phHarness.getConsentBar(), null, 'Returning consented user skips banner');
  const phScripts = phHarness.getAnalyticsScripts();
  assert.equal(phScripts.length, 1);
  assert.equal(phScripts[0].src, 'https://eu-assets.i.posthog.com/static/array.js');
  assert.equal(phScripts[0].getAttribute('data-project-key'), 'phc_12345');

  // Queue event before PostHog finishes loading
  phHarness.win.lrkTrackEvent('lp_lead_submit', { mode: 'lead', email: 'drop@me.com' });
  assert.equal(phCaptures.length, 0);

  // Simulate script load
  phHarness.win.posthog = {
    init: (key, opts) => phInitCalls.push({ key, opts }),
    capture: (ev, props) => phCaptures.push({ ev, props }),
  };
  phScripts[0].dispatch('load');
  const plain = (v) => JSON.parse(JSON.stringify(v));
  assert.deepEqual(plain(phInitCalls), [
    {
      key: 'phc_12345',
      opts: { api_host: 'https://eu.i.posthog.com', capture_pageview: false, disable_session_recording: true },
    },
  ]);
  assert.equal(phCaptures[0].ev, '$pageview');
  assert.deepEqual(plain(phCaptures[1]), { ev: 'lp_lead_submit', props: { mode: 'lead' } });

  // Plausible: data-domain + no double page_view
  const plCalls = [];
  const plHarness = createAnalyticsHarness({
    storageSeed: consentedSeed,
    htmlAttrs: {
      'data-analytics-provider': 'plausible',
      'data-analytics-site-id': 'example.com',
      'data-analytics-script-url': 'https://stats.example.com/js/script.js',
    },
    extraWindow: { plausible: (ev, opts) => plCalls.push({ ev, opts }) },
    fetchImpl: () => Promise.reject(new Error('offline')),
  });
  vm.runInNewContext(landingSrc, { document: plHarness.doc, window: plHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  const plScripts = plHarness.getAnalyticsScripts();
  assert.equal(plScripts.length, 1);
  assert.equal(plScripts[0].src, 'https://stats.example.com/js/script.js');
  assert.equal(plScripts[0].getAttribute('data-domain'), 'example.com');
  assert.equal(plCalls.length, 0, 'Plausible must not double-fire initial page_view');
  plHarness.win.lrkTrackEvent('lp_waitlist_submit', { mode: 'waitlist' });
  assert.deepEqual(plain(plCalls), [{ ev: 'lp_waitlist_submit', opts: { props: { mode: 'waitlist' } } }]);

  // Umami: data-website-id + no double page_view
  const umamiCalls = [];
  const umamiHarness = createAnalyticsHarness({
    storageSeed: consentedSeed,
    htmlAttrs: {
      'data-analytics-provider': 'umami',
      'data-analytics-site-id': 'uuid-umami-1',
      'data-analytics-script-url': 'https://umami.example.com/script.js',
    },
    extraWindow: { umami: { track: (ev, props) => umamiCalls.push({ ev, props }) } },
    fetchImpl: () => Promise.resolve({ ok: false, status: 404 }),
  });
  vm.runInNewContext(landingSrc, { document: umamiHarness.doc, window: umamiHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  const umamiScripts = umamiHarness.getAnalyticsScripts();
  assert.equal(umamiScripts.length, 1);
  assert.equal(umamiScripts[0].getAttribute('data-website-id'), 'uuid-umami-1');
  assert.equal(umamiCalls.length, 0, 'Umami must not double-fire initial page_view');
  umamiHarness.win.lrkTrackEvent('lp_pwyw_submit', { mode: 'pwyw', interval: 'monthly' });
  assert.deepEqual(plain(umamiCalls), [{ ev: 'lp_pwyw_submit', props: { mode: 'pwyw', interval: 'monthly' } }]);

  // Custom provider + form submit listeners (PWYW, lead, waitlist)
  const customCalls = [];
  const pwywForm = createVmElement('form', { 'data-lp-form': '', 'data-lp-pwyw': '', 'data-demo': 'true' }, {
    querySelector: (sel) => (sel === '[data-pwyw-interval-input]' ? { value: 'annual' } : null),
    querySelectorAll: () => [],
  });
  const customHarness = createAnalyticsHarness({
    mode: 'pwyw',
    storageSeed: consentedSeed,
    htmlAttrs: {
      'data-analytics-provider': 'custom',
      'data-analytics-script-url': 'https://cdn.example.com/custom-analytics.js',
    },
    extraWindow: { lrkAnalytics: { track: (ev, props) => customCalls.push({ ev, props }) } },
    domElements: { 'form[data-lp-form]': [pwywForm] },
    fetchImpl: () => Promise.resolve({ ok: false, status: 404 }),
  });
  vm.runInNewContext(landingSrc, { document: customHarness.doc, window: customHarness.win, navigator: {}, URL });
  await flushMicrotasks();
  assert.equal(customHarness.getAnalyticsScripts()[0].src, 'https://cdn.example.com/custom-analytics.js');
  pwywForm.dispatch('submit');
  assert.deepEqual(plain(customCalls), [{ ev: 'lp_pwyw_submit', props: { mode: 'pwyw', interval: 'annual' } }]);

  // Lead and waitlist form submit listeners
  for (const mode of ['lead', 'waitlist']) {
    const calls = [];
    const form = createVmElement('form', { 'data-lp-form': '', 'data-demo': 'true' }, {
      querySelector: () => null,
      querySelectorAll: () => [],
    });
    const h = createAnalyticsHarness({
      mode,
      storageSeed: consentedSeed,
      htmlAttrs: {
        'data-analytics-provider': 'custom',
        'data-analytics-script-url': 'https://cdn.example.com/custom-analytics.js',
      },
      extraWindow: { lrkAnalytics: { track: (ev, props) => calls.push({ ev, props }) } },
      domElements: { 'form[data-lp-form]': [form] },
      fetchImpl: () => Promise.resolve({ ok: false, status: 404 }),
    });
    vm.runInNewContext(landingSrc, { document: h.doc, window: h.win, navigator: {}, URL });
    await flushMicrotasks();
    form.dispatch('submit');
    assert.deepEqual(plain(calls), [{ ev: `lp_${mode}_submit`, props: { mode } }]);
  }
});

test('landing.js and landing.css contain no forbidden DOM sinks, eval, or transition: all', async () => {
  const js = await readFile(path.join(MODULE_DIR, 'src', 'landing.js'), 'utf8');
  const css = await readFile(path.join(MODULE_DIR, 'src', 'landing.css'), 'utf8');
  assert.doesNotMatch(js, /\b(innerHTML|outerHTML|insertAdjacentHTML|document\.write|eval)\s*[=(]/);
  assert.doesNotMatch(js, /\bnew\s+Function\b/);
  assert.doesNotMatch(css, /transition\s*:\s*all\b/i);
  assert.match(css, /\.lp-consent-bar\b/);
  assert.match(css, /transition-property:/);
});
