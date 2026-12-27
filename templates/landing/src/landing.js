/**
 * Progressive enhancement script for compiled laravel-rust-kit landing pages.
 * Zero dependencies. Strict CSP compatible (`script-src 'self'`, no eval, no inline handlers).
 * Every section, diagram, screen preview, and form degrades cleanly when JS is disabled.
 */
(function initLandingPage() {
  'use strict';

  var STORAGE_KEY = 'lrk-landing:scheme';
  var THEME_COLORS = {
    precision: { light: '#f6f8fc', dark: '#05070e' },
    editorial: { light: '#f7f5f0', dark: '#131210' },
    playful: { light: '#faf8f4', dark: '#141210' },
  };
  var prefersReducedMotion =
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function syncThemeColor(resolved) {
    var root = document.documentElement;
    var theme = root.getAttribute('data-lp-theme') || 'precision';
    var palette = THEME_COLORS[theme] || THEME_COLORS.precision;
    var color = resolved === 'dark' ? palette.dark : palette.light;
    root.style.backgroundColor = color;

    var head = document.head;
    if (!head || typeof head.querySelectorAll !== 'function') {
      return;
    }
    var metas = Array.prototype.slice.call(head.querySelectorAll('meta[name="theme-color"]'));
    var primary = metas[0];
    if (!primary) {
      if (typeof document.createElement !== 'function' || typeof head.appendChild !== 'function') {
        return;
      }
      primary = document.createElement('meta');
      primary.setAttribute('name', 'theme-color');
      head.appendChild(primary);
    }
    primary.setAttribute('content', color);
    primary.removeAttribute('media');
    for (var i = 1; i < metas.length; i += 1) {
      if (typeof metas[i].remove === 'function') {
        metas[i].remove();
      } else if (typeof head.removeChild === 'function') {
        head.removeChild(metas[i]);
      }
    }
  }

  function getResolvedScheme() {
    var root = document.documentElement;
    if (root.classList.contains('dark')) return 'dark';
    if (root.classList.contains('light')) return 'light';
    return typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-color-scheme: dark)').matches
      ? 'dark'
      : 'light';
  }

  function applyScheme(next, persist) {
    var root = document.documentElement;
    var resolved = next;
    if (next === 'system') {
      resolved =
        typeof window.matchMedia === 'function' &&
        window.matchMedia('(prefers-color-scheme: dark)').matches
          ? 'dark'
          : 'light';
    }
    root.classList.toggle('dark', resolved === 'dark');
    root.classList.toggle('light', resolved === 'light');
    root.style.colorScheme = resolved;
    root.setAttribute('data-scheme-preference', next);
    syncThemeColor(resolved);

    if (persist) {
      try {
        window.localStorage.setItem(STORAGE_KEY, next);
      } catch {
        // Ignore storage errors in restricted browsing contexts.
      }
    }

    document.querySelectorAll('[data-scheme-toggle]').forEach(function updateToggle(btn) {
      var label = resolved === 'dark' ? 'Switch to light mode' : 'Switch to dark mode';
      var text = resolved === 'dark' ? 'Light' : 'Dark';
      btn.setAttribute('aria-label', label);
      btn.setAttribute('aria-pressed', resolved === 'dark' ? 'true' : 'false');
      var span = btn.querySelector('[data-scheme-label]');
      if (span) span.textContent = text;
    });
  }

  // 1. Color scheme toggle
  (function setupSchemeToggle() {
    var initial = document.documentElement.getAttribute('data-scheme-preference') || 'system';
    applyScheme(initial, false);

    document.querySelectorAll('[data-scheme-toggle]').forEach(function bindToggle(btn) {
      btn.addEventListener('click', function onToggle() {
        var next = getResolvedScheme() === 'dark' ? 'light' : 'dark';
        applyScheme(next, true);
      });
    });

    if (typeof window.matchMedia === 'function') {
      var mq = window.matchMedia('(prefers-color-scheme: dark)');
      var onChange = function handleSystemChange() {
        var pref = document.documentElement.getAttribute('data-scheme-preference') || 'system';
        if (pref === 'system') applyScheme('system', false);
      };
      if (typeof mq.addEventListener === 'function') {
        mq.addEventListener('change', onChange);
      }
    }
  })();

  // 2. Precision exploded stack layer explorer
  document.querySelectorAll('[data-stack-explorer]').forEach(function setupExplorer(root) {
    var triggers = Array.from(root.querySelectorAll('[data-stack-trigger]'));
    var panels = Array.from(root.querySelectorAll('[data-stack-panel]'));
    if (!triggers.length || !panels.length) return;

    function selectLayer(id) {
      triggers.forEach(function updateBtn(btn) {
        btn.setAttribute('aria-pressed', btn.getAttribute('data-stack-trigger') === id ? 'true' : 'false');
      });
      panels.forEach(function updatePanel(panel) {
        panel.hidden = panel.getAttribute('data-stack-panel') !== id;
      });
    }

    triggers.forEach(function bindBtn(btn) {
      btn.addEventListener('click', function onClick() {
        var id = btn.getAttribute('data-stack-trigger');
        if (id) selectLayer(id);
      });
    });

    var first = triggers[0].getAttribute('data-stack-trigger');
    if (first) selectLayer(first);
  });

  // 3. Precision app preview switcher (Workspace UI / Billing Matrix)
  document.querySelectorAll('[data-screen-switcher]').forEach(function setupSwitcher(tablist) {
    var tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
    var container = tablist.closest('section');
    var panels = container ? Array.from(container.querySelectorAll('[data-screen-panels] [role="tabpanel"]')) : [];
    if (!tabs.length || !panels.length) return;

    function activate(target, focusTab) {
      var targetId = target.getAttribute('aria-controls');
      tabs.forEach(function updateTab(tab) {
        var sel = tab === target;
        tab.setAttribute('aria-selected', sel ? 'true' : 'false');
        tab.setAttribute('tabindex', sel ? '0' : '-1');
      });
      panels.forEach(function updatePanel(panel) {
        panel.hidden = panel.id !== targetId;
      });
      if (focusTab) target.focus();
    }

    tabs.forEach(function bindTab(tab, idx) {
      tab.addEventListener('click', function onClick() {
        activate(tab, false);
      });
      tab.addEventListener('keydown', function onKeydown(event) {
        var nextIdx = idx;
        if (event.key === 'ArrowRight') nextIdx = (idx + 1) % tabs.length;
        else if (event.key === 'ArrowLeft') nextIdx = (idx - 1 + tabs.length) % tabs.length;
        else if (event.key === 'Home') nextIdx = 0;
        else if (event.key === 'End') nextIdx = tabs.length - 1;
        else return;
        event.preventDefault();
        activate(tabs[nextIdx], true);
      });
    });

    activate(tabs[0], false);
  });

  // 4. Restrained scroll-linked stack parallax + subtle section reveal
  if (!prefersReducedMotion) {
    var stackEl = document.querySelector('[data-parallax="stack"]');
    if (stackEl && typeof window.addEventListener === 'function') {
      var ticking = false;
      window.addEventListener(
        'scroll',
        function onScroll() {
          if (ticking) return;
          ticking = true;
          window.requestAnimationFrame(function updateParallax() {
            var y = Math.min(window.scrollY || 0, 720);
            var shift = (y * 0.065).toFixed(1);
            stackEl.style.setProperty('--stack-shift', shift + 'px');
            ticking = false;
          });
        },
        { passive: true },
      );
    }

    if (typeof window.IntersectionObserver === 'function') {
      var revealItems = Array.from(document.querySelectorAll('[data-reveal]'));
      var observer = new IntersectionObserver(
        function onIntersect(entries) {
          entries.forEach(function handle(entry) {
            if (entry.isIntersecting) {
              entry.target.classList.remove('is-pending');
              entry.target.classList.add('is-visible');
              observer.unobserve(entry.target);
            }
          });
        },
        { threshold: 0.12 },
      );
      revealItems.forEach(function watch(el) {
        var rect = el.getBoundingClientRect();
        if (rect.top < window.innerHeight * 0.92) {
          el.classList.add('is-visible');
        } else {
          el.classList.add('is-pending');
          observer.observe(el);
        }
      });
    }
  }

  // 5. Interactive technical console tabs
  document.querySelectorAll('[data-console]').forEach(function setupConsole(consoleRoot) {
    var tabs = Array.from(consoleRoot.querySelectorAll('[role="tab"]'));
    var panels = Array.from(consoleRoot.querySelectorAll('[role="tabpanel"]'));
    var copyBtn = consoleRoot.querySelector('[data-copy-active]');
    var statusEl = consoleRoot.querySelector('[data-console-status]');

    if (!tabs.length || !panels.length) return;

    function activateTab(targetTab, focusTab) {
      var targetId = targetTab.getAttribute('aria-controls');
      tabs.forEach(function updateTab(tab) {
        var selected = tab === targetTab;
        tab.setAttribute('aria-selected', selected ? 'true' : 'false');
        tab.setAttribute('tabindex', selected ? '0' : '-1');
      });
      panels.forEach(function updatePanel(panel) {
        panel.hidden = panel.id !== targetId;
      });
      if (focusTab) targetTab.focus();
    }

    tabs.forEach(function bindTab(tab, index) {
      tab.addEventListener('click', function onClick() {
        activateTab(tab, false);
      });
      tab.addEventListener('keydown', function onKeydown(event) {
        var nextIndex = index;
        if (event.key === 'ArrowRight') nextIndex = (index + 1) % tabs.length;
        else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + tabs.length) % tabs.length;
        else if (event.key === 'Home') nextIndex = 0;
        else if (event.key === 'End') nextIndex = tabs.length - 1;
        else return;
        event.preventDefault();
        activateTab(tabs[nextIndex], true);
      });
    });

    var initialTab =
      tabs.find(function isSelected(t) {
        return t.getAttribute('aria-selected') === 'true';
      }) || tabs[0];
    activateTab(initialTab, false);

    if (copyBtn) {
      copyBtn.addEventListener('click', function onCopy() {
        var activePanel = panels.find(function isVisible(p) {
          return !p.hidden;
        });
        var codeEl = activePanel ? activePanel.querySelector('pre code') : null;
        if (!codeEl) return;
        var text = codeEl.textContent || '';

        function reportCopied(ok) {
          if (statusEl) {
            statusEl.textContent = ok
              ? 'Snippet copied to clipboard.'
              : 'Select and copy the snippet manually.';
          }
          copyBtn.textContent = ok ? 'Copied' : 'Copy failed';
          window.setTimeout(function resetLabel() {
            copyBtn.textContent = 'Copy snippet';
          }, 1800);
        }

        if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
          navigator.clipboard.writeText(text).then(
            function ok() {
              reportCopied(true);
            },
            function err() {
              reportCopied(false);
            },
          );
        } else {
          reportCopied(false);
        }
      });
    }
  });

  // 6. Interactive module builder chips (updates CLI snippet live)
  document.querySelectorAll('[data-module-builder]').forEach(function setupBuilder(builder) {
    var chips = Array.from(builder.querySelectorAll('[data-module-chip]'));
    var countEl = builder.querySelector('[data-module-count]');
    var cliOutput = document.querySelector('[data-cli-dynamic]');
    if (!chips.length) return;

    function syncCommand() {
      var selected = chips
        .filter(function isPressed(chip) {
          return chip.getAttribute('aria-pressed') === 'true';
        })
        .map(function getId(chip) {
          return chip.getAttribute('data-module-chip');
        });
      if (countEl) {
        countEl.textContent = String(selected.length) + ' selected';
      }
      if (cliOutput) {
        var moduleFlag = selected.length ? selected.join(',') : 'auth';
        cliOutput.textContent =
          'cargo run -p kit-cli -- new my-app \\\n' +
          '  --account-mode both \\\n' +
          '  --modules ' +
          moduleFlag +
          ' \\\n' +
          '  --billing-providers stripe,abacate_pay \\\n' +
          '  --frontend vue \\\n' +
          '  --kit-path "$PWD"';
      }
    }

    chips.forEach(function bindChip(chip) {
      chip.addEventListener('click', function onClick() {
        var pressed = chip.getAttribute('aria-pressed') === 'true';
        chip.setAttribute('aria-pressed', pressed ? 'false' : 'true');
        syncCommand();
      });
    });

    syncCommand();
  });

  // 7. Before/after comparison switcher
  document.querySelectorAll('[data-compare-root]').forEach(function setupCompare(root) {
    var buttons = Array.from(root.querySelectorAll('[data-compare-view]'));
    var wrap = root.querySelector('[data-compare-wrap]');
    if (!buttons.length || !wrap) return;

    buttons.forEach(function bindButton(btn) {
      btn.addEventListener('click', function onClick() {
        var view = btn.getAttribute('data-compare-view') || 'both';
        wrap.setAttribute('data-view', view);
        buttons.forEach(function updateBtn(other) {
          other.setAttribute('aria-pressed', other === btn ? 'true' : 'false');
        });
      });
    });
  });

  // 8. Playful scrapbook walkthrough synced with SVG architecture diagram
  document.querySelectorAll('[data-walkthrough]').forEach(function setupWalkthrough(root) {
    var steps = Array.from(root.querySelectorAll('[data-walkthrough-step]'));
    var triggers = Array.from(root.querySelectorAll('[data-walkthrough-trigger]'));
    var svgNodes = Array.from(root.querySelectorAll('[data-svg-node]'));
    if (!steps.length) return;

    function setActive(nodeId) {
      steps.forEach(function updateStep(step) {
        var active = step.getAttribute('data-svg-target') === nodeId;
        step.setAttribute('data-active', active ? 'true' : 'false');
        var btn = step.querySelector('[data-walkthrough-trigger]');
        if (btn) {
          if (active) btn.setAttribute('aria-current', 'step');
          else btn.removeAttribute('aria-current');
        }
      });
      svgNodes.forEach(function updateNode(node) {
        var matches = node.getAttribute('data-svg-node') === nodeId;
        node.setAttribute('data-dimmed', matches ? 'false' : 'true');
      });
    }

    triggers.forEach(function bindTrigger(btn) {
      btn.addEventListener('click', function onClick() {
        var target = btn.getAttribute('data-svg-target');
        if (target) setActive(target);
      });
    });

    var firstTarget = steps[0].getAttribute('data-svg-target');
    if (firstTarget) setActive(firstTarget);
  });

  // 9. Accessible progressive form validation & honest demo-mode handling
  function readAmount(input) {
    var raw = String(input.value === undefined || input.value === null ? '' : input.value).trim();
    if (!raw) return NaN;
    var parsed = Number(raw);
    return typeof parsed === 'number' && parsed === parsed && parsed !== Infinity && parsed !== -Infinity
      ? parsed
      : NaN;
  }

  document.querySelectorAll('form[data-lp-form]').forEach(function setupForm(form) {
    var isDemo = form.getAttribute('data-demo') === 'true';
    var statusEl = form.querySelector('[data-form-status]');

    form.noValidate = true;

    if (isDemo) {
      form.querySelectorAll('[data-demo-submit]').forEach(function enableDemoSubmit(btn) {
        btn.disabled = false;
      });
    }

    function clearFieldError(input) {
      input.removeAttribute('aria-invalid');
      var errId = input.getAttribute('data-error-id');
      if (errId) {
        var errEl = document.getElementById(errId);
        if (errEl) errEl.textContent = '';
      }
    }

    function setFieldError(input, message) {
      input.setAttribute('aria-invalid', 'true');
      var errId = input.getAttribute('data-error-id');
      if (errId) {
        var errEl = document.getElementById(errId);
        if (errEl) errEl.textContent = message;
      }
    }

    function validateField(input) {
      var val = (input.value || '').trim();
      var required = input.hasAttribute('required');
      var type = (input.getAttribute('type') || '').toLowerCase();

      if (required && !val) {
        return 'Please fill out this required field.';
      }
      if (val && input.hasAttribute('data-pwyw-amount')) {
        var amount = Number(val);
        if (typeof amount !== 'number' || amount !== amount || amount === Infinity || amount === -Infinity) {
          return 'Enter a numeric amount (digits only).';
        }
        if (amount < 0) {
          return 'Enter an amount of 0 or more.';
        }
        var minAttr = input.getAttribute('data-min-amount');
        var min = minAttr === null || minAttr === '' ? 0 : Number(minAttr);
        if (typeof min !== 'number' || min !== min || min < 0) min = 0;
        var allowZero = input.getAttribute('data-allow-zero') === 'true';
        if (!allowZero) {
          if (amount === 0) {
            return 'This offer has no free option. Enter at least ' + min + '.';
          }
          if (amount < min) {
            return 'Enter an amount of at least ' + min + '.';
          }
        } else if (amount !== 0 && amount < min) {
          return 'Enter 0 for the free option, or at least ' + min + '.';
        }
      }
      if (val && type === 'email' && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(val)) {
        return 'Enter a valid email address (for example, name@company.com).';
      }
      if (val && type === 'url') {
        try {
          var parsed = new URL(val);
          if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
            return 'Enter a full URL starting with https://.';
          }
        } catch {
          return 'Enter a full URL starting with https://.';
        }
      }
      return '';
    }

    form.querySelectorAll('input, select, textarea').forEach(function bindInput(input) {
      input.addEventListener('input', function onInput() {
        if (input.getAttribute('aria-invalid') === 'true') {
          if (!validateField(input)) clearFieldError(input);
        }
      });
    });

    form.addEventListener('submit', function onSubmit(event) {
      if (isDemo) {
        event.preventDefault();
      }
      var fields = Array.from(form.querySelectorAll('input, select, textarea')).filter(
        function isUserField(el) {
          return el.type !== 'hidden' && !el.disabled;
        },
      );
      var firstInvalid = null;

      if (statusEl) {
        statusEl.textContent = '';
        statusEl.className = 'form-status';
        statusEl.setAttribute('role', 'status');
      }

      fields.forEach(function check(input) {
        var msg = validateField(input);
        if (msg) {
          setFieldError(input, msg);
          if (!firstInvalid) firstInvalid = input;
        } else {
          clearFieldError(input);
        }
      });

      if (firstInvalid) {
        event.preventDefault();
        if (statusEl) {
          statusEl.className = 'form-status form-status--error';
          statusEl.setAttribute('role', 'alert');
          statusEl.textContent = 'Check the highlighted field before continuing.';
        }
        firstInvalid.focus();
        return;
      }

      if (isDemo) {
        event.preventDefault();
        if (statusEl) {
          statusEl.className = 'form-status form-status--demo';
          statusEl.setAttribute('role', 'status');
          statusEl.textContent =
            'Demo preview only: your input passed local validation, and NOTHING was sent or saved. Configure a live POST endpoint before publishing.';
        }
        return;
      }
    });
  });

  // 10. Safe demo-mode checkout buttons (never fake a purchase)
  document.querySelectorAll('[data-demo-checkout]').forEach(function setupDemoCheckout(btn) {
    btn.addEventListener('click', function onClick(event) {
      event.preventDefault();
      var planName = btn.getAttribute('data-plan-name') || 'this plan';
      var statusId = btn.getAttribute('data-status-id');
      var statusEl = statusId ? document.getElementById(statusId) : null;
      if (statusEl) {
        statusEl.className = 'form-status form-status--demo';
        statusEl.setAttribute('role', 'status');
        statusEl.textContent =
          'Demo pricing preview: "' +
          planName +
          '" is not connected to a live checkout URL yet. Set demo: false and supply an https:// checkoutUrl before launch.';
      }
    });
  });

  // 11. Billing interval switch (WAI-ARIA radiogroup) for sale plans and PWYW
  function findScope(el, selector) {
    var node = el;
    while (node) {
      if (typeof node.closest === 'function') {
        var found = node.closest(selector);
        if (found) return found;
      }
      node = node.parentNode;
    }
    return null;
  }

  document.querySelectorAll('[data-billing-toggle]').forEach(function setupBillingToggle(group) {
    if (!group || typeof group.querySelectorAll !== 'function') return;
    var buttons = Array.from(group.querySelectorAll('[data-billing-interval]'));
    if (!buttons.length) return;

    var scope =
      findScope(group, '.conversion-shell') || group.parentNode ||
      (typeof document.querySelector === 'function' ? document.querySelector('main') : null) ||
      null;
    var statusEl =
      scope && typeof scope.querySelector === 'function'
        ? scope.querySelector('[data-billing-status]')
        : null;

    function labelFor(intervalId) {
      for (var i = 0; i < buttons.length; i += 1) {
        if (buttons[i].getAttribute('data-billing-interval') === intervalId) {
          return String(buttons[i].textContent || '').trim() || intervalId;
        }
      }
      return intervalId;
    }

    function applyInterval(intervalId, focus) {
      if (!intervalId) return;
      buttons.forEach(function updateButton(btn) {
        var active = btn.getAttribute('data-billing-interval') === intervalId;
        btn.setAttribute('aria-checked', active ? 'true' : 'false');
        btn.setAttribute('tabindex', active ? '0' : '-1');
        if (active && focus && typeof btn.focus === 'function') btn.focus();
      });

      if (statusEl) {
        statusEl.textContent = 'Billing interval: ' + labelFor(intervalId);
      }

      if (!scope || typeof scope.querySelectorAll !== 'function') return;

      var ids = buttons
        .map(function idOf(btn) {
          return btn.getAttribute('data-billing-interval');
        })
        .filter(Boolean);

      Array.from(scope.querySelectorAll('[data-plan-card]')).forEach(function updateCard(card) {
        if (!card || typeof card.getAttribute !== 'function') return;
        ids.forEach(function toggleNodes(id) {
          ['[data-price-', '[data-cycle-', '[data-note-'].forEach(function hideKind(prefix) {
            var el = typeof card.querySelector === 'function' ? card.querySelector(prefix + id + ']') : null;
            if (el) el.hidden = id !== intervalId;
          });
        });

        // Only ever navigate to an https:// checkout URL; never in demo mode.
        var cta = typeof card.querySelector === 'function' ? card.querySelector('[data-plan-cta]') : null;
        var candidate = card.getAttribute('data-checkout-' + intervalId);
        if (
          cta &&
          typeof cta.setAttribute === 'function' &&
          typeof candidate === 'string' &&
          candidate.indexOf('https://') === 0
        ) {
          cta.setAttribute('href', candidate);
        }
      });

      Array.from(scope.querySelectorAll('[data-pwyw-preset-group]')).forEach(function updateGroup(el) {
        el.hidden = el.getAttribute('data-pwyw-preset-group') !== intervalId;
      });

      var intervalInput = scope.querySelector('[data-pwyw-interval-input]');
      if (intervalInput) intervalInput.value = intervalId;
    }

    buttons.forEach(function bindButton(btn, index) {
      btn.addEventListener('click', function onClick() {
        applyInterval(btn.getAttribute('data-billing-interval'), false);
      });
      btn.addEventListener('keydown', function onKeydown(event) {
        if (!event) return;
        var nextIndex = index;
        if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
          nextIndex = (index + 1) % buttons.length;
        } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
          nextIndex = (index - 1 + buttons.length) % buttons.length;
        } else if (event.key === 'Home') {
          nextIndex = 0;
        } else if (event.key === 'End') {
          nextIndex = buttons.length - 1;
        } else {
          return;
        }
        event.preventDefault();
        applyInterval(buttons[nextIndex].getAttribute('data-billing-interval'), true);
      });
    });
  });

  // 12. Pay-what-you-want preset, amount and CTA-label sync
  document.querySelectorAll('form[data-lp-pwyw]').forEach(function setupPwyw(form) {
    if (!form || typeof form.querySelector !== 'function') return;
    var amountInput = form.querySelector('[data-pwyw-amount]');
    if (!amountInput) return;
    var submitButton = form.querySelector('[data-pwyw-submit]');
    var allowZero = amountInput.getAttribute('data-allow-zero') === 'true';

    function presetButtons() {
      return typeof form.querySelectorAll === 'function'
        ? Array.from(form.querySelectorAll('[data-pwyw-preset]'))
        : [];
    }

    function sync() {
      var amount = readAmount(amountInput);
      var isNumber = amount === amount && amount !== Infinity && amount !== -Infinity;

      presetButtons().forEach(function updatePreset(btn) {
        var presetAmount = Number(btn.getAttribute('data-amount'));
        var pressed = isNumber && presetAmount === amount;
        btn.setAttribute('aria-pressed', pressed ? 'true' : 'false');
      });

      if (submitButton && typeof submitButton.setAttribute === 'function') {
        var isFree = allowZero && isNumber && amount === 0;
        var label = submitButton.getAttribute(
          isFree ? 'data-free-cta-label' : 'data-cta-label',
        );
        if (label) submitButton.textContent = label;
      }
    }

    presetButtons().forEach(function bindPreset(btn) {
      btn.addEventListener('click', function onClick() {
        var raw = btn.getAttribute('data-amount');
        if (raw === null) return;
        amountInput.value = raw;
        if (amountInput.getAttribute('aria-invalid') === 'true') {
          amountInput.removeAttribute('aria-invalid');
          var errId = amountInput.getAttribute('data-error-id');
          if (errId && typeof document.getElementById === 'function') {
            var errEl = document.getElementById(errId);
            if (errEl) errEl.textContent = '';
          }
        }
        sync();
      });
    });

    amountInput.addEventListener('input', sync);

    sync();
  });
})();
