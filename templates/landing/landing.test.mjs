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

test('explicit --showcase emits noindex switcher and all 9 valid variants', async () => {
  await withTempDir(async (outDir) => {
    await execFileAsync(process.execPath, [BUILD_SCRIPT, outDir, '--showcase']);

    const showcaseHtml = await readFile(path.join(outDir, 'showcase', 'index.html'), 'utf8');
    assert.match(showcaseHtml, /<meta name="robots" content="noindex, nofollow">/i);
    assertStrictCspAndNoExternalAssets(showcaseHtml, 'showcase/index.html');

    const variants = await readdir(path.join(outDir, 'showcase', 'variants'));
    assert.equal(variants.length, 9, 'expected exactly 9 variant HTML files');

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
          assert.doesNotMatch(html, /Clear upfront offer|adapt for templates|Open Starter Example|Complete Kit Example/i, `${filename}: meta template copy forbidden`);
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

  function createEl(tag, attrs = {}, props = {}) {
    const attrMap = new Map(Object.entries(attrs));
    const listeners = new Map();
    return {
      tagName: tag.toUpperCase(),
      attrs: attrMap,
      listeners,
      className: '',
      textContent: '',
      focused: false,
      noValidate: false,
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
        this.focused = true;
      },
      querySelector: (sel) => (props.querySelector ? props.querySelector(sel) : null),
      querySelectorAll: (sel) => (props.querySelectorAll ? props.querySelectorAll(sel) : []),
    };
  }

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
