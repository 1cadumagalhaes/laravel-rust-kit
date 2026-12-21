(() => {
  'use strict';

  const STORAGE_KEY = 'vao_studio_bag_v1';

  const FINISHES = {
    marfim: {
      id: 'marfim',
      name: 'Marfim translúcido',
      short: 'Marfim',
      materialNote: 'PLA natural translúcido de base vegetal'
    },
    ambar: {
      id: 'ambar',
      name: 'Âmbar mel',
      short: 'Âmbar',
      materialNote: 'PETG translúcido tingido em âmbar'
    },
    grafite: {
      id: 'grafite',
      name: 'Grafite mineral',
      short: 'Grafite',
      materialNote: 'PLA fosco com carga mineral opaca'
    }
  };

  const PRODUCTS = {
    duna: {
      id: 'duna',
      name: 'Luminária Duna',
      price: 249,
      leadDays: 7,
      dimensions: '268 × 166 mm',
      skuPrefix: 'VAO-DUN',
      thumb: (fin) => `./assets/hero-${fin}-day-m.webp`,
      heroDesktop: (fin, dusk) => `./assets/hero-${fin}-${dusk ? 'dusk' : 'day'}.webp`,
      heroMobile: (fin, dusk) => `./assets/hero-${fin}-${dusk ? 'dusk' : 'day'}-m.webp`,
      altDay: (fin) => `Luminária Duna impressa em 3D em acabamento ${FINISHES[fin].name}, apoiada sobre base de concreto diante de parede azul cobalto à luz do dia, com fio têxtil laranja e interruptor físico desligado`,
      altDusk: (fin) => `Luminária Duna acesa ao crepúsculo em acabamento ${FINISHES[fin].name}, projetando faixas helicoidais de luz quente na parede azul cobalto e na base de concreto, com interruptor físico ligado`
    },
    vaso: {
      id: 'vaso',
      name: 'Vaso Sopro',
      price: 159,
      leadDays: 5,
      dimensions: '220 × 124 mm',
      skuPrefix: 'VAO-SOP',
      thumb: (fin) => `./assets/vaso-${fin}.webp`,
      img: (fin) => `./assets/vaso-${fin}.webp`,
      alt: (fin) => `Vaso Sopro impresso em 3D em acabamento ${FINISHES[fin].name}, apoiado sobre base de concreto diante de parede azul cobalto`
    },
    bandeja: {
      id: 'bandeja',
      name: 'Bandeja Maré',
      price: 119,
      leadDays: 5,
      dimensions: '280 × 148 × 30 mm',
      skuPrefix: 'VAO-MAR',
      thumb: (fin) => `./assets/bandeja-${fin}.webp`,
      img: (fin) => `./assets/bandeja-${fin}.webp`,
      alt: (fin) => `Bandeja Maré impressa em 3D em acabamento ${FINISHES[fin].name}, borda estriada sobre base de concreto diante de parede azul cobalto`
    }
  };

  const brl = new Intl.NumberFormat('pt-BR', {
    style: 'currency',
    currency: 'BRL',
    maximumFractionDigits: 0
  });

  // --- State ---
  let isDusk = false;
  let heroFinish = 'marfim';
  const shelfFinish = { duna: 'marfim', vaso: 'marfim', bandeja: 'marfim' };
  let bag = loadBag();
  let lastBagTrigger = null;
  let lastCustomTrigger = null;
  let statusTimer = null;

  function loadBag() {
    try {
      const raw = window.localStorage.getItem(STORAGE_KEY);
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      if (!Array.isArray(parsed)) return [];
      return parsed.filter(
        (item) =>
          item &&
          typeof item.id === 'string' &&
          PRODUCTS[item.id] &&
          typeof item.finish === 'string' &&
          FINISHES[item.finish] &&
          Number.isInteger(item.qty) &&
          item.qty > 0 &&
          item.qty <= 20
      );
    } catch {
      return [];
    }
  }

  function saveBag() {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(bag));
    } catch {
      // Storage unavailable (private mode or sandboxed frame)
    }
  }

  function announce(msg, showToast = true) {
    const region = document.getElementById('live-status');
    if (region) region.textContent = msg;
    if (!showToast) return;
    const toast = document.getElementById('toast-bar');
    const toastText = document.getElementById('toast-text');
    if (!toast || !toastText) return;
    toastText.textContent = msg;
    toast.hidden = false;
    window.clearTimeout(statusTimer);
    statusTimer = window.setTimeout(() => {
      toast.hidden = true;
    }, 4500);
  }

  function totalCount() {
    return bag.reduce((sum, item) => sum + item.qty, 0);
  }

  function totalAmount() {
    return bag.reduce((sum, item) => sum + PRODUCTS[item.id].price * item.qty, 0);
  }

  function maxLeadDays() {
    if (bag.length === 0) return 0;
    return Math.max(...bag.map((item) => PRODUCTS[item.id].leadDays));
  }

  // --- Hero Controls ---
  function preloadHeroVariants() {
    const isNarrow = window.matchMedia('(max-width: 760px)').matches;
    Object.keys(FINISHES).forEach((fin) => {
      [false, true].forEach((dusk) => {
        const img = new Image();
        img.src = isNarrow ? PRODUCTS.duna.heroMobile(fin, dusk) : PRODUCTS.duna.heroDesktop(fin, dusk);
      });
    });
  }

  function syncHeroMedia() {
    const daySrc = document.getElementById('hero-src-day-m');
    const dayImg = document.getElementById('hero-img-desktop');
    const duskSrc = document.getElementById('hero-src-dusk-m');
    const duskImg = document.getElementById('hero-img-dusk');
    const finishLabel = document.getElementById('hero-finish-label');
    const materialNote = document.getElementById('hero-material-note');
    const skuEl = document.getElementById('hero-sku');

    if (daySrc) daySrc.setAttribute('srcset', PRODUCTS.duna.heroMobile(heroFinish, false));
    if (dayImg) {
      dayImg.setAttribute('src', PRODUCTS.duna.heroDesktop(heroFinish, false));
      dayImg.setAttribute('alt', PRODUCTS.duna.altDay(heroFinish));
    }
    if (duskSrc) duskSrc.setAttribute('srcset', PRODUCTS.duna.heroMobile(heroFinish, true));
    if (duskImg) {
      duskImg.setAttribute('src', PRODUCTS.duna.heroDesktop(heroFinish, true));
      duskImg.setAttribute('alt', PRODUCTS.duna.altDusk(heroFinish));
    }
    if (finishLabel) finishLabel.textContent = FINISHES[heroFinish].name;
    if (materialNote) materialNote.textContent = FINISHES[heroFinish].materialNote;
    if (skuEl) skuEl.textContent = `Ref. ${PRODUCTS.duna.skuPrefix}-${heroFinish.slice(0, 3).toUpperCase()}`;
  }

  function setLightState(nextDusk, notify = true) {
    isDusk = nextDusk;
    document.documentElement.setAttribute('data-light', isDusk ? 'dusk' : 'day');
    const btn = document.getElementById('light-toggle');
    const btnText = document.getElementById('light-toggle-text');
    const hint = document.getElementById('light-state-hint');
    if (btn) btn.setAttribute('aria-pressed', isDusk ? 'true' : 'false');
    if (btnText) btnText.textContent = isDusk ? 'Apagar luminária' : 'Acender luminária';
    if (hint) hint.textContent = isDusk ? 'Cena em crepúsculo · 2700 K' : 'Luz natural do dia';
    if (notify) {
      announce(
        isDusk
          ? 'Luminária Duna acesa. Cena ajustada para crepúsculo.'
          : 'Luminária Duna apagada. Cena de volta à luz do dia.',
        false
      );
    }
  }

  // --- Bag Actions ---
  function addToBag(productId, finishId, showToast = true) {
    if (!PRODUCTS[productId] || !FINISHES[finishId]) return;
    const existing = bag.find((it) => it.id === productId && it.finish === finishId);
    if (existing) {
      if (existing.qty < 20) existing.qty += 1;
    } else {
      bag.push({ id: productId, finish: finishId, qty: 1 });
    }
    saveBag();
    updateBagBadge();
    renderBag();
    const p = PRODUCTS[productId];
    const f = FINISHES[finishId];
    announce(`${p.name} (${f.name}) adicionada à sacola.`, showToast);
  }

  function changeQty(productId, finishId, delta) {
    const idx = bag.findIndex((it) => it.id === productId && it.finish === finishId);
    if (idx === -1) return;
    const next = bag[idx].qty + delta;
    if (next <= 0) {
      bag.splice(idx, 1);
    } else if (next <= 20) {
      bag[idx].qty = next;
    }
    saveBag();
    updateBagBadge();
    renderBag();
  }

  function removeItem(productId, finishId) {
    bag = bag.filter((it) => !(it.id === productId && it.finish === finishId));
    saveBag();
    updateBagBadge();
    renderBag();
    announce('Item removido da sacola.', false);
  }

  function updateBagBadge() {
    const count = totalCount();
    const badge = document.getElementById('bag-count');
    if (badge) badge.textContent = String(count);
    const trigger = document.getElementById('bag-trigger');
    if (trigger) {
      trigger.setAttribute(
        'aria-label',
        count === 1 ? 'Abrir sacola, 1 peça' : `Abrir sacola, ${count} peças`
      );
    }
    const toastLink = document.getElementById('toast-open-bag');
    if (toastLink) toastLink.textContent = `Ver sacola (${count})`;
  }

  function renderBag() {
    const list = document.getElementById('bag-items');
    const empty = document.getElementById('bag-empty');
    const summary = document.getElementById('bag-summary');
    const subtotalEl = document.getElementById('bag-subtotal');
    const leadEl = document.getElementById('bag-lead');
    const receipt = document.getElementById('bag-receipt');

    if (!list || !empty || !summary) return;
    if (receipt) receipt.hidden = true;

    while (list.firstChild) list.removeChild(list.firstChild);

    if (bag.length === 0) {
      empty.hidden = false;
      summary.hidden = true;
      return;
    }

    empty.hidden = true;
    summary.hidden = false;

    bag.forEach((item) => {
      const prod = PRODUCTS[item.id];
      const fin = FINISHES[item.finish];

      const li = document.createElement('li');
      li.className = 'bag-item';

      const img = document.createElement('img');
      img.className = 'bag-item-img';
      img.src = prod.thumb(item.finish);
      img.alt = `${prod.name} em ${fin.name}`;
      img.width = 72;
      img.height = 72;

      const info = document.createElement('div');
      info.className = 'bag-item-info';

      const title = document.createElement('p');
      title.className = 'bag-item-title';
      title.textContent = prod.name;

      const meta = document.createElement('p');
      meta.className = 'bag-item-meta';
      meta.textContent = `${fin.name} · ${brl.format(prod.price)} cada`;

      const controls = document.createElement('div');
      controls.className = 'bag-item-controls';

      const qtyGroup = document.createElement('div');
      qtyGroup.className = 'qty-stepper';
      qtyGroup.setAttribute('role', 'group');
      qtyGroup.setAttribute('aria-label', `Quantidade de ${prod.name}`);

      const decBtn = document.createElement('button');
      decBtn.type = 'button';
      decBtn.className = 'qty-btn';
      decBtn.setAttribute('aria-label', `Diminuir quantidade de ${prod.name}`);
      decBtn.textContent = '−';
      decBtn.addEventListener('click', () => changeQty(item.id, item.finish, -1));

      const qtyVal = document.createElement('span');
      qtyVal.className = 'qty-value numeric';
      qtyVal.textContent = String(item.qty);

      const incBtn = document.createElement('button');
      incBtn.type = 'button';
      incBtn.className = 'qty-btn';
      incBtn.setAttribute('aria-label', `Aumentar quantidade de ${prod.name}`);
      incBtn.textContent = '+';
      incBtn.addEventListener('click', () => changeQty(item.id, item.finish, 1));

      qtyGroup.appendChild(decBtn);
      qtyGroup.appendChild(qtyVal);
      qtyGroup.appendChild(incBtn);

      const remBtn = document.createElement('button');
      remBtn.type = 'button';
      remBtn.className = 'btn-link bag-remove';
      remBtn.textContent = 'Remover';
      remBtn.setAttribute('aria-label', `Remover ${prod.name} (${fin.name}) da sacola`);
      remBtn.addEventListener('click', () => removeItem(item.id, item.finish));

      controls.appendChild(qtyGroup);
      controls.appendChild(remBtn);

      info.appendChild(title);
      info.appendChild(meta);
      info.appendChild(controls);

      const lineTotal = document.createElement('p');
      lineTotal.className = 'bag-item-total numeric';
      lineTotal.textContent = brl.format(prod.price * item.qty);

      li.appendChild(img);
      li.appendChild(info);
      li.appendChild(lineTotal);
      list.appendChild(li);
    });

    if (subtotalEl) subtotalEl.textContent = brl.format(totalAmount());
    if (leadEl) {
      const days = maxLeadDays();
      leadEl.textContent = `Prazo estimado: ${days} dias úteis sob demanda`;
    }
  }

  function openBag(triggerEl) {
    lastBagTrigger = triggerEl || document.activeElement;
    renderBag();
    const dlg = document.getElementById('bag-dialog');
    if (!dlg || typeof dlg.showModal !== 'function') return;
    if (!dlg.open) dlg.showModal();
    const closeBtn = document.getElementById('bag-close');
    if (closeBtn) closeBtn.focus();
  }

  function openCustomDialog(triggerEl) {
    lastCustomTrigger = triggerEl || document.activeElement;
    const dlg = document.getElementById('custom-dialog');
    const confirmBox = document.getElementById('custom-confirm');
    const form = document.getElementById('custom-form');
    if (confirmBox) confirmBox.hidden = true;
    if (form) form.hidden = false;
    if (!dlg || typeof dlg.showModal !== 'function') return;
    if (!dlg.open) dlg.showModal();
    const firstInput = document.getElementById('custom-name');
    if (firstInput) firstInput.focus();
  }

  function clearFieldError(inputId, errId) {
    const input = document.getElementById(inputId);
    const err = document.getElementById(errId);
    if (input) input.removeAttribute('aria-invalid');
    if (err) {
      err.textContent = '';
      err.hidden = true;
    }
  }

  function setFieldError(inputId, errId, message) {
    const input = document.getElementById(inputId);
    const err = document.getElementById(errId);
    if (input) input.setAttribute('aria-invalid', 'true');
    if (err) {
      err.textContent = message;
      err.hidden = false;
    }
  }

  function attachDialogBackdropClose(dialogId) {
    const dlg = document.getElementById(dialogId);
    if (!dlg) return;
    dlg.addEventListener('click', (event) => {
      if (event.target === dlg) dlg.close();
    });
  }

  // --- Wire Events ---
  function init() {
    // Hero light toggle
    const lightBtn = document.getElementById('light-toggle');
    if (lightBtn) {
      lightBtn.addEventListener('click', () => setLightState(!isDusk));
    }

    // Hero finish radios
    document.querySelectorAll('input[name="hero-finish"]').forEach((radio) => {
      radio.addEventListener('change', (ev) => {
        heroFinish = ev.target.value;
        syncHeroMedia();
        announce(`Acabamento alterado para ${FINISHES[heroFinish].name}.`, false);
      });
    });

    // Hero Comprar
    const heroBuy = document.getElementById('hero-buy');
    if (heroBuy) {
      heroBuy.addEventListener('click', () => {
        const toast = document.getElementById('toast-bar');
        if (toast) toast.hidden = true;
        addToBag('duna', heroFinish, false);
        openBag(heroBuy);
      });
    }

    // Shelf finish radios
    ['duna', 'vaso', 'bandeja'].forEach((prodId) => {
      document.querySelectorAll(`input[name="${prodId}-finish"]`).forEach((radio) => {
        radio.addEventListener('change', (ev) => {
          const fin = ev.target.value;
          shelfFinish[prodId] = fin;
          const label = document.getElementById(`${prodId}-finish-label`);
          if (label) label.textContent = FINISHES[fin].name;

          if (prodId === 'vaso' || prodId === 'bandeja') {
            const img = document.getElementById(`${prodId}-img`);
            if (img) {
              img.setAttribute('src', PRODUCTS[prodId].img(fin));
              img.setAttribute('alt', PRODUCTS[prodId].alt(fin));
            }
          } else if (prodId === 'duna') {
            const img = document.getElementById('duna-shelf-img');
            if (img) {
              img.setAttribute('src', PRODUCTS.duna.heroMobile(fin, false));
              img.setAttribute('alt', PRODUCTS.duna.altDay(fin));
            }
          }
        });
      });
    });

    // Shelf add-to-bag buttons
    document.querySelectorAll('[data-add-product]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const prodId = btn.getAttribute('data-add-product');
        const fin = prodId === 'duna' ? shelfFinish.duna : shelfFinish[prodId];
        addToBag(prodId, fin);
      });
    });

    // Preview Duna on hero stage shortcut
    const previewDunaBtn = document.getElementById('preview-duna-stage');
    if (previewDunaBtn) {
      previewDunaBtn.addEventListener('click', () => {
        heroFinish = shelfFinish.duna;
        const radio = document.getElementById(`hero-finish-${heroFinish}`);
        if (radio) radio.checked = true;
        syncHeroMedia();
        setLightState(true, false);
        const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        window.scrollTo({ top: 0, behavior: reduce ? 'auto' : 'smooth' });
      });
    }

    // Bag triggers & dialog
    const bagTrigger = document.getElementById('bag-trigger');
    if (bagTrigger) bagTrigger.addEventListener('click', () => openBag(bagTrigger));

    const toastOpenBag = document.getElementById('toast-open-bag');
    if (toastOpenBag) {
      toastOpenBag.addEventListener('click', () => {
        const toast = document.getElementById('toast-bar');
        if (toast) toast.hidden = true;
        openBag(bagTrigger);
      });
    }

    const bagClose = document.getElementById('bag-close');
    const bagDlg = document.getElementById('bag-dialog');
    if (bagClose && bagDlg) bagClose.addEventListener('click', () => bagDlg.close());
    if (bagDlg) {
      attachDialogBackdropClose('bag-dialog');
      bagDlg.addEventListener('close', () => {
        if (lastBagTrigger && typeof lastBagTrigger.focus === 'function') lastBagTrigger.focus();
      });
    }

    const bagEmptyCta = document.getElementById('bag-empty-cta');
    if (bagEmptyCta && bagDlg) {
      bagEmptyCta.addEventListener('click', () => bagDlg.close());
    }

    // Demo checkout inside bag
    const demoCheckout = document.getElementById('bag-demo-checkout');
    if (demoCheckout) {
      demoCheckout.addEventListener('click', () => {
        if (bag.length === 0) return;
        const code = `DEMO-${Math.floor(1000 + Math.random() * 8999)}`;
        const receipt = document.getElementById('bag-receipt');
        const refEl = document.getElementById('bag-receipt-ref');
        const totalEl = document.getElementById('bag-receipt-total');
        if (refEl) refEl.textContent = code;
        if (totalEl) totalEl.textContent = brl.format(totalAmount());
        if (receipt) {
          receipt.hidden = false;
          receipt.focus();
        }
        announce(`Pedido de demonstração ${code} simulado localmente. Nenhuma cobrança realizada.`, false);
      });
    }

    // Custom order dialog
    const openCustomBtn = document.getElementById('open-custom');
    const customDlg = document.getElementById('custom-dialog');
    const customClose = document.getElementById('custom-close');
    if (openCustomBtn) openCustomBtn.addEventListener('click', () => openCustomDialog(openCustomBtn));
    if (customClose && customDlg) customClose.addEventListener('click', () => customDlg.close());
    if (customDlg) {
      attachDialogBackdropClose('custom-dialog');
      customDlg.addEventListener('close', () => {
        if (lastCustomTrigger && typeof lastCustomTrigger.focus === 'function') lastCustomTrigger.focus();
      });
    }

    const customForm = document.getElementById('custom-form');
    if (customForm) {
      customForm.addEventListener('submit', (ev) => {
        ev.preventDefault();
        clearFieldError('custom-name', 'custom-name-err');
        clearFieldError('custom-email', 'custom-email-err');
        clearFieldError('custom-notes', 'custom-notes-err');

        const name = (document.getElementById('custom-name')?.value || '').trim();
        const email = (document.getElementById('custom-email')?.value || '').trim();
        const notes = (document.getElementById('custom-notes')?.value || '').trim();
        const type = document.getElementById('custom-type')?.value || 'Luminária sob medida';
        const fin = document.getElementById('custom-finish')?.value || 'Marfim translúcido';

        let firstInvalid = null;
        if (name.length < 2) {
          setFieldError('custom-name', 'custom-name-err', 'Informe seu nome para o resumo da encomenda.');
          firstInvalid = firstInvalid || document.getElementById('custom-name');
        }
        if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
          setFieldError('custom-email', 'custom-email-err', 'Informe um e-mail válido.');
          firstInvalid = firstInvalid || document.getElementById('custom-email');
        }
        if (notes.length < 10) {
          setFieldError('custom-notes', 'custom-notes-err', 'Descreva brevemente o objeto e as medidas aproximadas.');
          firstInvalid = firstInvalid || document.getElementById('custom-notes');
        }
        if (firstInvalid) {
          firstInvalid.focus();
          return;
        }

        const confirmBox = document.getElementById('custom-confirm');
        const confirmSummary = document.getElementById('custom-confirm-summary');
        if (confirmSummary) {
          confirmSummary.textContent = `${name} (${email}) — ${type}, acabamento ${fin}. Referência local salva apenas nesta visualização; nenhum dado foi enviado.`;
        }
        customForm.hidden = true;
        if (confirmBox) {
          confirmBox.hidden = false;
          confirmBox.focus();
        }
        announce('Solicitação de demonstração registrada localmente.', false);
      });
    }

    const customReset = document.getElementById('custom-done-close');
    if (customReset && customDlg) customReset.addEventListener('click', () => customDlg.close());

    document.querySelectorAll('[data-demo-js-submit]').forEach((btn) => {
      btn.disabled = false;
    });
    // Initial state
    syncHeroMedia();
    setLightState(false, false);
    updateBagBadge();
    renderBag();

    // Preload other finish/dusk hero renders lazily so toggles cross-fade immediately
    if ('requestIdleCallback' in window) {
      window.requestIdleCallback(preloadHeroVariants, { timeout: 1500 });
    } else {
      window.setTimeout(preloadHeroVariants, 600);
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
