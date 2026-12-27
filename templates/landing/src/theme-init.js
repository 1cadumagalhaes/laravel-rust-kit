/**
 * External, CSP-safe (`script-src 'self'`) pre-paint color scheme initializer.
 * Loaded from <head> without inline script tags so strict CSP never blocks it.
 */
(function initColorScheme() {
  var root = document.documentElement;
  var STORAGE_KEY = 'lrk-landing:scheme';
  var THEME_COLORS = {
    precision: { light: '#f6f8fc', dark: '#05070e' },
    editorial: { light: '#f7f5f0', dark: '#131210' },
    playful: { light: '#faf8f4', dark: '#141210' },
  };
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

  var theme = root.getAttribute('data-lp-theme') || 'precision';
  var palette = THEME_COLORS[theme] || THEME_COLORS.precision;
  var color = resolved === 'dark' ? palette.dark : palette.light;
  root.style.backgroundColor = color;

  var head = document.head;
  if (head && typeof head.querySelectorAll === 'function') {
    var metas = Array.prototype.slice.call(head.querySelectorAll('meta[name="theme-color"]'));
    var primary = metas[0];
    if (!primary && typeof document.createElement === 'function' && typeof head.appendChild === 'function') {
      primary = document.createElement('meta');
      primary.setAttribute('name', 'theme-color');
      head.appendChild(primary);
    }
    if (primary) {
      primary.setAttribute('content', color);
      primary.removeAttribute('media');
    }
    for (var i = 1; i < metas.length; i += 1) {
      if (typeof metas[i].remove === 'function') {
        metas[i].remove();
      } else if (typeof head.removeChild === 'function') {
        head.removeChild(metas[i]);
      }
    }
  }
})();
