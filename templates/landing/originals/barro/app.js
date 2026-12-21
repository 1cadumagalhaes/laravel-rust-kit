(() => {
  'use strict';

  const KIT_PRICE = 189;
  const LOGISTICS_FEE = 24;
  const MIN_QTY = 1;
  const MAX_QTY = 4;

  const GLAZES = {
    aveia: {
      name: 'Aveia salpicada',
      desc: 'Creme quente acetinado com pintas escuras de ferro e borda tostada.',
      heroDesktop: './assets/hero-aveia-1280.webp',
      heroMobile: './assets/hero-aveia-mobile.webp',
      kiln: './assets/queima-aveia.webp',
      tile: './assets/tile-aveia.webp',
      altHero:
        'Duas canecas artesanais de grés com esmalte Aveia salpicada ao lado de argila crua, ferramentas de madeira e pano de linho listrado sobre superfície lavanda sob luz lateral de janela',
      altKiln:
        'Prateleira de forno com caneca em biscoito cru à esquerda e caneca finalizada com esmalte Aveia salpicada à direita, mais pequenas provas de esmalte',
    },
    ameixa: {
      name: 'Ameixa mate',
      desc: 'Berinjela profundo semi-fosco que clareia suavemente na borda moldada.',
      heroDesktop: './assets/hero-ameixa-1280.webp',
      heroMobile: './assets/hero-ameixa-mobile.webp',
      kiln: './assets/queima-ameixa.webp',
      tile: './assets/tile-ameixa.webp',
      altHero:
        'Duas canecas artesanais de grés com esmalte Ameixa mate ao lado de argila crua, ferramentas de madeira e pano de linho listrado sobre superfície lavanda sob luz lateral de janela',
      altKiln:
        'Prateleira de forno com caneca em biscoito cru à esquerda e caneca finalizada com esmalte Ameixa mate à direita, mais pequenas provas de esmalte',
    },
    salvia: {
      name: 'Sálvia de cinza',
      desc: 'Verde-cinza translúcido que acumula tom mais fundo nas marcas dos dedos.',
      heroDesktop: './assets/hero-salvia-1280.webp',
      heroMobile: './assets/hero-salvia-mobile.webp',
      kiln: './assets/queima-salvia.webp',
      tile: './assets/tile-salvia.webp',
      altHero:
        'Duas canecas artesanais de grés com esmalte Sálvia de cinza ao lado de argila crua, ferramentas de madeira e pano de linho listrado sobre superfície lavanda sob luz lateral de janela',
      altKiln:
        'Prateleira de forno com caneca em biscoito cru à esquerda e caneca finalizada com esmalte Sálvia de cinza à direita, mais pequenas provas de esmalte',
    },
  };

  const state = {
    glaze: 'aveia',
    qty: 1,
    logistics: 'retirada',
  };

  const formatBRL = (value) => `R$ ${value.toLocaleString('pt-BR')}`;

  const heroImg = document.querySelector('[data-hero-img]');
  const heroSourceMobile = document.querySelector('[data-hero-source-mobile]');
  const kilnImg = document.querySelector('[data-kiln-img]');
  const summaryImg = document.querySelector('[data-summary-img]');
  const glazeNameNodes = document.querySelectorAll('[data-glaze-name]');
  const glazeDescNodes = document.querySelectorAll('[data-glaze-desc]');
  const heroRadios = document.querySelectorAll('input[name="hero-glaze"]');
  const galleryRadios = document.querySelectorAll('input[name="glaze"]');
  const stateLabels = document.querySelectorAll('[data-state-for]');

  const qtyDec = document.getElementById('qty-dec');
  const qtyInc = document.getElementById('qty-inc');
  const qtyValue = document.getElementById('qty-value');
  const mugsCount = document.getElementById('mugs-count');
  const logisticsRadios = document.querySelectorAll('input[name="logistics"]');

  const lineKitLabel = document.getElementById('line-kit-label');
  const lineKitTotal = document.getElementById('line-kit-total');
  const lineLogisticsLabel = document.getElementById('line-logistics-label');
  const lineLogisticsTotal = document.getElementById('line-logistics-total');
  const lineGrandTotal = document.getElementById('line-grand-total');

  const form = document.getElementById('demo-form');
  const buyerName = document.getElementById('buyer-name');
  const buyerNameError = document.getElementById('buyer-name-error');
  const buyerBairro = document.getElementById('buyer-bairro');
  const resetBtn = document.getElementById('reset-demo');
  const demoResult = document.getElementById('demo-result');

  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

  function swapImage(imgEl, nextSrc, nextAlt) {
    if (!imgEl || imgEl.getAttribute('src') === nextSrc) {
      if (imgEl && nextAlt) imgEl.alt = nextAlt;
      return;
    }
    if (reducedMotion.matches) {
      imgEl.src = nextSrc;
      if (nextAlt) imgEl.alt = nextAlt;
      return;
    }
    imgEl.classList.add('is-swapping');
    const loader = new Image();
    loader.onload = () => {
      imgEl.src = nextSrc;
      if (nextAlt) imgEl.alt = nextAlt;
      imgEl.classList.remove('is-swapping');
    };
    loader.onerror = () => {
      imgEl.src = nextSrc;
      if (nextAlt) imgEl.alt = nextAlt;
      imgEl.classList.remove('is-swapping');
    };
    loader.src = nextSrc;
  }

  function applyGlaze(key) {
    if (!Object.prototype.hasOwnProperty.call(GLAZES, key)) return;
    state.glaze = key;
    const info = GLAZES[key];

    heroRadios.forEach((r) => {
      r.checked = r.value === key;
    });
    galleryRadios.forEach((r) => {
      r.checked = r.value === key;
    });
    stateLabels.forEach((el) => {
      const target = el.getAttribute('data-state-for');
      el.textContent = target === key ? '✓ Escolhido' : 'Escolher';
    });

    glazeNameNodes.forEach((el) => {
      el.textContent = info.name;
    });
    glazeDescNodes.forEach((el) => {
      el.textContent = info.desc;
    });

    if (heroSourceMobile) {
      heroSourceMobile.setAttribute('srcset', info.heroMobile);
    }
    swapImage(heroImg, info.heroDesktop, info.altHero);
    swapImage(kilnImg, info.kiln, info.altKiln);
    if (summaryImg) {
      summaryImg.src = info.tile;
      summaryImg.alt = `Amostra do acabamento ${info.name}`;
    }

    if (!demoResult.hidden) {
      renderDemoResult();
    }
  }

  function updateTotals() {
    const mugs = state.qty * 2;
    const kitSubtotal = state.qty * KIT_PRICE;
    const fee = state.logistics === 'motoboy' ? LOGISTICS_FEE : 0;
    const grand = kitSubtotal + fee;

    qtyValue.textContent = state.qty === 1 ? '1 kit' : `${state.qty} kits`;
    qtyDec.disabled = state.qty <= MIN_QTY;
    qtyInc.disabled = state.qty >= MAX_QTY;
    mugsCount.textContent = `Rende ${mugs} canecas de uso diário.`;

    lineKitLabel.textContent = `${state.qty} ${state.qty === 1 ? 'kit' : 'kits'} BARRO (${mugs} canecas)`;
    lineKitTotal.textContent = formatBRL(kitSubtotal);
    lineLogisticsLabel.textContent =
      state.logistics === 'motoboy'
        ? 'Entrega e coleta SP (exemplo)'
        : 'Retirada em Pinheiros';
    lineLogisticsTotal.textContent = formatBRL(fee);
    lineGrandTotal.textContent = formatBRL(grand);

    if (!demoResult.hidden) {
      renderDemoResult();
    }
  }

  function clearNameError() {
    buyerName.removeAttribute('aria-invalid');
    buyerNameError.hidden = true;
  }

  function renderDemoResult() {
    const name = buyerName.value.trim() || 'Visitante';
    const bairro = buyerBairro.value ? ` · Bairro: ${buyerBairro.value}` : '';
    const info = GLAZES[state.glaze];
    const mugs = state.qty * 2;
    const fee = state.logistics === 'motoboy' ? LOGISTICS_FEE : 0;
    const total = state.qty * KIT_PRICE + fee;
    const logisticsText =
      state.logistics === 'motoboy'
        ? 'Entrega e coleta local em São Paulo (R$ 24 no exemplo)'
        : 'Retirada e devolução sem custo em Pinheiros';

    demoResult.innerHTML = '';

    const pTitle = document.createElement('p');
    const strong = document.createElement('strong');
    strong.textContent = 'Resumo montado localmente';
    pTitle.appendChild(strong);

    const pDetail = document.createElement('p');
    pDetail.textContent = `${name}${bairro} — ${state.qty} ${state.qty === 1 ? 'kit' : 'kits'} (${mugs} canecas), acabamento ${info.name}. ${logisticsText}. Total demonstrativo: ${formatBRL(total)}.`;

    const pNote = document.createElement('p');
    pNote.textContent = 'Nenhum dado saiu deste navegador. Não há pedido real nem cobrança.';

    demoResult.append(pTitle, pDetail, pNote);
    demoResult.hidden = false;
  }

  heroRadios.forEach((radio) => {
    radio.addEventListener('change', () => {
      if (radio.checked) applyGlaze(radio.value);
    });
  });

  galleryRadios.forEach((radio) => {
    radio.addEventListener('change', () => {
      if (radio.checked) applyGlaze(radio.value);
    });
  });

  qtyDec.addEventListener('click', () => {
    if (state.qty > MIN_QTY) {
      state.qty -= 1;
      updateTotals();
    }
  });

  qtyInc.addEventListener('click', () => {
    if (state.qty < MAX_QTY) {
      state.qty += 1;
      updateTotals();
    }
  });

  logisticsRadios.forEach((radio) => {
    radio.addEventListener('change', () => {
      if (radio.checked) {
        state.logistics = radio.value;
        updateTotals();
      }
    });
  });

  buyerName.addEventListener('input', () => {
    if (buyerName.value.trim().length > 0) {
      clearNameError();
    }
  });

  form.addEventListener('submit', (event) => {
    event.preventDefault();
    const name = buyerName.value.trim();
    if (!name) {
      buyerName.setAttribute('aria-invalid', 'true');
      buyerNameError.hidden = false;
      buyerName.focus();
      demoResult.hidden = true;
      return;
    }
    clearNameError();
    renderDemoResult();
  });

  resetBtn.addEventListener('click', () => {
    state.qty = 1;
    state.logistics = 'retirada';
    logisticsRadios.forEach((r) => {
      r.checked = r.value === 'retirada';
    });
    buyerName.value = '';
    buyerBairro.value = '';
    clearNameError();
    demoResult.hidden = true;
    demoResult.innerHTML = '';
    applyGlaze('aveia');
    updateTotals();
  });

  document.querySelectorAll('[data-demo-js-submit]').forEach((btn) => {
    btn.disabled = false;
  });
  applyGlaze('aveia');
  updateTotals();
})();
