/**
 * External, CSP-safe (`script-src 'self'`) pre-paint color scheme initializer.
 * Loaded from <head> without inline script tags so strict CSP never blocks it.
 */
(function initColorScheme() {
  var root = document.documentElement;
  var STORAGE_KEY = 'lrk-landing:scheme';
  var defaultScheme = root.getAttribute('data-default-scheme') || 'system';
  var scheme = defaultScheme;

  try {
    var stored = window.localStorage.getItem(STORAGE_KEY);
    if (stored === 'light' || stored === 'dark' || stored === 'system') {
      scheme = stored;
    }
  } catch {
    // Storage may be unavailable (private browsing / sandboxed iframe).
  }

  var resolved = scheme;
  if (scheme === 'system') {
    var prefersDark =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-color-scheme: dark)').matches;
    resolved = prefersDark ? 'dark' : 'light';
  }

  root.classList.toggle('dark', resolved === 'dark');
  root.classList.toggle('light', resolved === 'light');
  root.style.colorScheme = resolved;
  root.setAttribute('data-scheme-preference', scheme);
})();
