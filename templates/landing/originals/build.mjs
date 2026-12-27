#!/usr/bin/env node
/**
 * Standalone builder that copies the 10 curated original designs
 * (desk, press, atlas, radio, orchard, archive, pauta, barro, studio, merch)
 * into an already-compiled --showcase output directory and injects a compact
 * gallery navigation bar for all 13 designs into <outdir>/showcase/index.html.
 *
 * Usage:
 *   node templates/landing/build.mjs <outdir> --showcase
 *   node templates/landing/originals/build.mjs <outdir>
 *
 * Keeps standard --showcase builds free of broken links when originals are absent.
 */

import { cp, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ORIGINALS_DIR = path.dirname(fileURLToPath(import.meta.url));
const GALLERY_SLOT = '<!-- ORIGINALS_GALLERY_SLOT -->';
const GALLERY_START = '<!-- originals-gallery:start -->';
const GALLERY_END = '<!-- originals-gallery:end -->';

const ORIGINALS = [
  { id: 'desk', label: 'Recorte', meta: 'desk · pt-BR' },
  { id: 'press', label: 'Prova', meta: 'press · pt-BR' },
  { id: 'atlas', label: 'Farol', meta: 'atlas · pt-BR' },
  { id: 'radio', label: 'Insônia FM', meta: 'radio · pt-BR' },
  { id: 'orchard', label: 'Enxerto', meta: 'orchard · pt-BR' },
  { id: 'archive', label: 'Ausente', meta: 'archive · pt-BR' },
  { id: 'pauta', label: 'Pauta', meta: 'pauta · pt-BR' },
  { id: 'barro', label: 'Barro', meta: 'barro · pt-BR' },
  { id: 'studio', label: 'VÃO', meta: 'studio · pt-BR' },
  { id: 'merch', label: 'entrelinha', meta: 'merch · pt-BR' },
];

const MATRIX_THEMES = [
  { id: 'precision', label: 'Precision' },
  { id: 'editorial', label: 'Editorial' },
  { id: 'playful', label: 'Playful' },
];

function escapeAttr(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

function escapeHtml(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

function renderGalleryNav() {
  const matrixLinks = MATRIX_THEMES.map(
    (item) =>
      `<a class="gallery-chip" href="variants/${escapeAttr(`${item.id}-waitlist.html`)}" data-gallery-theme="${escapeAttr(item.id)}" data-swatch="${escapeAttr(item.id)}"><span class="gallery-swatch" aria-hidden="true"></span><span>${escapeHtml(item.label)}</span></a>`,
  ).join('\n          ');

  const originalLinks = ORIGINALS.map(
    (item) =>
      `<a class="gallery-chip" href="originals/${escapeAttr(`${item.id}/index.html`)}" data-gallery-original="${escapeAttr(item.id)}" data-swatch="${escapeAttr(item.id)}"><span class="gallery-swatch" aria-hidden="true"></span><span>${escapeHtml(item.label)}</span><span class="gallery-chip-tag">${escapeHtml(item.id)}</span></a>`,
  ).join('\n          ');

  return `${GALLERY_START}
    <nav class="showcase-gallery" aria-label="All 13 landing designs" data-originals-nav>
      <div class="gallery-group gallery-group--matrix">
        <span class="gallery-group-label">Matrix · 3</span>
        <div class="gallery-chips">
          ${matrixLinks}
        </div>
      </div>
      <span class="gallery-divider" aria-hidden="true"></span>
      <div class="gallery-group gallery-group--originals">
        <span class="gallery-group-label">Originals · pt-BR · 10</span>
        <div class="gallery-chips">
          ${originalLinks}
        </div>
      </div>
    </nav>
    ${GALLERY_END}`;
}

function injectGalleryNav(html) {
  const block = renderGalleryNav();
  const markerRegex = /<!-- originals-gallery:start -->[\s\S]*?<!-- originals-gallery:end -->/;

  if (markerRegex.test(html)) {
    return html.replace(markerRegex, block);
  }
  if (html.includes(GALLERY_SLOT)) {
    return html.replace(GALLERY_SLOT, block);
  }
  const headerCloseIndex = html.lastIndexOf('</header>');
  if (headerCloseIndex !== -1) {
    return `${html.slice(0, headerCloseIndex)}  ${block}\n  ${html.slice(headerCloseIndex)}`;
  }
  throw new Error('Could not find </header> or gallery slot inside showcase/index.html');
}

function printHelp() {
  process.stdout.write(
    `Usage: node templates/landing/originals/build.mjs <outdir>

Copies desk, press, atlas, radio, orchard, archive, pauta, barro, studio, and merch into
<outdir>/showcase/originals/{desk,press,atlas,radio,orchard,archive,pauta,barro,studio,merch}/
and injects compact 13-design gallery navigation into <outdir>/showcase/index.html.

Run this first:
  node templates/landing/build.mjs <outdir> --showcase
`,
  );
}

async function existsAsFile(filePath) {
  try {
    const info = await stat(filePath);
    return info.isFile();
  } catch (err) {
    if (err?.code === 'ENOENT' || err?.code === 'ENOTDIR') return false;
    throw err;
  }
}

async function existsAsDir(dirPath) {
  try {
    const info = await stat(dirPath);
    return info.isDirectory();
  } catch (err) {
    if (err?.code === 'ENOENT' || err?.code === 'ENOTDIR') return false;
    throw err;
  }
}

async function main() {
  const argv = process.argv.slice(2);
  if (argv.includes('--help') || argv.includes('-h')) {
    printHelp();
    return;
  }
  if (argv.length !== 1 || argv[0].startsWith('-')) {
    printHelp();
    process.exitCode = 1;
    return;
  }

  const outDir = path.resolve(argv[0]);
  const showcaseIndex = path.join(outDir, 'showcase', 'index.html');
  if (!(await existsAsFile(showcaseIndex))) {
    throw new Error(
      `Missing ${showcaseIndex}. Run "node templates/landing/build.mjs ${argv[0]} --showcase" first.`,
    );
  }

  const originalsOut = path.join(outDir, 'showcase', 'originals');
  await mkdir(originalsOut, { recursive: true });

  for (const item of ORIGINALS) {
    const srcDir = path.join(ORIGINALS_DIR, item.id);
    if (!(await existsAsDir(srcDir))) {
      throw new Error(`Missing original source directory: ${srcDir}`);
    }
    const destDir = path.join(originalsOut, item.id);
    await rm(destDir, { recursive: true, force: true });
    await cp(srcDir, destDir, { recursive: true });
  }

  const currentHtml = await readFile(showcaseIndex, 'utf8');
  const updatedHtml = injectGalleryNav(currentHtml);
  await writeFile(showcaseIndex, updatedHtml, 'utf8');

  process.stdout.write(
    `Built originals gallery (${ORIGINALS.map((o) => o.id).join(', ')}) -> ${originalsOut} and updated ${showcaseIndex}\n`,
  );
}

main().catch((err) => {
  process.stderr.write(`${err instanceof Error ? err.message : String(err)}\n`);
  process.exit(1);
});
