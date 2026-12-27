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

      if (typeof window.lrkTrackEvent === 'function') {
        var lpMode = document.documentElement.getAttribute('data-lp-mode') || 'unknown';
        if (form.hasAttribute('data-lp-pwyw') || lpMode === 'pwyw') {
          var pwywProps = { mode: lpMode };
          var intervalEl =
            typeof form.querySelector === 'function'
              ? form.querySelector('[data-pwyw-interval-input]')
              : null;
          var intervalVal = intervalEl && typeof intervalEl.value === 'string' ? intervalEl.value.trim() : '';
          if (!intervalVal && typeof document.querySelector === 'function') {
            var checkedInterval = document.querySelector(
              '[data-billing-toggle] [data-billing-interval][aria-checked="true"]',
            );
            if (checkedInterval) {
              intervalVal = checkedInterval.getAttribute('data-billing-interval') || '';
            }
          }
          if (intervalVal) pwywProps.interval = intervalVal;
          window.lrkTrackEvent('lp_pwyw_submit', pwywProps);
        } else if (
          lpMode === 'lead' ||
          (typeof form.querySelector === 'function' && form.querySelector('[id^="lead-"]'))
        ) {
          window.lrkTrackEvent('lp_lead_submit', { mode: lpMode });
        } else if (
          lpMode === 'waitlist' ||
          (typeof form.querySelector === 'function' && form.querySelector('#waitlist-email'))
        ) {
          window.lrkTrackEvent('lp_waitlist_submit', { mode: lpMode });
        }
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

  // 13. Consent-gated analytics (GA4, PostHog, Plausible, Umami, Custom) & funnel tracking
  (function setupAnalytics() {
    var DEFAULT_ENDPOINT = '/telemetry/config.json';
    var DEFAULT_POLICY_VERSION = '2026-12';
    var CONSENT_PREFIX = 'lrk-telemetry-consent:';
    var CONSENT_COOKIE = 'kit_consent';
    var CONSENT_MAX_AGE = 31536000;
    var MAX_QUEUE = 50;
    var ALLOWED_PROVIDERS = {
      none: true,
      ga4: true,
      plausible: true,
      posthog: true,
      umami: true,
      custom: true,
    };
    var GA4_ID_RE = /^G-[A-Za-z0-9]{4,32}$/;
    var CONTROL_CHARS_RE = /[\u0000-\u001f\u007f]/;
    var CONTROL_OR_SPACE_RE = /[\u0000-\u001f\u007f\s]/;
    var PII_KEY_RE =
      /email|password|token|secret|cpf|cnpj|tax_?id|phone|credit_?card|card_?number|authorization|cookie/i;
    var URL_KEY_RE = /path|url|href|page|location|referrer/i;
    var THANKS_PATH_RE = /(\/checkout\/public\/thanks\/)[^/?#\s]+/gi;

    var activeConfig = null;
    var consentRecord = null;
    var scriptLoaded = false;
    var providerReady = false;
    var pageViewSent = false;
    var pendingQueue = [];
    var consentBarEl = null;

    function normalizeProvider(raw) {
      if (typeof raw !== 'string') return 'none';
      var lower = raw.trim().toLowerCase();
      if (lower === 'google_analytics') return 'ga4';
      return ALLOWED_PROVIDERS[lower] ? lower : 'none';
    }

    function isSafeScriptUrl(value) {
      if (typeof value !== 'string' || !value || CONTROL_OR_SPACE_RE.test(value)) return false;
      try {
        var parsed = new URL(value);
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

    function isSafeOrigin(value) {
      if (typeof value !== 'string' || !value || CONTROL_OR_SPACE_RE.test(value)) return false;
      try {
        var parsed = new URL(value);
        return (
          parsed.protocol === 'https:' &&
          parsed.hostname !== '' &&
          parsed.username === '' &&
          parsed.password === '' &&
          parsed.pathname === '/' &&
          value.slice('https://'.length).indexOf('/') === -1 &&
          parsed.search === '' &&
          parsed.hash === '' &&
          value.indexOf('?') === -1 &&
          value.indexOf('#') === -1
        );
      } catch {
        return false;
      }
    }

    function isSafeEndpoint(value) {
      if (typeof value !== 'string' || !value || CONTROL_OR_SPACE_RE.test(value)) return false;
      return value.charAt(0) === '/' && value.slice(0, 2) !== '//';
    }

    function isSafePolicyVersion(value) {
      return typeof value === 'string' && value.trim().length > 0 && !CONTROL_CHARS_RE.test(value);
    }

    function isSafeSiteId(value) {
      if (typeof value !== 'string' || CONTROL_CHARS_RE.test(value)) return null;
      var trimmed = value.trim();
      return trimmed.length > 0 ? trimmed : null;
    }

    function sanitizeStringValue(value, isUrlLike) {
      var out = value.replace(THANKS_PATH_RE, '$1[redacted]');
      if (
        isUrlLike ||
        out.charAt(0) === '/' ||
        out.indexOf('http://') === 0 ||
        out.indexOf('https://') === 0
      ) {
        out = out.split('#')[0].split('?')[0];
      }
      return out.length > 200 ? out.slice(0, 200) : out;
    }

    function sanitizeProps(rawProps) {
      var clean = {};
      if (!rawProps || typeof rawProps !== 'object' || Array.isArray(rawProps)) return clean;
      var keys = Object.keys(rawProps);
      for (var i = 0; i < keys.length; i += 1) {
        var key = keys[i];
        if (!key || PII_KEY_RE.test(key)) continue;
        var val = rawProps[key];
        if (typeof val === 'string') {
          clean[key] = sanitizeStringValue(val, URL_KEY_RE.test(key));
        } else if (typeof val === 'number') {
          if (val === val && val !== Infinity && val !== -Infinity) clean[key] = val;
        } else if (typeof val === 'boolean') {
          clean[key] = val;
        }
      }
      return clean;
    }

    function getSanitizedLocation() {
      var loc = window.location;
      if (!loc || typeof loc !== 'object') return { path: '/', location: '/' };
      var rawPath = typeof loc.pathname === 'string' && loc.pathname ? loc.pathname : '/';
      var cleanPath = sanitizeStringValue(rawPath, true);
      var origin = typeof loc.origin === 'string' && loc.origin && loc.origin !== 'null' ? loc.origin : '';
      return {
        path: cleanPath,
        location: origin ? sanitizeStringValue(origin + cleanPath, true) : cleanPath,
      };
    }

    function readConsent(policyVersion) {
      try {
        if (!window.localStorage || typeof window.localStorage.getItem !== 'function') return null;
        var raw = window.localStorage.getItem(CONSENT_PREFIX + policyVersion);
        if (!raw) return null;
        var parsed = JSON.parse(raw);
        if (
          !parsed ||
          typeof parsed !== 'object' ||
          parsed.essential !== true ||
          typeof parsed.analytics !== 'boolean' ||
          typeof parsed.errorReporting !== 'boolean' ||
          parsed.policyVersion !== policyVersion ||
          typeof parsed.updatedAt !== 'string' ||
          !parsed.updatedAt.trim()
        ) {
          return null;
        }
        return parsed;
      } catch {
        return null;
      }
    }

    function writeConsent(policyVersion, granted) {
      var record = {
        essential: true,
        analytics: Boolean(granted),
        errorReporting: Boolean(granted),
        policyVersion: policyVersion,
        updatedAt: new Date().toISOString(),
      };
      try {
        if (window.localStorage && typeof window.localStorage.setItem === 'function') {
          window.localStorage.setItem(CONSENT_PREFIX + policyVersion, JSON.stringify(record));
        }
      } catch {
        // Ignore storage errors in restricted browsing contexts.
      }
      try {
        var isHttps = window.location && window.location.protocol === 'https:';
        var value = record.analytics || record.errorReporting ? 'granted' : 'denied';
        document.cookie =
          CONSENT_COOKIE +
          '=' +
          value +
          '; Path=/; Max-Age=' +
          CONSENT_MAX_AGE +
          '; SameSite=Lax' +
          (isHttps ? '; Secure' : '');
      } catch {
        // Ignore cookie errors in restricted browsing contexts.
      }
      consentRecord = record;
      return record;
    }

    function readStaticConfig() {
      var root = document.documentElement;
      if (!root || typeof root.getAttribute !== 'function') return null;
      var provider = normalizeProvider(root.getAttribute('data-analytics-provider'));
      if (provider === 'none') return null;
      var pv = root.getAttribute('data-analytics-policy-version');
      var scriptUrl = root.getAttribute('data-analytics-script-url');
      var apiHost = root.getAttribute('data-analytics-api-host');
      return {
        source: 'static',
        enabled: true,
        configured: true,
        policyVersion: isSafePolicyVersion(pv) ? pv : DEFAULT_POLICY_VERSION,
        provider: provider,
        scriptUrl: isSafeScriptUrl(scriptUrl) ? scriptUrl : null,
        siteId: isSafeSiteId(root.getAttribute('data-analytics-site-id')),
        apiHost: isSafeOrigin(apiHost) ? apiHost : null,
      };
    }

    function parseRuntimeConfig(payload) {
      if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return null;
      if (payload.configured !== true && payload.enabled !== true) return null;
      var pv = payload.consentPolicyVersion;
      return {
        source: 'runtime',
        enabled: payload.enabled === true,
        configured: payload.configured === true,
        policyVersion: isSafePolicyVersion(pv) ? pv : DEFAULT_POLICY_VERSION,
        provider: normalizeProvider(payload.analyticsProvider),
        scriptUrl: isSafeScriptUrl(payload.analyticsScriptUrl) ? payload.analyticsScriptUrl : null,
        siteId: isSafeSiteId(payload.analyticsSiteId),
        apiHost: isSafeOrigin(payload.analyticsApiHost) ? payload.analyticsApiHost : null,
      };
    }

    function fetchRuntimeConfig(endpoint) {
      if (typeof window.fetch !== 'function') return null;
      try {
        var req = window.fetch(endpoint, { credentials: 'same-origin' });
        if (!req || typeof req.then !== 'function') return null;
        return req.then(
          function onResponse(res) {
            if (!res || !res.ok || typeof res.json !== 'function') return null;
            return res.json().then(parseRuntimeConfig, function onJsonErr() {
              return null;
            });
          },
          function onNetworkErr() {
            return null;
          },
        );
      } catch {
        return null;
      }
    }

    function resolvePostHogScriptUrl(config) {
      if (config.scriptUrl) return config.scriptUrl;
      var apiHost = config.apiHost || 'https://us.i.posthog.com';
      if (/\.i\.posthog\.com$/i.test(apiHost)) {
        return apiHost.replace(/\.i\.posthog\.com$/i, '-assets.i.posthog.com') + '/static/array.js';
      }
      return apiHost + '/static/array.js';
    }

    function appendAnalyticsScript(src, attrs, onLoad) {
      if (!isSafeScriptUrl(src)) return null;
      if (
        typeof document.querySelector === 'function' &&
        document.querySelector('script[data-lrk-telemetry="analytics"]')
      ) {
        if (typeof onLoad === 'function') onLoad();
        return null;
      }
      if (typeof document.createElement !== 'function') return null;
      var parent = document.head || document.documentElement;
      if (!parent || typeof parent.appendChild !== 'function') return null;

      var script = document.createElement('script');
      script.async = true;
      script.defer = true;
      script.src = src;
      script.referrerPolicy = 'no-referrer';
      script.setAttribute('data-lrk-telemetry', 'analytics');
      if (attrs) {
        var attrKeys = Object.keys(attrs);
        for (var i = 0; i < attrKeys.length; i += 1) {
          var k = attrKeys[i];
          if (attrs[k]) script.setAttribute(k, attrs[k]);
        }
      }
      if (typeof onLoad === 'function' && typeof script.addEventListener === 'function') {
        script.addEventListener('load', onLoad);
      }
      parent.appendChild(script);
      return script;
    }

    function sendToProvider(eventName, props) {
      if (!activeConfig) return false;
      var provider = activeConfig.provider;
      if (provider === 'ga4') {
        if (typeof window.gtag === 'function') {
          window.gtag('event', eventName, props);
          return true;
        }
        return false;
      }
      if (provider === 'posthog') {
        if (window.posthog && typeof window.posthog.capture === 'function') {
          var phEvent = eventName === 'page_view' ? '$pageview' : eventName;
          window.posthog.capture(phEvent, props);
          return true;
        }
        return false;
      }
      if (provider === 'plausible') {
        if (eventName === 'page_view') return true;
        if (typeof window.plausible === 'function') {
          if (Object.keys(props).length > 0) {
            window.plausible(eventName, { props: props });
          } else {
            window.plausible(eventName);
          }
          return true;
        }
        return false;
      }
      if (provider === 'umami') {
        if (eventName === 'page_view') return true;
        if (window.umami && typeof window.umami.track === 'function') {
          window.umami.track(eventName, props);
          return true;
        }
        return false;
      }
      if (provider === 'custom') {
        if (window.lrkAnalytics && typeof window.lrkAnalytics.track === 'function') {
          window.lrkAnalytics.track(eventName, props);
          return true;
        }
        return false;
      }
      return true;
    }

    function flushQueue() {
      if (!providerReady || !pendingQueue.length) return;
      var remaining = [];
      for (var i = 0; i < pendingQueue.length; i += 1) {
        var entry = pendingQueue[i];
        if (!sendToProvider(entry.event, entry.props)) {
          remaining.push(entry);
        }
      }
      pendingQueue = remaining;
    }

    function fireInitialPageView() {
      if (pageViewSent || !activeConfig) return;
      if (activeConfig.provider !== 'ga4' && activeConfig.provider !== 'posthog') return;
      pageViewSent = true;
      var loc = getSanitizedLocation();
      sendToProvider('page_view', {
        page_path: loc.path,
        page_location: loc.location,
      });
    }

    function loadProvider(config) {
      if (scriptLoaded || !config || config.provider === 'none') return;
      if (config.source === 'runtime' && config.enabled !== true) return;
      activeConfig = config;
      var provider = config.provider;

      if (provider === 'ga4') {
        if (!config.siteId || !GA4_ID_RE.test(config.siteId)) return;
        var gaUrl =
          config.scriptUrl ||
          'https://www.googletagmanager.com/gtag/js?id=' + encodeURIComponent(config.siteId);
        if (!isSafeScriptUrl(gaUrl)) return;
        scriptLoaded = true;
        window.dataLayer = window.dataLayer || [];
        window.gtag =
          window.gtag ||
          function gtag() {
            window.dataLayer.push(arguments);
          };
        window.gtag('js', new Date());
        window.gtag('config', config.siteId, { send_page_view: false });
        appendAnalyticsScript(gaUrl, null, function onGaLoad() {
          providerReady = true;
          flushQueue();
        });
        providerReady = true;
        fireInitialPageView();
        flushQueue();
        return;
      }

      if (provider === 'posthog') {
        if (!config.siteId && !config.scriptUrl) return;
        var apiHost = config.apiHost || 'https://us.i.posthog.com';
        var phUrl = resolvePostHogScriptUrl(config);
        if (!isSafeScriptUrl(phUrl)) return;
        scriptLoaded = true;

        var phInitialized = false;
        var initPostHog = function initPh() {
          if (phInitialized) return;
          if (window.posthog && typeof window.posthog.init === 'function') {
            phInitialized = true;
            if (config.siteId) {
              window.posthog.init(config.siteId, {
                api_host: apiHost,
                capture_pageview: false,
                disable_session_recording: true,
              });
            }
            providerReady = true;
            fireInitialPageView();
            flushQueue();
          }
        };

        var phAttrs = { crossorigin: 'anonymous' };
        if (config.siteId) phAttrs['data-project-key'] = config.siteId;
        appendAnalyticsScript(phUrl, phAttrs, initPostHog);
        if (window.posthog && typeof window.posthog.init === 'function') {
          initPostHog();
        }
        return;
      }

      if (provider === 'plausible') {
        if (!config.siteId) return;
        var plUrl = config.scriptUrl || 'https://plausible.io/js/script.js';
        if (!isSafeScriptUrl(plUrl)) return;
        scriptLoaded = true;
        appendAnalyticsScript(plUrl, { 'data-domain': config.siteId }, function onPlLoad() {
          providerReady = true;
          flushQueue();
        });
        if (typeof window.plausible === 'function') {
          providerReady = true;
          flushQueue();
        }
        return;
      }

      if (provider === 'umami') {
        if (!config.siteId || !config.scriptUrl || !isSafeScriptUrl(config.scriptUrl)) return;
        scriptLoaded = true;
        appendAnalyticsScript(
          config.scriptUrl,
          { 'data-website-id': config.siteId },
          function onUmamiLoad() {
            providerReady = true;
            flushQueue();
          },
        );
        if (window.umami && typeof window.umami.track === 'function') {
          providerReady = true;
          flushQueue();
        }
        return;
      }

      if (provider === 'custom') {
        if (!config.scriptUrl || !isSafeScriptUrl(config.scriptUrl)) return;
        scriptLoaded = true;
        appendAnalyticsScript(config.scriptUrl, null, function onCustomLoad() {
          providerReady = true;
          flushQueue();
        });
        if (window.lrkAnalytics && typeof window.lrkAnalytics.track === 'function') {
          providerReady = true;
          flushQueue();
        }
      }
    }

    function removeConsentBar() {
      if (!consentBarEl) return;
      if (typeof consentBarEl.remove === 'function') {
        consentBarEl.remove();
      } else if (consentBarEl.parentNode && typeof consentBarEl.parentNode.removeChild === 'function') {
        consentBarEl.parentNode.removeChild(consentBarEl);
      }
      consentBarEl = null;
    }

    function activateConsented(config, endpoint, staticCfg) {
      if (config.source === 'runtime' && config.enabled !== true) {
        var refetch = fetchRuntimeConfig(endpoint);
        if (refetch && typeof refetch.then === 'function') {
          refetch.then(function onRefetch(refreshed) {
            if (refreshed && refreshed.enabled === true && refreshed.provider !== 'none') {
              activeConfig = refreshed;
              loadProvider(refreshed);
            } else if (staticCfg && staticCfg.provider !== 'none') {
              activeConfig = staticCfg;
              loadProvider(staticCfg);
            }
          });
        }
        return;
      }
      loadProvider(config);
    }

    function renderConsentBar(config, endpoint, staticCfg) {
      if (!document.body || typeof document.body.appendChild !== 'function') return;
      if (typeof document.createElement !== 'function') return;
      if (typeof document.querySelector === 'function' && document.querySelector('[data-consent-bar]')) {
        return;
      }

      var lang = String(document.documentElement.getAttribute('lang') || '').toLowerCase();
      var isPt = lang.indexOf('pt') === 0;
      var copy = isPt
        ? {
            ariaLabel: 'Preferências de privacidade e analytics',
            title: 'Preferências de privacidade',
            desc: 'Usamos armazenamento essencial para manter o site funcionando. Com o seu consentimento, também ativamos métricas sem dados pessoais.',
            decline: 'Somente essenciais',
            accept: 'Aceitar',
          }
        : {
            ariaLabel: 'Privacy and analytics preferences',
            title: 'Privacy preferences',
            desc: 'We use essential storage to keep this site working. With your consent, we also enable privacy-safe analytics.',
            decline: 'Essential only',
            accept: 'Accept',
          };

      var bar = document.createElement('div');
      bar.className = 'lp-consent-bar';
      bar.setAttribute('role', 'region');
      bar.setAttribute('aria-label', copy.ariaLabel);
      bar.setAttribute('data-consent-bar', '');

      var copyWrap = document.createElement('div');
      copyWrap.className = 'lp-consent-copy';

      var title = document.createElement('p');
      title.className = 'lp-consent-title';
      title.textContent = copy.title;

      var desc = document.createElement('p');
      desc.className = 'lp-consent-desc';
      desc.textContent = copy.desc;

      copyWrap.appendChild(title);
      copyWrap.appendChild(desc);

      var actions = document.createElement('div');
      actions.className = 'lp-consent-actions';

      var declineBtn = document.createElement('button');
      declineBtn.type = 'button';
      declineBtn.className = 'lp-consent-btn lp-consent-btn--secondary';
      declineBtn.setAttribute('data-consent-decline', '');
      declineBtn.textContent = copy.decline;

      var acceptBtn = document.createElement('button');
      acceptBtn.type = 'button';
      acceptBtn.className = 'lp-consent-btn lp-consent-btn--primary';
      acceptBtn.setAttribute('data-consent-accept', '');
      acceptBtn.textContent = copy.accept;

      declineBtn.addEventListener('click', function onDecline() {
        writeConsent(config.policyVersion, false);
        pendingQueue = [];
        removeConsentBar();
      });

      acceptBtn.addEventListener('click', function onAccept() {
        writeConsent(config.policyVersion, true);
        removeConsentBar();
        activateConsented(config, endpoint, staticCfg);
      });

      actions.appendChild(declineBtn);
      actions.appendChild(acceptBtn);
      bar.appendChild(copyWrap);
      bar.appendChild(actions);
      document.body.appendChild(bar);
      consentBarEl = bar;
    }

    window.lrkTrackEvent = function lrkTrackEvent(eventName, rawProps) {
      if (!consentRecord || consentRecord.analytics !== true) return;
      if (typeof eventName !== 'string' || !eventName.trim()) return;
      var cleanEvent = eventName.trim().slice(0, 64);
      var cleanProps = sanitizeProps(rawProps);
      if (providerReady && sendToProvider(cleanEvent, cleanProps)) {
        return;
      }
      if (pendingQueue.length < MAX_QUEUE) {
        pendingQueue.push({ event: cleanEvent, props: cleanProps });
      }
    };

    function hasClassToken(el, name) {
      if (!el) return false;
      if (el.classList && typeof el.classList.contains === 'function' && el.classList.contains(name)) {
        return true;
      }
      var cls = (el.className || '') + ' ' + (typeof el.getAttribute === 'function' ? el.getAttribute('class') || '' : '');
      return (' ' + cls + ' ').indexOf(' ' + name + ' ') !== -1;
    }

    function bindFunnelListeners() {
      var mode = document.documentElement.getAttribute('data-lp-mode') || 'unknown';

      document.querySelectorAll('.header-cta').forEach(function bindHeaderCta(btn) {
        btn.addEventListener('click', function onHeaderCtaClick() {
          window.lrkTrackEvent('lp_cta_click', { location: 'header', mode: mode });
        });
      });

      document.querySelectorAll('.hero-actions a').forEach(function bindHeroCta(btn) {
        btn.addEventListener('click', function onHeroCtaClick() {
          var isPrimary =
            hasClassToken(btn, 'btn-stage-primary') || hasClassToken(btn, 'btn-primary');
          window.lrkTrackEvent('lp_cta_click', {
            location: isPrimary ? 'hero_primary' : 'hero_secondary',
            mode: mode,
          });
        });
      });

      document.querySelectorAll('[data-plan-cta]').forEach(function bindPlanCta(btn) {
        btn.addEventListener('click', function onPlanClick() {
          var props = {};
          var card = findScope(btn, '[data-plan-card]');
          var planId = card
            ? card.getAttribute('data-plan-id')
            : btn.getAttribute('data-plan-id');
          if (planId) props.plan_id = planId;
          var scope = findScope(btn, '.conversion-shell') || document;
          var checked =
            scope && typeof scope.querySelector === 'function'
              ? scope.querySelector('[data-billing-toggle] [data-billing-interval][aria-checked="true"]')
              : null;
          var interval = checked ? checked.getAttribute('data-billing-interval') : null;
          if (interval) props.interval = interval;
          window.lrkTrackEvent('lp_plan_click', props);
        });
      });
    }

    function applyResolvedConfig(config, endpoint, staticCfg) {
      if (!config) return;
      activeConfig = config;
      var saved = readConsent(config.policyVersion);
      if (saved) {
        consentRecord = saved;
        if (saved.analytics === true) {
          if (config.source === 'runtime' && config.enabled !== true) {
            writeConsent(config.policyVersion, true);
          }
          activateConsented(config, endpoint, staticCfg);
        }
        return;
      }
      renderConsentBar(config, endpoint, staticCfg);
    }

    bindFunnelListeners();

    var rawEndpoint = document.documentElement.getAttribute('data-analytics-config-endpoint');
    var endpoint = isSafeEndpoint(rawEndpoint) ? rawEndpoint : DEFAULT_ENDPOINT;
    var staticCfg = readStaticConfig();
    var runtimePromise = fetchRuntimeConfig(endpoint);

    if (runtimePromise && typeof runtimePromise.then === 'function') {
      runtimePromise.then(function onRuntime(runtimeCfg) {
        var resolved = runtimeCfg || staticCfg;
        applyResolvedConfig(resolved, endpoint, staticCfg);
      });
    } else if (staticCfg) {
      applyResolvedConfig(staticCfg, endpoint, staticCfg);
    }
  })();
})();
