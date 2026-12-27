#!/usr/bin/env node
/**
 * Dependency-free landing page compiler for laravel-rust-kit.
 *
 * Usage:
 *   node templates/landing/build.mjs <outdir> [options]
 *
 * Options:
 *   --theme <precision|editorial|playful>  Override visual direction
 *   --mode <waitlist|lead|sale|pwyw>        Override conversion mode
 *   --scheme <light|dark|system>           Override default color scheme
 *   --asset-base <prefix>                  Asset URL prefix (default "./"; e.g. "/landing/")
 *   --config <path.json|path.mjs>          Merge custom configuration file
 *   --showcase                             Also emit noindex showcase/index.html + 12 variants
 *   --help                                 Show usage help
 *
 * Self-contained: never imports or reads files outside this module directory.
 */

import { copyFile, lstat, mkdir, readdir, readFile, rm, rmdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { DEFAULT_CONFIG } from './content.default.mjs';
import { renderPage } from './lib/render.mjs';
import { renderShowcaseIndex } from './lib/showcase.mjs';
import { normalizeAssetBase, VALID_MODES, VALID_THEMES, validateConfig } from './lib/validate.mjs';

const MODULE_DIR = path.dirname(fileURLToPath(import.meta.url));
const SRC_DIR = path.join(MODULE_DIR, 'src');
const CORE_ASSETS = ['theme.css', 'landing.css', 'landing.js', 'theme-init.js', 'favicon.svg'];
const MEDIA_ASSETS_DIR = path.join(SRC_DIR, 'assets');
const SHOWCASE_ASSETS = ['showcase.css', 'showcase.js'];

async function isRealDirectory(dirPath) {
  try {
    const info = await lstat(dirPath);
    return info.isDirectory() && !info.isSymbolicLink();
  } catch (err) {
    if (err?.code === 'ENOENT' || err?.code === 'ENOTDIR') return false;
    throw err;
  }
}

async function removeFileIfPresent(filePath) {
  try {
    const info = await lstat(filePath);
    if (info.isDirectory() && !info.isSymbolicLink()) return;
    await rm(filePath, { force: true });
  } catch (err) {
    if (err?.code === 'ENOENT' || err?.code === 'ENOTDIR') return;
    throw err;
  }
}

async function removeDirIfEmpty(dirPath) {
  try {
    await rmdir(dirPath);
  } catch (err) {
    if (
      err?.code === 'ENOENT' ||
      err?.code === 'ENOTEMPTY' ||
      err?.code === 'EEXIST' ||
      err?.code === 'ENOTDIR'
    ) {
      return;
    }
    throw err;
  }
}

async function cleanGeneratedShowcase(assetsOut, showcaseDir) {
  if (await isRealDirectory(assetsOut)) {
    for (const filename of SHOWCASE_ASSETS) {
      await removeFileIfPresent(path.join(assetsOut, filename));
    }
  }

  if (!(await isRealDirectory(showcaseDir))) {
    return;
  }

  await removeFileIfPresent(path.join(showcaseDir, 'index.html'));

  const variantsDir = path.join(showcaseDir, 'variants');
  if (await isRealDirectory(variantsDir)) {
    for (const theme of VALID_THEMES) {
      for (const mode of VALID_MODES) {
        await removeFileIfPresent(path.join(variantsDir, `${theme}-${mode}.html`));
      }
    }
    await removeDirIfEmpty(variantsDir);
  }

  await removeDirIfEmpty(showcaseDir);
}

function deepMerge(base, override) {
  if (!override || typeof override !== 'object' || Array.isArray(override)) {
    return override === undefined ? base : override;
  }
  const result = { ...base };
  for (const [key, value] of Object.entries(override)) {
    if (
      value &&
      typeof value === 'object' &&
      !Array.isArray(value) &&
      base &&
      typeof base[key] === 'object' &&
      !Array.isArray(base[key])
    ) {
      result[key] = deepMerge(base[key], value);
    } else if (value !== undefined) {
      result[key] = value;
    }
  }
  return result;
}

async function loadConfigOverride(configPath) {
  const abs = path.resolve(configPath);
  if (abs.endsWith('.json')) {
    const raw = await readFile(abs, 'utf8');
    return JSON.parse(raw);
  }
  const mod = await import(pathToFileURL(abs).href);
  return mod.default ?? mod.config;
}

/**
 * Programmatic build entry point.
 * @param {Partial<import('./types.d.ts').LandingConfig>} customConfig
 * @param {import('./types.d.ts').BuildOptions} options
 * @returns {Promise<import('./types.d.ts').BuildResult>}
 */
export async function buildLanding(customConfig, options) {
  if (!options?.outDir) {
    throw new Error('buildLanding requires options.outDir.');
  }
  const outDir = path.resolve(options.outDir);
  const merged = deepMerge(DEFAULT_CONFIG, customConfig ?? {});
  if (options.theme) merged.theme = options.theme;
  if (options.mode) merged.mode = options.mode;
  if (options.scheme) merged.defaultScheme = options.scheme;

  const assetBase = normalizeAssetBase(options.assetBase ?? './');
  const includeShowcase = Boolean(options.showcase);
  const config = validateConfig(merged);

  const assetsOut = path.join(outDir, 'assets');
  await mkdir(assetsOut, { recursive: true });

  const filesWritten = [];

  // Copy core local assets (strict CSP: external JS only, zero CDN calls).
  for (const filename of CORE_ASSETS) {
    const src = path.join(SRC_DIR, filename);
    const dest = path.join(assetsOut, filename);
    await copyFile(src, dest);
    filesWritten.push(path.relative(outDir, dest));
  }

  // Copy self-contained local artwork & product UI screenshots (src/assets/*).
  if (await isRealDirectory(MEDIA_ASSETS_DIR)) {
    const mediaFiles = (await readdir(MEDIA_ASSETS_DIR)).sort();
    for (const filename of mediaFiles) {
      const src = path.join(MEDIA_ASSETS_DIR, filename);
      const info = await lstat(src);
      if (!info.isFile() || info.isSymbolicLink()) continue;
      const dest = path.join(assetsOut, filename);
      await copyFile(src, dest);
      filesWritten.push(path.relative(outDir, dest));
    }
  }

  // Emit primary landing page.
  const indexPath = path.join(outDir, 'index.html');
  const indexHtml = renderPage(config, { assetBase });
  await writeFile(indexPath, indexHtml, 'utf8');
  filesWritten.push('index.html');

  // Emit showcase ONLY when explicitly requested.
  const showcaseDir = path.join(outDir, 'showcase');
  if (includeShowcase) {
    for (const filename of SHOWCASE_ASSETS) {
      const src = path.join(SRC_DIR, filename);
      const dest = path.join(assetsOut, filename);
      await copyFile(src, dest);
      filesWritten.push(path.relative(outDir, dest));
    }

    const variantsDir = path.join(showcaseDir, 'variants');
    await mkdir(variantsDir, { recursive: true });

    // Variant pages live at showcase/variants/<theme>-<mode>.html.
    // When assetBase is relative ("./"), variants resolve assets via "../../";
    // when assetBase is absolute ("/landing/" or "https://..."), reuse it directly.
    const variantAssetBase = assetBase.startsWith('./') || assetBase.startsWith('../') ? '../../' : assetBase;
    const showcaseAssetBase = assetBase.startsWith('./') || assetBase.startsWith('../') ? '../' : assetBase;

    for (const theme of VALID_THEMES) {
      for (const mode of VALID_MODES) {
        const variantConfig = { ...config, theme, mode };
        const variantHtml = renderPage(variantConfig, {
          assetBase: variantAssetBase,
          noindex: true,
        });
        const variantRel = path.join('showcase', 'variants', `${theme}-${mode}.html`);
        await writeFile(path.join(outDir, variantRel), variantHtml, 'utf8');
        filesWritten.push(variantRel);
      }
    }

    const showcaseIndexHtml = renderShowcaseIndex({
      defaultTheme: config.theme,
      defaultMode: config.mode,
      assetBase: showcaseAssetBase,
    });
    const showcaseIndexRel = path.join('showcase', 'index.html');
    await writeFile(path.join(outDir, showcaseIndexRel), showcaseIndexHtml, 'utf8');
    filesWritten.push(showcaseIndexRel);
  } else {
    // Remove only known generated showcase artifacts; preserve unrelated preexisting files.
    await cleanGeneratedShowcase(assetsOut, showcaseDir);
  }

  return {
    outDir,
    theme: config.theme,
    mode: config.mode,
    showcase: includeShowcase,
    assetBase,
    filesWritten,
  };
}

function parseCliArgs(argv) {
  const args = {
    outDir: null,
    theme: undefined,
    mode: undefined,
    scheme: undefined,
    assetBase: './',
    configPath: undefined,
    showcase: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i++) {
    const token = argv[i];
    if (token === '--help' || token === '-h') {
      args.help = true;
    } else if (token === '--showcase') {
      args.showcase = true;
    } else if (token === '--theme') {
      args.theme = argv[++i];
    } else if (token === '--mode') {
      args.mode = argv[++i];
    } else if (token === '--scheme') {
      args.scheme = argv[++i];
    } else if (token === '--asset-base') {
      args.assetBase = argv[++i];
    } else if (token === '--config') {
      args.configPath = argv[++i];
    } else if (token.startsWith('--')) {
      throw new Error(`Unknown option: ${token}`);
    } else if (!args.outDir) {
      args.outDir = token;
    } else {
      throw new Error(`Unexpected extra positional argument: ${token}`);
    }
  }

  return args;
}

function printHelp() {
  process.stdout.write(
    `Usage: node templates/landing/build.mjs <outdir> [options]

Options:
  --theme <precision|editorial|playful>  Visual direction (default: precision)
  --mode <waitlist|lead|sale|pwyw>        Conversion mode (default: waitlist)
  --scheme <light|dark|system>           Default color scheme (default: system)
  --asset-base <prefix>                  Asset base URL (default: "./"; e.g. "/landing/")
  --config <file.json|file.mjs>          Custom config override
  --showcase                             Emit noindex showcase/index.html + 12 variants (3 themes × 4 modes)
  -h, --help                             Show this help message
`,
  );
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  try {
    const cli = parseCliArgs(process.argv.slice(2));
    if (cli.help) {
      printHelp();
      process.exit(0);
    }
    if (!cli.outDir) {
      printHelp();
      process.exit(1);
    }
    const customConfig = cli.configPath ? await loadConfigOverride(cli.configPath) : undefined;
    const result = await buildLanding(customConfig, {
      outDir: cli.outDir,
      theme: cli.theme,
      mode: cli.mode,
      scheme: cli.scheme,
      assetBase: cli.assetBase,
      showcase: cli.showcase,
    });
    process.stdout.write(
      `Built landing page (${result.theme}/${result.mode}, assetBase=${result.assetBase}, showcase=${result.showcase}) -> ${result.outDir} (${result.filesWritten.length} files)\n`,
    );
  } catch (err) {
    process.stderr.write(`${err instanceof Error ? err.message : String(err)}\n`);
    process.exit(1);
  }
}

export { DEFAULT_CONFIG, renderPage, renderShowcaseIndex, validateConfig };
