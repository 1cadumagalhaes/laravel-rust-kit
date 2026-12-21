/**
 * External CSP-safe (`script-src 'self'`) switcher controller for showcase/index.html.
 * Supports both standard 3x3 matrix variants and the optional 10 standalone originals
 * injected by templates/landing/originals/build.mjs.
 */
(function initShowcase() {
  'use strict';

  var frame = document.querySelector('[data-preview-frame]');
  var directLink = document.querySelector('[data-open-direct]');
  var statusEl = document.querySelector('[data-showcase-status]');
  var stage = document.querySelector('[data-viewport-stage]');
  var themeButtons = Array.from(document.querySelectorAll('[data-select-theme]'));
  var modeButtons = Array.from(document.querySelectorAll('[data-select-mode]'));
  var viewportButtons = Array.from(document.querySelectorAll('[data-viewport]'));
  var matrixLinks = Array.from(document.querySelectorAll('[data-matrix-link]'));
  var galleryThemeLinks = Array.from(document.querySelectorAll('[data-gallery-theme]'));
  var galleryOriginalLinks = Array.from(document.querySelectorAll('[data-gallery-original]'));
  var schemeBtn = document.querySelector('[data-preview-scheme]');

  if (!frame) return;

  var state = {
    theme: frame.getAttribute('data-current-theme') || 'precision',
    mode: frame.getAttribute('data-current-mode') || 'waitlist',
    original: null,
    viewport: 'desktop',
    dark: document.documentElement.classList.contains('dark'),
  };

  function isPlainClick(event) {
    return (
      !event.defaultPrevented &&
      event.button === 0 &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.shiftKey &&
      !event.altKey
    );
  }

  function syncShowcaseScheme(nextDark, persist) {
    state.dark = Boolean(nextDark);
    document.documentElement.classList.toggle('dark', state.dark);
    document.documentElement.classList.toggle('light', !state.dark);
    document.documentElement.style.colorScheme = state.dark ? 'dark' : 'light';
    document.documentElement.setAttribute('data-scheme-preference', state.dark ? 'dark' : 'light');
    if (persist) {
      try {
        window.localStorage.setItem('lrk-landing:scheme', state.dark ? 'dark' : 'light');
      } catch {
        // Storage may be unavailable in restricted contexts.
      }
    }
  }

  function syncFrameScheme() {
    if (state.original) return;
    try {
      var doc = frame.contentDocument;
      if (!doc || !doc.documentElement) return;
      doc.documentElement.classList.toggle('dark', state.dark);
      doc.documentElement.classList.toggle('light', !state.dark);
      doc.documentElement.style.colorScheme = state.dark ? 'dark' : 'light';
      doc.documentElement.setAttribute('data-scheme-preference', state.dark ? 'dark' : 'light');

      doc.querySelectorAll('[data-scheme-toggle]').forEach(function updateInnerToggle(btn) {
        var label = state.dark ? 'Switch to light mode' : 'Switch to dark mode';
        var text = state.dark ? 'Light' : 'Dark';
        btn.setAttribute('aria-label', label);
        btn.setAttribute('aria-pressed', state.dark ? 'true' : 'false');
        var span = btn.querySelector('[data-scheme-label]');
        if (span) span.textContent = text;

        if (!btn.getAttribute('data-showcase-bound')) {
          btn.setAttribute('data-showcase-bound', 'true');
          btn.addEventListener('click', function onInnerToggle() {
            window.setTimeout(function pullFromFrame() {
              if (state.original) return;
              var frameDoc = frame.contentDocument;
              if (!frameDoc || !frameDoc.documentElement) return;
              var frameDark = frameDoc.documentElement.classList.contains('dark');
              if (frameDark !== state.dark) {
                syncShowcaseScheme(frameDark, false);
                render();
              }
            }, 0);
          });
        }
      });
    } catch {
      // Cross-origin frame; ignore safely.
    }
  }

  function render() {
    var nextSrc = state.original
      ? 'originals/' + state.original + '/index.html'
      : 'variants/' + state.theme + '-' + state.mode + '.html';

    if (frame.getAttribute('src') !== nextSrc) {
      frame.setAttribute('src', nextSrc);
    }
    if (directLink) {
      directLink.setAttribute('href', nextSrc);
      directLink.textContent = state.original ? 'Open original' : 'Open variant';
    }
    if (stage) {
      stage.setAttribute('data-viewport-stage', state.viewport);
    }

    themeButtons.forEach(function updateTheme(btn) {
      var active = !state.original && btn.getAttribute('data-select-theme') === state.theme;
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });
    modeButtons.forEach(function updateMode(btn) {
      var active = !state.original && btn.getAttribute('data-select-mode') === state.mode;
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });
    viewportButtons.forEach(function updateVp(btn) {
      btn.setAttribute('aria-pressed', btn.getAttribute('data-viewport') === state.viewport ? 'true' : 'false');
    });
    matrixLinks.forEach(function updateLink(link) {
      var active =
        !state.original &&
        link.getAttribute('data-theme') === state.theme &&
        link.getAttribute('data-mode') === state.mode;
      if (active) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    });
    galleryThemeLinks.forEach(function updateGalleryTheme(link) {
      var active = !state.original && link.getAttribute('data-gallery-theme') === state.theme;
      if (active) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    });
    galleryOriginalLinks.forEach(function updateGalleryOriginal(link) {
      var active = state.original && link.getAttribute('data-gallery-original') === state.original;
      if (active) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    });

    if (schemeBtn) {
      schemeBtn.disabled = Boolean(state.original);
      schemeBtn.setAttribute('aria-pressed', state.dark ? 'true' : 'false');
      schemeBtn.textContent = state.dark ? 'Light preview' : 'Dark preview';
      if (state.original) {
        schemeBtn.setAttribute('title', 'Originals keep their fixed art-directed palette');
      } else {
        schemeBtn.removeAttribute('title');
      }
    }

    if (statusEl) {
      statusEl.textContent = state.original
        ? 'Previewing original ' + state.original + ' design (' + state.viewport + ', fixed palette).'
        : 'Previewing ' +
          state.theme +
          ' theme in ' +
          state.mode +
          ' mode (' +
          state.viewport +
          ', ' +
          (state.dark ? 'dark' : 'light') +
          ').';
    }
    syncFrameScheme();
  }

  themeButtons.forEach(function bindTheme(btn) {
    btn.addEventListener('click', function onClick() {
      state.original = null;
      state.theme = btn.getAttribute('data-select-theme') || 'precision';
      render();
    });
  });

  modeButtons.forEach(function bindMode(btn) {
    btn.addEventListener('click', function onClick() {
      state.original = null;
      state.mode = btn.getAttribute('data-select-mode') || 'waitlist';
      render();
    });
  });

  viewportButtons.forEach(function bindVp(btn) {
    btn.addEventListener('click', function onClick() {
      state.viewport = btn.getAttribute('data-viewport') || 'desktop';
      render();
    });
  });

  matrixLinks.forEach(function bindMatrixLink(link) {
    link.addEventListener('click', function onClick(event) {
      if (!isPlainClick(event)) return;
      event.preventDefault();
      state.original = null;
      state.theme = link.getAttribute('data-theme') || 'precision';
      state.mode = link.getAttribute('data-mode') || 'waitlist';
      render();
    });
  });

  galleryThemeLinks.forEach(function bindGalleryTheme(link) {
    link.addEventListener('click', function onClick(event) {
      if (!isPlainClick(event)) return;
      event.preventDefault();
      state.original = null;
      state.theme = link.getAttribute('data-gallery-theme') || 'precision';
      render();
    });
  });

  galleryOriginalLinks.forEach(function bindGalleryOriginal(link) {
    link.addEventListener('click', function onClick(event) {
      if (!isPlainClick(event)) return;
      event.preventDefault();
      state.original = link.getAttribute('data-gallery-original') || null;
      render();
    });
  });

  if (schemeBtn) {
    schemeBtn.addEventListener('click', function onClick() {
      if (state.original) return;
      syncShowcaseScheme(!state.dark, true);
      render();
    });
  }

  frame.addEventListener('load', syncFrameScheme);
  render();
})();
