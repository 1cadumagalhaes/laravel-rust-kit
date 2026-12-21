/**
 * Escaping, URL validation, and safe serialization utilities.
 * All dynamic config values must pass through these helpers before rendering HTML.
 */

const HTML_ESCAPES = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

export function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch]);
}

export function escapeAttr(value) {
  return escapeHtml(value);
}

/**
 * Safely serialize JSON for inline <script type="application/json"> or
 * <script type="application/ld+json"> so </script> and line separators cannot break out.
 */
export function safeJsonForScript(data) {
  return JSON.stringify(data)
    .replace(/</g, '\\u003c')
    .replace(/>/g, '\\u003e')
    .replace(/&/g, '\\u0026')
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029');
}

/**
 * Validate navigation/link hrefs: allow relative paths, hash anchors, mailto:,
 * http://, and https://. Reject javascript:, data:, vbscript:, etc.
 */
export function sanitizeHref(href, fallback = '#') {
  const raw = String(href ?? '').trim();
  if (!raw) return fallback;
  if (raw.startsWith('#') || raw.startsWith('/') || raw.startsWith('./') || raw.startsWith('../')) {
    if (raw.startsWith('//')) return fallback;
    return raw;
  }
  try {
    const parsed = new URL(raw);
    if (parsed.protocol === 'https:' || parsed.protocol === 'http:' || parsed.protocol === 'mailto:') {
      return raw;
    }
    return fallback;
  } catch {
    return fallback;
  }
}

export function isHttpsUrl(value) {
  const raw = String(value ?? '').trim();
  if (!raw) return false;
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

export function isValidEndpoint(value) {
  const raw = String(value ?? '').trim();
  if (!raw) return false;
  if (raw.startsWith('/') && !raw.startsWith('//')) return true;
  return isHttpsUrl(raw);
}

export function safeId(value, prefix = 'id') {
  const cleaned = String(value ?? '')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return cleaned || prefix;
}

export function formatAttrs(attrs) {
  const parts = [];
  for (const [key, val] of Object.entries(attrs)) {
    if (val === undefined || val === null || val === false) continue;
    if (val === true) {
      parts.push(key);
    } else {
      parts.push(`${key}="${escapeAttr(val)}"`);
    }
  }
  return parts.join(' ');
}
