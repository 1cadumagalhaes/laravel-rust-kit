/**
 * Strict configuration validation for landing page builds.
 */

import { isHttpsUrl, isValidEndpoint } from './html.mjs';

export const VALID_THEMES = Object.freeze(['precision', 'editorial', 'playful']);
export const VALID_MODES = Object.freeze(['waitlist', 'lead', 'sale', 'pwyw']);
export const VALID_BILLING_INTERVALS = Object.freeze(['monthly', 'annual', 'one_time']);
export const VALID_SCHEMES = Object.freeze(['light', 'dark', 'system']);
export const VALID_ANALYTICS_PROVIDERS = Object.freeze([
  'none',
  'ga4',
  'plausible',
  'posthog',
  'umami',
  'custom',
]);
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
const VALID_BILLING_INTERVAL_IDS = new Set(VALID_BILLING_INTERVALS);
const VALID_ANALYTICS_PROVIDER_SET = new Set(VALID_ANALYTICS_PROVIDERS);
const GA4_MEASUREMENT_ID_RE = /^G-[A-Za-z0-9]{4,32}$/;
const CONTROL_CHARS_RE = /[\u0000-\u001f\u007f]/;
const CONTROL_OR_WHITESPACE_RE = /[\u0000-\u001f\u007f\s]/;

export function normalizeAnalyticsProvider(value) {
  if (typeof value !== 'string') return null;
  const lower = value.trim().toLowerCase();
  if (lower === 'google_analytics') return 'ga4';
  return VALID_ANALYTICS_PROVIDER_SET.has(lower) ? lower : null;
}

export function isStrictHttpsScriptUrl(value) {
  if (typeof value !== 'string' || value.length === 0 || CONTROL_OR_WHITESPACE_RE.test(value)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    return (
      parsed.protocol === 'https:' &&
      parsed.hostname !== '' &&
      parsed.username === '' &&
      parsed.password === ''
    );
  } catch {
    return false;
  }
}

export function isStrictHttpsOrigin(value) {
  if (typeof value !== 'string' || value.length === 0 || CONTROL_OR_WHITESPACE_RE.test(value)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    return (
      parsed.protocol === 'https:' &&
      parsed.hostname !== '' &&
      parsed.username === '' &&
      parsed.password === '' &&
      parsed.pathname === '/' &&
      !value.slice('https://'.length).includes('/') &&
      parsed.search === '' &&
      parsed.hash === '' &&
      !value.includes('?') &&
      !value.includes('#')
    );
  } catch {
    return false;
  }
}

export function isSafeConfigEndpoint(value) {
  if (typeof value !== 'string' || value.length === 0 || CONTROL_OR_WHITESPACE_RE.test(value)) {
    return false;
  }
  return value.startsWith('/') && !value.startsWith('//');
}

function validateAnalyticsConfig(analytics, errors) {
  if (analytics === undefined) return;
  if (!isPlainObject(analytics)) {
    errors.push('Config "analytics" must be an object.');
    return;
  }

  const provider = normalizeAnalyticsProvider(analytics.provider);
  if (!provider) {
    errors.push(
      `Invalid analytics.provider "${String(analytics.provider)}". Expected one of: ${VALID_ANALYTICS_PROVIDERS.join(', ')} (or "google_analytics").`,
    );
  }

  const hasValidScriptUrl =
    typeof analytics.scriptUrl === 'string' &&
    analytics.scriptUrl.length > 0 &&
    isStrictHttpsScriptUrl(analytics.scriptUrl);
  if (analytics.scriptUrl !== undefined && analytics.scriptUrl !== null) {
    if (typeof analytics.scriptUrl !== 'string') {
      errors.push('Config "analytics.scriptUrl" must be a string.');
    } else if (analytics.scriptUrl.length > 0 && !isStrictHttpsScriptUrl(analytics.scriptUrl)) {
      errors.push(
        `Config "analytics.scriptUrl" must be an https:// URL without userinfo, whitespace, or control chars (got "${analytics.scriptUrl}").`,
      );
    }
  }

  if (analytics.apiHost !== undefined && analytics.apiHost !== null) {
    if (typeof analytics.apiHost !== 'string') {
      errors.push('Config "analytics.apiHost" must be a string.');
    } else if (analytics.apiHost.length > 0 && !isStrictHttpsOrigin(analytics.apiHost)) {
      errors.push(
        `Config "analytics.apiHost" must be an https://<host>[:<port>] origin without userinfo, path, query, fragment, whitespace, or control chars (got "${analytics.apiHost}").`,
      );
    }
  }

  if (analytics.configEndpoint !== undefined && analytics.configEndpoint !== null) {
    if (typeof analytics.configEndpoint !== 'string') {
      errors.push('Config "analytics.configEndpoint" must be a string.');
    } else if (analytics.configEndpoint.length > 0 && !isSafeConfigEndpoint(analytics.configEndpoint)) {
      errors.push(
        `Config "analytics.configEndpoint" must be a same-origin path starting with "/" (not "//") without whitespace or control chars (got "${analytics.configEndpoint}").`,
      );
    }
  }

  if (analytics.policyVersion !== undefined && analytics.policyVersion !== null) {
    if (
      typeof analytics.policyVersion !== 'string' ||
      analytics.policyVersion.trim().length === 0 ||
      CONTROL_CHARS_RE.test(analytics.policyVersion)
    ) {
      errors.push('Config "analytics.policyVersion" must be a non-empty string without control chars.');
    }
  }

  let hasValidSiteId = false;
  if (analytics.siteId !== undefined && analytics.siteId !== null) {
    if (typeof analytics.siteId !== 'string' || CONTROL_CHARS_RE.test(analytics.siteId)) {
      errors.push('Config "analytics.siteId" must be a string without control chars.');
    } else if (analytics.siteId.trim().length > 0) {
      hasValidSiteId = true;
    }
  }

  if (provider === 'ga4') {
    const id = typeof analytics.siteId === 'string' ? analytics.siteId.trim() : '';
    if (!GA4_MEASUREMENT_ID_RE.test(id)) {
      errors.push(
        `Analytics provider "ga4" requires "analytics.siteId" matching /^G-[A-Za-z0-9]{4,32}$/ (got "${String(analytics.siteId ?? '')}").`,
      );
    }
  } else if (provider === 'plausible') {
    if (!hasValidSiteId) {
      errors.push('Analytics provider "plausible" requires a non-empty "analytics.siteId".');
    }
  } else if (provider === 'umami') {
    if (!hasValidSiteId) {
      errors.push('Analytics provider "umami" requires a non-empty "analytics.siteId".');
    }
    if (!hasValidScriptUrl) {
      errors.push('Analytics provider "umami" requires a valid https:// "analytics.scriptUrl".');
    }
  } else if (provider === 'posthog') {
    if (!hasValidSiteId && !hasValidScriptUrl) {
      errors.push(
        'Analytics provider "posthog" requires a non-empty "analytics.siteId" or valid https:// "analytics.scriptUrl".',
      );
    }
  }
}

function isPlainObject(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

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

/**
 * Validate an optional billing interval option list and its default selection.
 * Backwards compatible: absence of `intervals` and `defaultInterval` is valid.
 */
export function validatePricingIntervals(intervals, defaultInterval, label, errors) {
  if (intervals === undefined) {
    if (defaultInterval !== undefined && defaultInterval !== null) {
      errors.push(
        `${label} defaultInterval "${String(defaultInterval)}" requires a non-empty pricingIntervals list.`,
      );
    }
    return;
  }
  if (!Array.isArray(intervals) || intervals.length === 0) {
    errors.push(`${label} must be a non-empty array of billing interval options.`);
    return;
  }

  const seen = new Set();
  for (const option of intervals) {
    if (!isPlainObject(option)) {
      errors.push(`${label} entries must be objects with a valid "id".`);
      continue;
    }
    const id = option.id;
    if (typeof id !== 'string' || !VALID_BILLING_INTERVAL_IDS.has(id)) {
      errors.push(
        `Unknown billing interval id "${String(id)}" in ${label}. Expected one of: ${VALID_BILLING_INTERVALS.join(', ')}.`,
      );
    } else if (seen.has(id)) {
      errors.push(`Duplicate billing interval id "${id}" in ${label}.`);
    } else {
      seen.add(id);
    }
    if (typeof option.label !== 'string' || !option.label.trim()) {
      errors.push(`Billing interval "${String(id)}" in ${label} requires a non-empty "label".`);
    }
    if (option.badge !== undefined && typeof option.badge !== 'string') {
      errors.push(`Billing interval "${String(id)}" in ${label} has a non-string "badge".`);
    }
  }

  if (defaultInterval !== undefined && defaultInterval !== null) {
    if (typeof defaultInterval !== 'string' || !seen.has(defaultInterval)) {
      errors.push(
        `${label} defaultInterval "${String(defaultInterval)}" must match one of the configured interval ids (${[...seen].join(', ') || 'none'}).`,
      );
    }
  }
}

function validatePlanIntervalPrices(plan, sale, label, errors) {
  if (plan.pricesByInterval === undefined) return;
  if (!isPlainObject(plan.pricesByInterval)) {
    errors.push(
      `${label}.pricesByInterval must be an object mapping billing interval ids to price entries.`,
    );
    return;
  }

  for (const [intervalId, entry] of Object.entries(plan.pricesByInterval)) {
    if (!VALID_BILLING_INTERVAL_IDS.has(intervalId)) {
      errors.push(
        `Unknown billing interval "${intervalId}" in ${label}.pricesByInterval. Expected one of: ${VALID_BILLING_INTERVALS.join(', ')}.`,
      );
      continue;
    }
    if (!isPlainObject(entry)) {
      errors.push(`${label}.pricesByInterval.${intervalId} must be an object.`);
      continue;
    }
    if (typeof entry.priceDisplay !== 'string' || !entry.priceDisplay.trim()) {
      errors.push(
        `${label}.pricesByInterval.${intervalId} requires a non-empty "priceDisplay".`,
      );
    }
    if (entry.billingCycle !== undefined && typeof entry.billingCycle !== 'string') {
      errors.push(`${label}.pricesByInterval.${intervalId}.billingCycle must be a string.`);
    }
    if (entry.note !== undefined && typeof entry.note !== 'string') {
      errors.push(`${label}.pricesByInterval.${intervalId}.note must be a string.`);
    }

    if (entry.checkoutUrl !== undefined && entry.checkoutUrl !== null && typeof entry.checkoutUrl !== 'string') {
      errors.push(`${label}.pricesByInterval.${intervalId}.checkoutUrl must be a string.`);
      continue;
    }
    const rawUrl = String(entry.checkoutUrl ?? '').trim();
    if (sale.demo === false) {
      const effectiveUrl = rawUrl || String(plan.checkoutUrl ?? '').trim();
      if (!isHttpsUrl(effectiveUrl)) {
        errors.push(
          `Live sale plan "${String(plan.id)}" interval "${intervalId}" requires an https:// checkoutUrl (got "${effectiveUrl}").`,
        );
      }
    } else if (rawUrl && !isHttpsUrl(rawUrl)) {
      errors.push(
        `Sale plan "${String(plan.id)}" interval "${intervalId}" checkoutUrl must be empty in demo mode or a valid https:// URL.`,
      );
    }
  }
}

function validatePwywPresets(values, minAmount, allowZero, label, errors) {
  if (!Array.isArray(values) || values.length === 0) {
    errors.push(`${label} must be a non-empty array of preset amounts.`);
    return;
  }
  for (const value of values) {
    if (typeof value !== 'number' || !Number.isFinite(value)) {
      errors.push(`${label} entries must be finite numbers (got "${String(value)}").`);
      continue;
    }
    if (value < 0) {
      errors.push(`${label} entries must be >= 0 (got ${value}).`);
      continue;
    }
    if (allowZero === false) {
      if (value === 0) {
        errors.push(`${label} must not include 0 when conversion.pwyw.allowZero is false.`);
      } else if (value < minAmount) {
        errors.push(`${label} entry ${value} is below conversion.pwyw.minAmount (${minAmount}).`);
      }
    } else if (value !== 0 && value < minAmount) {
      errors.push(
        `${label} entry ${value} must be 0 (free) or at least conversion.pwyw.minAmount (${minAmount}).`,
      );
    }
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
        validatePlanIntervalPrices(plan, sale, `conversion.sale.plans[${String(plan?.id)}]`, errors);
      }
    }
    validatePricingIntervals(
      sale.pricingIntervals,
      sale.defaultInterval,
      'Config "conversion.sale.pricingIntervals"',
      errors,
    );
  }

  // Validate pay-what-you-want config
  const pwyw = config.conversion?.pwyw;
  if (!pwyw) {
    errors.push('Config "conversion.pwyw" is required.');
  } else {
    for (const key of [
      'heading',
      'lead',
      'currency',
      'ctaLabel',
      'freeCtaLabel',
      'emailLabel',
      'successMessage',
      'demoNotice',
    ]) {
      if (typeof pwyw[key] !== 'string' || !pwyw[key].trim()) {
        errors.push(`Config "conversion.pwyw.${key}" must be a non-empty string.`);
      }
    }

    const allowZero = pwyw.allowZero;
    if (typeof allowZero !== 'boolean') {
      errors.push('Config "conversion.pwyw.allowZero" must be a boolean.');
    }

    const minAmount = pwyw.minAmount;
    let minAmountValid = false;
    if (typeof minAmount !== 'number' || !Number.isFinite(minAmount)) {
      errors.push('Config "conversion.pwyw.minAmount" must be a finite number >= 0.');
    } else if (minAmount < 0) {
      errors.push(`Config "conversion.pwyw.minAmount" must be >= 0 (got ${minAmount}).`);
    } else if (allowZero === false && !(minAmount > 0)) {
      errors.push(
        'Config "conversion.pwyw.minAmount" must be greater than 0 when conversion.pwyw.allowZero is false.',
      );
    } else {
      minAmountValid = true;
    }
    const safeMinAmount = minAmountValid ? minAmount : 0;

    const suggested = pwyw.suggestedAmount;
    if (typeof suggested !== 'number' || !Number.isFinite(suggested)) {
      errors.push('Config "conversion.pwyw.suggestedAmount" must be a finite number.');
    } else if (suggested < 0) {
      errors.push(`Config "conversion.pwyw.suggestedAmount" must be >= 0 (got ${suggested}).`);
    } else if (suggested === 0) {
      if (allowZero !== true) {
        errors.push(
          'Config "conversion.pwyw.suggestedAmount" may be 0 only when conversion.pwyw.allowZero is true.',
        );
      }
    } else if (suggested < safeMinAmount) {
      errors.push(
        `Config "conversion.pwyw.suggestedAmount" (${suggested}) must be at least conversion.pwyw.minAmount (${safeMinAmount}).`,
      );
    }

    validatePwywPresets(
      pwyw.presets,
      safeMinAmount,
      allowZero,
      'Config "conversion.pwyw.presets"',
      errors,
    );

    validatePricingIntervals(
      pwyw.pricingIntervals,
      pwyw.defaultInterval,
      'Config "conversion.pwyw.pricingIntervals"',
      errors,
    );

    if (pwyw.presetsByInterval !== undefined) {
      if (!isPlainObject(pwyw.presetsByInterval)) {
        errors.push(
          'Config "conversion.pwyw.presetsByInterval" must be an object mapping billing interval ids to preset arrays.',
        );
      } else {
        for (const [intervalId, values] of Object.entries(pwyw.presetsByInterval)) {
          if (!VALID_BILLING_INTERVAL_IDS.has(intervalId)) {
            errors.push(
              `Unknown billing interval "${intervalId}" in conversion.pwyw.presetsByInterval. Expected one of: ${VALID_BILLING_INTERVALS.join(', ')}.`,
            );
            continue;
          }
          validatePwywPresets(
            values,
            safeMinAmount,
            allowZero,
            `Config "conversion.pwyw.presetsByInterval.${intervalId}"`,
            errors,
          );
        }
      }
    }

    if (pwyw.demo === false) {
      if (!isValidEndpoint(pwyw.action)) {
        errors.push(
          'Live pwyw mode requires a relative path ("/...") or https:// endpoint in conversion.pwyw.action.',
        );
      }
      validateFormMethod('pwyw', pwyw.method, errors);
    } else if (typeof pwyw.action === 'string' && pwyw.action.trim() && !isValidEndpoint(pwyw.action)) {
      errors.push(
        `Invalid conversion.pwyw.action "${pwyw.action}". Use a relative path ("/...") or https:// URL.`,
      );
    }
  }

  validateAnalyticsConfig(config.analytics, errors);

  if (errors.length > 0) {
    throw new Error(`Invalid landing configuration:\n- ${errors.join('\n- ')}`);
  }

  return config;
}
