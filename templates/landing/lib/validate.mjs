/**
 * Strict configuration validation for landing page builds.
 */

import { isHttpsUrl, isValidEndpoint } from './html.mjs';

export const VALID_THEMES = Object.freeze(['precision', 'editorial', 'playful']);
export const VALID_MODES = Object.freeze(['waitlist', 'lead', 'sale']);
export const VALID_SCHEMES = Object.freeze(['light', 'dark', 'system']);
export const VALID_SECTIONS = Object.freeze([
  'hero',
  'proof',
  'showcase',
  'comparison',
  'architecture',
  'conversion',
  'faq',
]);
const VALID_LEAD_FIELD_TYPES = new Set(['text', 'email', 'url', 'textarea', 'select']);

export function normalizeAssetBase(value = './') {
  const raw = String(value ?? './').trim();
  if (!raw) return './';
  if (raw.startsWith('//')) {
    throw new Error(`Invalid assetBase "${raw}". Protocol-relative URLs are not allowed.`);
  }
  if (raw.startsWith('./') || raw.startsWith('../') || raw.startsWith('/')) {
    return raw.endsWith('/') ? raw : `${raw}/`;
  }
  if (isHttpsUrl(raw)) {
    return raw.endsWith('/') ? raw : `${raw}/`;
  }
  throw new Error(
    `Invalid assetBase "${raw}". Expected a relative prefix ("./", "../"), root-relative path ("/landing/"), or https:// URL.`,
  );
}

function validateFormMethod(modeName, rawMethod, errors) {
  if (rawMethod === undefined || rawMethod === null) {
    return;
  }
  if (typeof rawMethod !== 'string' || rawMethod.toLowerCase() !== 'post') {
    errors.push(
      `Live ${modeName} mode only allows HTTP POST in conversion.${modeName}.method (got "${String(rawMethod)}").`,
    );
  }
}

export function resolveSections(config) {
  if (config?.sections !== undefined) {
    return config.sections;
  }
  return config?.sectionsByTheme?.[config.theme];
}

function validateSectionList(list, label, errors) {
  if (!Array.isArray(list) || list.length === 0) {
    errors.push(`${label} must be a non-empty array of section ids.`);
    return;
  }
  const seen = new Set();
  for (const id of list) {
    if (!VALID_SECTIONS.includes(id)) {
      errors.push(`Unknown section id "${id}" in ${label}. Expected one of: ${VALID_SECTIONS.join(', ')}.`);
    }
    if (seen.has(id)) {
      errors.push(`Duplicate section id "${id}" in ${label}.`);
    }
    seen.add(id);
  }
}

export function validateConfig(config) {
  const errors = [];

  if (!config || typeof config !== 'object') {
    throw new Error('Landing config must be an object.');
  }

  if (!VALID_THEMES.includes(config.theme)) {
    errors.push(`Invalid theme "${config.theme}". Expected one of: ${VALID_THEMES.join(', ')}.`);
  }

  if (!VALID_MODES.includes(config.mode)) {
    errors.push(`Invalid mode "${config.mode}". Expected one of: ${VALID_MODES.join(', ')}.`);
  }

  if (!VALID_SCHEMES.includes(config.defaultScheme)) {
    errors.push(
      `Invalid defaultScheme "${config.defaultScheme}". Expected one of: ${VALID_SCHEMES.join(', ')}.`,
    );
  }

  if (config.sectionsByTheme !== undefined) {
    if (!config.sectionsByTheme || typeof config.sectionsByTheme !== 'object' || Array.isArray(config.sectionsByTheme)) {
      errors.push('Config "sectionsByTheme" must be an object mapping themes to section id arrays.');
    } else {
      for (const [themeKey, list] of Object.entries(config.sectionsByTheme)) {
        if (!VALID_THEMES.includes(themeKey)) {
          errors.push(`Unknown theme key "${themeKey}" in "sectionsByTheme".`);
        } else {
          validateSectionList(list, `sectionsByTheme.${themeKey}`, errors);
        }
      }
    }
  }

  if (config.sections !== undefined) {
    validateSectionList(config.sections, 'Config "sections"', errors);
  } else if (VALID_THEMES.includes(config.theme)) {
    const resolved = resolveSections(config);
    if (!Array.isArray(resolved) || resolved.length === 0) {
      errors.push(
        `Config must specify "sections" or "sectionsByTheme.${config.theme}" as a non-empty array of section ids.`,
      );
    }
  }

  if (!config.brand?.name?.trim()) {
    errors.push('Config "brand.name" is required.');
  }

  if (!config.seo?.title?.trim() || !config.seo?.description?.trim()) {
    errors.push('Config "seo.title" and "seo.description" are required.');
  }

  if (config.seo?.canonicalUrl && !isHttpsUrl(config.seo.canonicalUrl)) {
    errors.push(`Config "seo.canonicalUrl" must be an https:// URL (got "${config.seo.canonicalUrl}").`);
  }

  if (!config.hero?.default?.headline?.trim()) {
    errors.push('Config "hero.default.headline" is required.');
  }

  // Validate waitlist config
  const waitlist = config.conversion?.waitlist;
  if (!waitlist) {
    errors.push('Config "conversion.waitlist" is required.');
  } else if (waitlist.demo === false) {
    if (!isValidEndpoint(waitlist.action)) {
      errors.push(
        `Live waitlist mode requires a relative path ("/...") or https:// endpoint in conversion.waitlist.action.`,
      );
    }
    validateFormMethod('waitlist', waitlist.method, errors);
  } else if (waitlist.action && !isValidEndpoint(waitlist.action)) {
    errors.push(
      `Invalid conversion.waitlist.action "${waitlist.action}". Use a relative path ("/...") or https:// URL.`,
    );
  }

  // Validate lead config
  const lead = config.conversion?.lead;
  if (!lead) {
    errors.push('Config "conversion.lead" is required.');
  } else {
    if (!Array.isArray(lead.fields) || lead.fields.length === 0) {
      errors.push('Config "conversion.lead.fields" must contain at least one field.');
    } else {
      const names = new Set();
      for (const field of lead.fields) {
        if (!field?.name?.trim() || !field?.label?.trim()) {
          errors.push('Every lead field requires non-empty "name" and "label".');
        } else if (names.has(field.name)) {
          errors.push(`Duplicate lead field name "${field.name}".`);
        }
        names.add(field?.name);
        if (!VALID_LEAD_FIELD_TYPES.has(field?.type)) {
          errors.push(
            `Unsupported lead field type "${field?.type}" on field "${field?.name}".`,
          );
        }
        if (field?.type === 'select' && (!Array.isArray(field.options) || field.options.length === 0)) {
          errors.push(`Lead select field "${field?.name}" requires non-empty "options".`);
        }
      }
    }
    if (lead.demo === false) {
      if (!isValidEndpoint(lead.action)) {
        errors.push(
          'Live lead mode requires a relative path ("/...") or https:// endpoint in conversion.lead.action.',
        );
      }
      validateFormMethod('lead', lead.method, errors);
    } else if (lead.action && !isValidEndpoint(lead.action)) {
      errors.push(
        `Invalid conversion.lead.action "${lead.action}". Use a relative path ("/...") or https:// URL.`,
      );
    }
  }

  // Validate sale config
  const sale = config.conversion?.sale;
  if (!sale) {
    errors.push('Config "conversion.sale" is required.');
  } else {
    if (!Array.isArray(sale.plans) || sale.plans.length === 0) {
      errors.push('Config "conversion.sale.plans" must contain at least one plan.');
    } else {
      const ids = new Set();
      for (const plan of sale.plans) {
        if (!plan?.id?.trim() || !plan?.name?.trim() || !plan?.priceDisplay?.trim()) {
          errors.push('Every sale plan requires non-empty "id", "name", and "priceDisplay".');
        } else if (ids.has(plan.id)) {
          errors.push(`Duplicate sale plan id "${plan.id}".`);
        }
        ids.add(plan?.id);
        if (sale.demo === false) {
          if (!isHttpsUrl(plan.checkoutUrl)) {
            errors.push(
              `Live sale plan "${plan?.id}" requires an https:// checkoutUrl (got "${plan?.checkoutUrl ?? ''}").`,
            );
          }
        } else if (plan.checkoutUrl && !isHttpsUrl(plan.checkoutUrl)) {
          errors.push(
            `Sale plan "${plan?.id}" checkoutUrl must be empty in demo mode or a valid https:// URL.`,
          );
        }
      }
    }
  }

  if (errors.length > 0) {
    throw new Error(`Invalid landing configuration:\n- ${errors.join('\n- ')}`);
  }

  return config;
}
