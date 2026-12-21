/* entrelinha — interações client-side sem dependências, sem inline JS e sem requisições externas */

const CATALOG = {
  tee: {
    id: "tee",
    name: "Camiseta Cursor",
    priceCents: 11900,
    captionPeca: "Flat lay · algodão 260 g/m²",
    captionPonto: "Macro · ponto cheio vermelho sobre jersey",
    defaultColor: "grafite",
    defaultSize: null,
    colors: {
      grafite: {
        label: "Grafite",
        peca: "./assets/img/tee-grafite-peca.webp",
        ponto: "./assets/img/tee-grafite-ponto.webp",
        altPeca: "Camiseta Cursor pesada grafite em flat lay com cursor vermelho bordado no peito",
        altPonto: "Macro da malha jersey grafite e do bordado vermelho do cursor de inserção",
      },
      osso: {
        label: "Osso",
        peca: "./assets/img/tee-osso-peca.webp",
        ponto: "./assets/img/tee-osso-ponto.webp",
        altPeca: "Camiseta Cursor pesada cor osso em flat lay com cursor vermelho bordado no peito",
        altPonto: "Macro da malha jersey cor osso e do bordado vermelho do cursor de inserção",
      },
      preto: {
        label: "Preto lavado",
        peca: "./assets/img/tee-preto-peca.webp",
        ponto: "./assets/img/tee-preto-ponto.webp",
        altPeca: "Camiseta Cursor pesada preto lavado em flat lay com cursor vermelho bordado no peito",
        altPonto: "Macro da malha jersey preto lavado e do bordado vermelho do cursor de inserção",
      },
    },
    sizes: ["P", "M", "G", "GG"],
  },
  socks: {
    id: "socks",
    name: "Meias Colchete",
    priceCents: 3900,
    captionPeca: "Par · ribana 3×1",
    captionPonto: "Macro · colchetes bordados sobre ribana",
    defaultColor: "off-white",
    defaultSize: null,
    colors: {
      "off-white": {
        label: "Off-white",
        peca: "./assets/img/socks-off-white-peca.webp",
        ponto: "./assets/img/socks-off-white-ponto.webp",
        altPeca: "Par de meias off-white em ribana 3×1 com minúsculos colchetes bordados no tornozelo",
        altPonto: "Macro da ribana off-white com colchetes bordados em grafite",
      },
      pedra: {
        label: "Pedra",
        peca: "./assets/img/socks-pedra-peca.webp",
        ponto: "./assets/img/socks-pedra-ponto.webp",
        altPeca: "Par de meias cinza pedra em ribana 3×1 com colchetes bordados no tornozelo",
        altPonto: "Macro da ribana cinza pedra com colchetes bordados escuros",
      },
      grafite: {
        label: "Grafite",
        peca: "./assets/img/socks-grafite-peca.webp",
        ponto: "./assets/img/socks-grafite-ponto.webp",
        altPeca: "Par de meias grafite em ribana 3×1 com colchetes bordados claros no tornozelo",
        altPonto: "Macro da ribana grafite com colchetes bordados em off-white",
      },
    },
    sizes: ["35–38", "39–43"],
  },
  cap: {
    id: "cap",
    name: "Boné Dois Pontos",
    priceCents: 8900,
    captionPeca: "Seis gomos · sarja lavada",
    captionPonto: "Macro · dois pontos cheios sobre sarja diagonal",
    defaultColor: "preto",
    defaultSize: "Único",
    colors: {
      preto: {
        label: "Preto",
        peca: "./assets/img/cap-preto-peca.webp",
        ponto: "./assets/img/cap-preto-ponto.webp",
        altPeca: "Boné preto desestruturado em sarja de algodão lavado com dois pontos de costura na frente",
        altPonto: "Macro da sarja diagonal preta e dos dois pontos de costura em tom osso",
      },
      chumbo: {
        label: "Chumbo",
        peca: "./assets/img/cap-chumbo-peca.webp",
        ponto: "./assets/img/cap-chumbo-ponto.webp",
        altPeca: "Boné chumbo desestruturado em sarja de algodão lavado com dois pontos de costura na frente",
        altPonto: "Macro da sarja diagonal chumbo e dos dois pontos de costura em tom osso",
      },
      areia: {
        label: "Areia",
        peca: "./assets/img/cap-areia-peca.webp",
        ponto: "./assets/img/cap-areia-ponto.webp",
        altPeca: "Boné areia desestruturado em sarja de algodão lavado com dois pontos de costura escuros na frente",
        altPonto: "Macro da sarja diagonal areia e dos dois pontos de costura escuros",
      },
    },
    sizes: ["Único"],
  },
};

const brlFormatter = new Intl.NumberFormat("pt-BR", {
  style: "currency",
  currency: "BRL",
  minimumFractionDigits: 0,
  maximumFractionDigits: 0,
});

function formatBRL(cents) {
  return brlFormatter.format(cents / 100);
}

const state = {
  selections: {
    tee: { color: "grafite", size: null, view: "peca" },
    socks: { color: "off-white", size: null, view: "peca" },
    cap: { color: "preto", size: "Único", view: "peca" },
  },
  bag: [],
  orderSeq: 100,
  lastTrigger: null,
};

function clearElement(el) {
  while (el.firstChild) {
    el.removeChild(el.firstChild);
  }
}

function totalBagCount() {
  return state.bag.reduce((sum, item) => sum + item.qty, 0);
}

function totalBagCents() {
  return state.bag.reduce((sum, item) => sum + item.priceCents * item.qty, 0);
}

function updateProductVisuals(productId) {
  const product = CATALOG[productId];
  const sel = state.selections[productId];
  const colorData = product.colors[sel.color];

  const imgPeca = document.querySelector(`[data-img-peca="${productId}"]`);
  const imgPonto = document.querySelector(`[data-img-ponto="${productId}"]`);
  const insetImg = document.querySelector(`[data-inset-img="${productId}"]`);
  const insetLabel = document.querySelector(`[data-inset-label="${productId}"]`);
  const caption = document.querySelector(`[data-caption="${productId}"]`);
  const colorLabel = document.querySelector(`[data-color-label="${productId}"]`);

  if (imgPeca) {
    imgPeca.src = colorData.peca;
    imgPeca.alt = colorData.altPeca;
    imgPeca.classList.toggle("is-active", sel.view === "peca");
  }
  if (imgPonto) {
    imgPonto.src = colorData.ponto;
    imgPonto.alt = colorData.altPonto;
    imgPonto.classList.toggle("is-active", sel.view === "ponto");
  }
  if (insetImg) {
    // O inset mostra sempre a vista oposta para manter leitura imediata peça + macro
    const showPecaInInset = sel.view === "ponto";
    insetImg.src = showPecaInInset ? colorData.peca : colorData.ponto;
    insetImg.alt = showPecaInInset ? colorData.altPeca : colorData.altPonto;
  }
  if (insetLabel) {
    const labelText = sel.view === "ponto" ? "Ver peça" : "Ver ponto";
    insetLabel.textContent = labelText;
    const insetTrigger = insetLabel.closest("[data-toggle-ponto]");
    if (insetTrigger) {
      insetTrigger.setAttribute(
        "aria-label",
        `${labelText} — alternar vista principal de ${product.name}`,
      );
    }
  }
  if (caption) {
    caption.textContent = sel.view === "ponto" ? product.captionPonto : product.captionPeca;
  }
  if (colorLabel) {
    colorLabel.textContent = colorData.label;
  }

  document.querySelectorAll(`[data-view-btn="${productId}"]`).forEach((btn) => {
    const active = btn.dataset.view === sel.view;
    btn.classList.toggle("is-active", active);
    btn.setAttribute("aria-pressed", String(active));
  });

  document.querySelectorAll(`[data-color-btn="${productId}"]`).forEach((btn) => {
    const active = btn.dataset.color === sel.color;
    btn.classList.toggle("is-selected", active);
    btn.setAttribute("aria-pressed", String(active));
  });
}

function clearSizeError(productId) {
  const group = document.querySelector(`[data-size-group="${productId}"]`);
  const err = document.getElementById(`size-error-${productId}`);
  if (group) group.classList.remove("has-error");
  if (err) {
    err.textContent = "";
    err.hidden = true;
  }
}

function setSizeError(productId, message) {
  const group = document.querySelector(`[data-size-group="${productId}"]`);
  const err = document.getElementById(`size-error-${productId}`);
  if (group) group.classList.add("has-error");
  if (err) {
    err.textContent = message;
    err.hidden = false;
  }
  const firstBtn = document.querySelector(`[data-size-btn="${productId}"]`);
  if (firstBtn) firstBtn.focus();
}

function selectSize(productId, size) {
  state.selections[productId].size = size;
  const label = document.querySelector(`[data-size-label="${productId}"]`);
  if (label) {
    label.textContent = productId === "cap" ? `${size} · 54–60 cm` : size;
    label.classList.remove("option-required");
  }
  document.querySelectorAll(`[data-size-btn="${productId}"]`).forEach((btn) => {
    const active = btn.dataset.size === size;
    btn.classList.toggle("is-selected", active);
    btn.setAttribute("aria-pressed", String(active));
  });
  clearSizeError(productId);
}

function renderBagHeaderCount() {
  const count = totalBagCount();
  const countEl = document.getElementById("bag-count");
  const titleCountEl = document.getElementById("bag-title-count");
  const trigger = document.getElementById("open-bag");
  if (countEl) countEl.textContent = String(count);
  if (titleCountEl) titleCountEl.textContent = String(count);
  if (trigger) {
    trigger.classList.toggle("has-items", count > 0);
    trigger.setAttribute("aria-label", `sacola ${count} ${count === 1 ? "item" : "itens"} — abrir`);
  }
}

function showBagView(viewName) {
  const views = {
    cart: document.getElementById("bag-view-cart"),
    checkout: document.getElementById("bag-view-checkout"),
    done: document.getElementById("bag-view-done"),
  };
  Object.entries(views).forEach(([key, el]) => {
    if (el) el.hidden = key !== viewName;
  });
}

function renderBag() {
  renderBagHeaderCount();

  const emptyEl = document.getElementById("bag-empty");
  const listEl = document.getElementById("bag-list");
  const summaryEl = document.getElementById("bag-summary");
  const subtotalEl = document.getElementById("bag-subtotal");
  const totalEl = document.getElementById("bag-total");

  if (!listEl || !emptyEl || !summaryEl) return;

  if (state.bag.length === 0) {
    clearElement(listEl);
    emptyEl.hidden = false;
    listEl.hidden = true;
    summaryEl.hidden = true;
    return;
  }

  emptyEl.hidden = true;
  listEl.hidden = false;
  summaryEl.hidden = false;

  clearElement(listEl);
  state.bag.forEach((item, index) => {
    const product = CATALOG[item.productId];
    const colorData = product.colors[item.color];

    const li = document.createElement("li");
    li.className = "bag-item";

    const img = document.createElement("img");
    img.className = "bag-item-thumb";
    img.src = colorData.peca;
    img.width = 64;
    img.height = 80;
    img.alt = `${product.name}, cor ${colorData.label}`;

    const content = document.createElement("div");
    content.className = "bag-item-content";

    const top = document.createElement("div");
    top.className = "bag-item-top";

    const name = document.createElement("p");
    name.className = "bag-item-name";
    name.textContent = product.name;

    const linePrice = document.createElement("p");
    linePrice.className = "bag-item-price";
    linePrice.textContent = formatBRL(item.priceCents * item.qty);

    top.append(name, linePrice);

    const meta = document.createElement("p");
    meta.className = "bag-item-meta";
    meta.textContent = `${colorData.label} · ${item.size} · ${formatBRL(item.priceCents)} cada`;

    const controls = document.createElement("div");
    controls.className = "bag-item-controls";

    const stepper = document.createElement("div");
    stepper.className = "qty-stepper";

    const decBtn = document.createElement("button");
    decBtn.type = "button";
    decBtn.className = "qty-btn";
    decBtn.textContent = "−";
    decBtn.setAttribute("aria-label", `Diminuir quantidade de ${product.name} ${colorData.label} ${item.size}`);
    decBtn.addEventListener("click", () => {
      if (state.bag[index].qty > 1) {
        state.bag[index].qty -= 1;
      } else {
        state.bag.splice(index, 1);
      }
      renderBag();
    });

    const qtyVal = document.createElement("span");
    qtyVal.className = "qty-val";
    qtyVal.textContent = String(item.qty);
    qtyVal.setAttribute("aria-label", `Quantidade: ${item.qty}`);

    const incBtn = document.createElement("button");
    incBtn.type = "button";
    incBtn.className = "qty-btn";
    incBtn.textContent = "+";
    incBtn.setAttribute("aria-label", `Aumentar quantidade de ${product.name} ${colorData.label} ${item.size}`);
    incBtn.addEventListener("click", () => {
      state.bag[index].qty += 1;
      renderBag();
    });

    stepper.append(decBtn, qtyVal, incBtn);

    const removeBtn = document.createElement("button");
    removeBtn.type = "button";
    removeBtn.className = "btn-remove";
    removeBtn.textContent = "Remover";
    removeBtn.setAttribute("aria-label", `Remover ${product.name} ${colorData.label} ${item.size} da sacola`);
    removeBtn.addEventListener("click", () => {
      state.bag.splice(index, 1);
      renderBag();
    });

    controls.append(stepper, removeBtn);
    content.append(top, meta, controls);
    li.append(img, content);
    listEl.append(li);
  });

  const totalFormatted = formatBRL(totalBagCents());
  if (subtotalEl) subtotalEl.textContent = totalFormatted;
  if (totalEl) totalEl.textContent = totalFormatted;
}

function openDialog(dialogId, triggerEl, initialFocusEl) {
  const dlg = document.getElementById(dialogId);
  if (!dlg || typeof dlg.showModal !== "function") return;
  state.lastTrigger = triggerEl || document.activeElement;
  dlg.showModal();
  if (initialFocusEl && typeof initialFocusEl.focus === "function") {
    initialFocusEl.focus();
  }
}

function closeDialog(dialogId) {
  const dlg = document.getElementById(dialogId);
  if (dlg && dlg.open) {
    dlg.close();
  }
}

function switchGuideTab(tabId) {
  document.querySelectorAll("[data-guide-tab]").forEach((tab) => {
    const active = tab.dataset.guideTab === tabId;
    tab.classList.toggle("is-active", active);
    tab.setAttribute("aria-selected", String(active));
  });
  document.querySelectorAll("[data-guide-panel]").forEach((panel) => {
    panel.hidden = panel.dataset.guidePanel !== tabId;
  });
}

function addItemToBag(productId) {
  const product = CATALOG[productId];
  const sel = state.selections[productId];
  const statusEl = document.querySelector(`[data-status="${productId}"]`);

  if (!sel.size) {
    setSizeError(productId, "Escolha um tamanho antes de adicionar à sacola.");
    if (statusEl) statusEl.textContent = "";
    return;
  }

  const key = `${productId}:${sel.color}:${sel.size}`;
  const existing = state.bag.find((entry) => entry.key === key);
  if (existing) {
    existing.qty += 1;
  } else {
    state.bag.push({
      key,
      productId,
      color: sel.color,
      size: sel.size,
      priceCents: product.priceCents,
      qty: 1,
    });
  }

  renderBag();
  const colorLabel = product.colors[sel.color].label;
  if (statusEl) {
    statusEl.textContent = `Adicionado: ${colorLabel}, ${sel.size}. Sacola com ${totalBagCount()} ${totalBagCount() === 1 ? "item" : "itens"}.`;
  }
}

function clearFieldError(inputId, errorId) {
  const input = document.getElementById(inputId);
  const error = document.getElementById(errorId);
  if (input) input.removeAttribute("aria-invalid");
  if (error) {
    error.textContent = "";
    error.hidden = true;
  }
}

function setFieldError(inputId, errorId, message) {
  const input = document.getElementById(inputId);
  const error = document.getElementById(errorId);
  if (input) input.setAttribute("aria-invalid", "true");
  if (error) {
    error.textContent = message;
    error.hidden = false;
  }
}

function populateCheckoutSummary() {
  const count = totalBagCount();
  const label = document.getElementById("ck-items-label");
  const itemsTotal = document.getElementById("ck-items-total");
  const orderTotal = document.getElementById("ck-order-total");
  const formatted = formatBRL(totalBagCents());
  if (label) label.textContent = `${count} ${count === 1 ? "item" : "itens"}`;
  if (itemsTotal) itemsTotal.textContent = formatted;
  if (orderTotal) orderTotal.textContent = formatted;
}

function formatCepInput(value) {
  const digits = value.replace(/\D/g, "").slice(0, 8);
  if (digits.length > 5) {
    return `${digits.slice(0, 5)}-${digits.slice(5)}`;
  }
  return digits;
}

function bindEvents() {
  // Masthead subtle scroll border
  const masthead = document.querySelector(".masthead");
  const onScroll = () => {
    if (masthead) masthead.classList.toggle("is-scrolled", window.scrollY > 12);
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  // Peça / Ponto signature toggles
  document.querySelectorAll("[data-view-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const productId = btn.dataset.viewBtn;
      state.selections[productId].view = btn.dataset.view;
      updateProductVisuals(productId);
    });
  });

  document.querySelectorAll("[data-toggle-ponto]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const productId = btn.dataset.togglePonto;
      const current = state.selections[productId].view;
      state.selections[productId].view = current === "peca" ? "ponto" : "peca";
      updateProductVisuals(productId);
    });
  });

  // Cor swatches
  document.querySelectorAll("[data-color-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const productId = btn.dataset.colorBtn;
      state.selections[productId].color = btn.dataset.color;
      updateProductVisuals(productId);
    });
  });

  // Size selection
  document.querySelectorAll("[data-size-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      selectSize(btn.dataset.sizeBtn, btn.dataset.size);
    });
  });

  // Add to bag forms
  document.querySelectorAll("[data-form]").forEach((form) => {
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      addItemToBag(form.dataset.form);
    });
  });

  // Open size guide (focus active tab so ArrowLeft/ArrowRight works immediately)
  document.querySelectorAll("[data-open-guide]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const tabId = btn.dataset.openGuide;
      switchGuideTab(tabId);
      openDialog("guide-dialog", btn, document.getElementById(`tab-${tabId}`));
    });
  });

  // Guide tabs + Arrow keyboard nav
  const guideTabs = Array.from(document.querySelectorAll("[data-guide-tab]"));
  guideTabs.forEach((tab, idx) => {
    tab.addEventListener("click", () => switchGuideTab(tab.dataset.guideTab));
    tab.addEventListener("keydown", (event) => {
      if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
        event.preventDefault();
        const dir = event.key === "ArrowRight" ? 1 : -1;
        const next = guideTabs[(idx + dir + guideTabs.length) % guideTabs.length];
        switchGuideTab(next.dataset.guideTab);
        next.focus();
      }
    });
  });

  // Bag open buttons
  const openBagBtn = document.getElementById("open-bag");
  const footerOpenBag = document.getElementById("footer-open-bag");
  const handleOpenBag = (trigger) => {
    showBagView("cart");
    renderBag();
    openDialog("bag-dialog", trigger);
  };
  if (openBagBtn) openBagBtn.addEventListener("click", () => handleOpenBag(openBagBtn));
  if (footerOpenBag) footerOpenBag.addEventListener("click", () => handleOpenBag(footerOpenBag));

  // Close buttons & backdrop click + restore focus on close
  document.querySelectorAll("[data-close-dialog]").forEach((btn) => {
    btn.addEventListener("click", () => closeDialog(btn.dataset.closeDialog));
  });

  ["guide-dialog", "bag-dialog"].forEach((id) => {
    const dlg = document.getElementById(id);
    if (!dlg) return;
    dlg.addEventListener("click", (event) => {
      if (event.target === dlg) closeDialog(id);
    });
    dlg.addEventListener("close", () => {
      if (state.lastTrigger && typeof state.lastTrigger.focus === "function") {
        state.lastTrigger.focus();
      }
      state.lastTrigger = null;
    });
  });

  // Checkout navigation
  const goCheckout = document.getElementById("go-checkout");
  const backToCart = document.getElementById("back-to-cart");
  const doneClose = document.getElementById("done-close");
  const cepInput = document.getElementById("ck-cep");

  if (goCheckout) {
    goCheckout.addEventListener("click", () => {
      if (state.bag.length === 0) return;
      populateCheckoutSummary();
      showBagView("checkout");
      const nameInput = document.getElementById("ck-name");
      if (nameInput) nameInput.focus();
    });
  }

  if (backToCart) {
    backToCart.addEventListener("click", () => {
      showBagView("cart");
      if (goCheckout) goCheckout.focus();
    });
  }

  if (cepInput) {
    cepInput.addEventListener("input", () => {
      cepInput.value = formatCepInput(cepInput.value);
    });
  }

  // Simulated checkout submit
  const checkoutForm = document.getElementById("checkout-form");
  if (checkoutForm) {
    checkoutForm.addEventListener("submit", (event) => {
      event.preventDefault();
      const nameEl = document.getElementById("ck-name");
      const emailEl = document.getElementById("ck-email");
      const cepEl = document.getElementById("ck-cep");

      clearFieldError("ck-name", "ck-name-error");
      clearFieldError("ck-email", "ck-email-error");
      clearFieldError("ck-cep", "ck-cep-error");

      const nameVal = (nameEl?.value || "").trim();
      const emailVal = (emailEl?.value || "").trim();
      const cepDigits = (cepEl?.value || "").replace(/\D/g, "");

      let firstInvalid = null;
      if (nameVal.length < 2) {
        setFieldError("ck-name", "ck-name-error", "Informe seu nome completo para o resumo simulado.");
        firstInvalid = firstInvalid || nameEl;
      }
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(emailVal)) {
        setFieldError("ck-email", "ck-email-error", "Informe um e-mail válido (ex.: voce@dominio.com.br).");
        firstInvalid = firstInvalid || emailEl;
      }
      if (cepDigits.length !== 8) {
        setFieldError("ck-cep", "ck-cep-error", "Informe um CEP com 8 dígitos (ex.: 01001-000).");
        firstInvalid = firstInvalid || cepEl;
      }

      if (firstInvalid) {
        firstInvalid.focus();
        return;
      }

      state.orderSeq += 1;
      const code = `DEMO-${String(state.orderSeq).padStart(4, "0")}`;
      const doneCode = document.getElementById("done-code");
      const doneSummary = document.getElementById("done-summary");
      const doneItems = document.getElementById("done-items");

      if (doneCode) doneCode.textContent = `Pedido simulado ${code}`;
      if (doneSummary) {
        doneSummary.textContent = `Simulação gerada para ${nameVal} (CEP ${formatCepInput(cepDigits)}).`;
      }
      if (doneItems) {
        clearElement(doneItems);
        state.bag.forEach((item) => {
          const product = CATALOG[item.productId];
          const colorLabel = product.colors[item.color].label;
          const row = document.createElement("div");
          row.className = "summary-row";
          const dt = document.createElement("dt");
          dt.textContent = `${item.qty}× ${product.name} (${colorLabel}, ${item.size})`;
          const dd = document.createElement("dd");
          dd.textContent = formatBRL(item.priceCents * item.qty);
          row.append(dt, dd);
          doneItems.append(row);
        });
        const totalRow = document.createElement("div");
        totalRow.className = "summary-row summary-total";
        const tdt = document.createElement("dt");
        tdt.textContent = "Total simulado";
        const tdd = document.createElement("dd");
        tdd.textContent = formatBRL(totalBagCents());
        totalRow.append(tdt, tdd);
        doneItems.append(totalRow);
      }

      state.bag = [];
      renderBag();
      checkoutForm.reset();
      showBagView("done");
      if (doneClose) doneClose.focus();
    });
  }

  if (doneClose) {
    doneClose.addEventListener("click", () => closeDialog("bag-dialog"));
  }
}

document.addEventListener("DOMContentLoaded", () => {
  document.querySelectorAll("[data-demo-js-submit]").forEach((btn) => {
    btn.disabled = false;
  });
  Object.keys(CATALOG).forEach(updateProductVisuals);
  renderBag();
  bindEvents();
});
