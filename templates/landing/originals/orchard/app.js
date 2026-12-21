/* Enxerto — offline interactive orchard mini-lesson (zero external network) */
(function () {
  "use strict";

  const VARIETIES = {
    limao: {
      name: "Limão-taiti",
      lower: "limão-taiti",
      article: "o",
      latin: "Citrus × latifolia",
      desc: "casca fina verde-limão, polpa amarelada e folha oval pontuda.",
      leafFill: "#3f8636",
      sproutFills: ["#4f993e", "#68ae46", "#3a7f34"],
      scionBark: "#4f6a3c",
      fruitFill: "#75a632",
      fruitHighlight: "#e9f39a",
      fruitRx: 42,
      fruitRy: 48,
      leafShape: "M292 184 C248 158 212 134 196 102 C236 106 276 130 292 184 Z",
      sproutPaths: [
        "M422 204 C448 164 494 148 532 162 C498 198 456 216 422 204 Z",
        "M454 166 C462 118 494 82 536 74 C528 118 494 156 454 166 Z",
        "M466 146 C446 106 414 82 376 80 C392 118 428 144 466 146 Z",
      ],
    },
    laranja: {
      name: "Laranja-pera",
      lower: "laranja-pera",
      article: "a",
      latin: "Citrus × sinensis",
      desc: "fruto cheio de caldo âmbar, folha mais larga com pecíolo alado.",
      leafFill: "#2a6d38",
      sproutFills: ["#2f7a3c", "#4b9648", "#245d31"],
      scionBark: "#5c6038",
      fruitFill: "#e4721d",
      fruitHighlight: "#fbd478",
      fruitRx: 45,
      fruitRy: 46,
      leafShape: "M292 184 C236 164 202 128 190 92 C240 88 282 122 292 184 Z",
      sproutPaths: [
        "M422 204 C444 156 496 134 538 154 C504 202 458 220 422 204 Z",
        "M454 166 C452 110 492 70 542 70 C538 122 500 162 454 166 Z",
        "M466 146 C438 98 400 72 368 78 C382 124 422 148 466 146 Z",
      ],
    },
    mexerica: {
      name: "Mexerica-poncã",
      lower: "mexerica-poncã",
      article: "a",
      latin: "Citrus reticulata",
      desc: "casca solta avermelhada, gomos aromáticos e folha estreita lanceolada.",
      leafFill: "#266236",
      sproutFills: ["#2d733e", "#4e8f48", "#1f5330"],
      scionBark: "#54563a",
      fruitFill: "#d8501c",
      fruitHighlight: "#f9bf6a",
      fruitRx: 48,
      fruitRy: 38,
      leafShape: "M292 184 C252 150 220 120 198 84 C238 98 272 132 292 184 Z",
      sproutPaths: [
        "M422 204 C456 176 502 162 544 166 C508 192 462 208 422 204 Z",
        "M454 166 C476 124 508 92 548 76 C532 114 496 148 454 166 Z",
        "M466 146 C444 114 414 86 382 70 C402 104 434 134 466 146 Z",
      ],
    },
  };

  const TIMELINE = [
    {
      label: "Agora (dia 0)",
      guidance: "Fita firme selando a fenda. Sombra leve e nada de molhar o corte.",
      caption: "No quintal real: agora começa a espera. Nada de puxar a fita antes da hora.",
    },
    {
      label: "Dia 10 · calo",
      guidance: "Um anel claro de calo começa a soldar as cascas por baixo da fita.",
      caption: "No quintal real: por volta de 10 dias as células cicatrizam, se o ramo continuar verde.",
    },
    {
      label: "Dia 21 · gema inchada",
      guidance: "A gema acima da fita acordou e inchou. Sinal bom: a união pegou.",
      caption: "No quintal real: entre 21 e 30 dias o olho começa a estourar. Ainda vá com calma.",
    },
    {
      label: "Dia 45 · primeiro broto",
      guidance: "Primeiro broto verdadeiro aberto, já com o desenho de folha da variedade escolhida.",
      caption: "No quintal real: cerca de 45 dias até abrir as primeiras folhas. Ainda falta muito sol.",
    },
    {
      label: "~2 anos · primeira fruta",
      guidance: "Com poda, água e sol, o mesmo galho agora carrega o primeiro fruto do seu quintal.",
      caption: "Na vida real nada é instantâneo: cerca de 2 anos até colher a primeira fruta madura.",
    },
  ];

  const state = {
    variety: "limao",
    seated: false,
    tapeTurns: 0,
    timeStage: 0,
    reserved: false,
  };

  const orchard = document.querySelector(".orchard");
  const radios = document.querySelectorAll('input[name="variedade"]');
  const readoutName = document.getElementById("readout-name");
  const readoutLatin = document.getElementById("readout-latin");
  const readoutDesc = document.getElementById("readout-desc");

  const scarVarietyArticle = document.getElementById("scar-variety-article");
  const scarVarietyName = document.getElementById("scar-variety-name");
  const scarStepLabel = document.getElementById("scar-step-label");
  const scarGuidance = document.getElementById("scar-guidance");
  const graftStatus = document.getElementById("graft-status");

  const scion = document.getElementById("graft-scion");
  const cambiumGuides = document.getElementById("cambium-guides");
  const graftSap = document.getElementById("graft-sap");
  const wrapPad = document.getElementById("wrap-pad");
  const scionLeaf = document.getElementById("scion-leaf");
  const scionBark = document.querySelector(".scion-bark");
  const callusLayer = document.getElementById("callus-layer");
  const budLayer = document.getElementById("bud-layer");
  const sproutLayer = document.getElementById("sprout-layer");
  const fruitLayer = document.getElementById("fruit-layer");
  const sproutLeaves = [
    document.getElementById("sprout-leaf-1"),
    document.getElementById("sprout-leaf-2"),
    document.getElementById("sprout-leaf-3"),
  ];
  const miniFruitBody = document.getElementById("mini-fruit-body");
  const miniFruitHighlight = document.getElementById("mini-fruit-highlight");
  const miniFruitShadow = document.getElementById("mini-fruit-shadow");

  const btnSeat = document.getElementById("btn-seat");
  const btnWrap = document.getElementById("btn-wrap");
  const tapeRange = document.getElementById("tape-range");
  const tapeCount = document.getElementById("tape-count");
  const timeRange = document.getElementById("time-range");
  const timeLabel = document.getElementById("time-label");
  const btnAdvanceTime = document.getElementById("btn-advance-time");
  const btnResetGraft = document.getElementById("btn-reset-graft");
  const timeCaption = document.getElementById("time-caption");

  const summaryVariety = document.getElementById("summary-variety");
  const summaryGraft = document.getElementById("summary-graft");

  const reserveForm = document.getElementById("reserve-form");
  const btnSubmitReserve = reserveForm.querySelector("[data-demo-js-submit]");
  if (btnSubmitReserve) btnSubmitReserve.disabled = false;
  const resName = document.getElementById("res-name");
  const resEmail = document.getElementById("res-email");
  const resSlot = document.getElementById("res-slot");
  const errName = document.getElementById("err-name");
  const errEmail = document.getElementById("err-email");
  const errSlot = document.getElementById("err-slot");
  const reserveReceipt = document.getElementById("reserve-receipt");
  const receiptDetails = document.getElementById("receipt-details");
  const btnClearReserve = document.getElementById("btn-clear-reserve");
  const sealReserved = document.getElementById("seal-reserved");

  function announce(msg) {
    graftStatus.textContent = msg;
  }

  function applyVariety(key) {
    const v = VARIETIES[key] || VARIETIES.limao;
    state.variety = key;
    orchard.dataset.variety = key;

    readoutName.textContent = v.name;
    readoutLatin.textContent = v.latin;
    readoutDesc.textContent = v.desc;
    if (scarVarietyArticle) {
      scarVarietyArticle.textContent = v.article;
    }
    scarVarietyName.textContent = v.lower;
    summaryVariety.textContent = v.name;

    scionLeaf.setAttribute("d", v.leafShape);
    scionLeaf.setAttribute("fill", v.leafFill);
    if (scionBark) {
      scionBark.setAttribute("fill", v.scionBark);
    }

    sproutLeaves.forEach((el, idx) => {
      if (!el) return;
      el.setAttribute("d", v.sproutPaths[idx]);
      el.setAttribute("fill", v.sproutFills[idx]);
    });

    miniFruitBody.setAttribute("fill", v.fruitFill);
    miniFruitBody.setAttribute("rx", String(v.fruitRx));
    miniFruitBody.setAttribute("ry", String(v.fruitRy));
    miniFruitShadow.setAttribute("rx", String(v.fruitRx));
    miniFruitShadow.setAttribute("ry", String(v.fruitRy));
    miniFruitHighlight.setAttribute("fill", v.fruitHighlight);

    announce("Ramo selecionado: " + v.name + ". " + v.desc);
  }

  function setToggleLayer(el, show) {
    el.classList.toggle("growth-visible", show);
    el.classList.toggle("growth-hidden", !show);
  }

  function renderGraft() {
    scion.classList.toggle("is-seated", state.seated);
    if (state.seated) {
      scion.style.transform = "";
    }
    cambiumGuides.classList.toggle("is-hidden", state.seated);
    graftSap.classList.toggle("is-visible", state.seated);
    wrapPad.classList.toggle("is-active", state.seated && state.tapeTurns < 5);

    for (let i = 1; i <= 5; i += 1) {
      const wrap = document.getElementById("tape-wrap-" + i);
      if (wrap) {
        wrap.classList.toggle("is-on", i <= state.tapeTurns);
      }
    }

    tapeRange.value = String(state.tapeTurns);
    tapeCount.textContent = String(state.tapeTurns);
    timeRange.value = String(state.timeStage);

    const tl = TIMELINE[state.timeStage];
    timeLabel.textContent = tl.label;

    const showGrowth = state.seated && state.tapeTurns === 5;
    setToggleLayer(callusLayer, showGrowth && state.timeStage >= 1);
    setToggleLayer(budLayer, showGrowth && state.timeStage >= 2);
    setToggleLayer(sproutLayer, showGrowth && state.timeStage >= 3);
    setToggleLayer(fruitLayer, showGrowth && state.timeStage >= 4);

    btnSeat.disabled = state.seated;
    btnSeat.textContent = state.seated ? "Ramo encaixado ✓" : "Encaixar o ramo";
    btnWrap.disabled = !state.seated || state.tapeTurns >= 5;
    btnWrap.textContent = state.tapeTurns >= 5 ? "Amarração concluída ✓" : "Enrolar +1 volta";
    tapeRange.disabled = !state.seated;
    timeRange.disabled = !showGrowth;
    btnAdvanceTime.disabled = !showGrowth || state.timeStage >= 4;
    btnAdvanceTime.textContent = state.timeStage >= 4 ? "Ciclo completo ✓" : "Avançar dias";

    if (!state.seated) {
      scarStepLabel.textContent = "Passo 1 de 3 · Encaixe";
      scarGuidance.textContent = "Puxe o ramo para baixo (ou pressione Encaixar o ramo) até alinhar casca com casca.";
      timeCaption.textContent = "Aqui na tela aceleramos o calendário. No quintal real, a brotação leva de 21 a 45 dias e a primeira fruta pede cerca de 2 anos.";
      summaryGraft.textContent = "aguardando prática";
    } else if (state.tapeTurns < 5) {
      scarStepLabel.textContent = "Passo 2 de 3 · Amarração (" + state.tapeTurns + "/5)";
      scarGuidance.textContent = "Deslize sobre a fenda ou use o controle abaixo para passar 5 voltas firmes de fita.";
      timeCaption.textContent = "A fita evita sol e água na ferida enquanto as cascas se unem.";
      summaryGraft.textContent = "encaixado · " + state.tapeTurns + "/5 voltas de fita";
    } else {
      scarStepLabel.textContent = "Passo 3 de 3 · " + tl.label;
      scarGuidance.textContent = tl.guidance;
      timeCaption.textContent = tl.caption;
      summaryGraft.textContent = "prática concluída (" + tl.label + ")";
    }
  }

  function seatScion() {
    if (state.seated) return;
    state.seated = true;
    renderGraft();
    announce("Ramo encaixado na fenda. Agora passe 5 voltas da fita de enxertia.");
  }

  function setTapeTurns(n) {
    if (!state.seated) return;
    const clamped = Math.max(0, Math.min(5, n));
    if (clamped === state.tapeTurns) return;
    state.tapeTurns = clamped;
    if (clamped < 5) {
      state.timeStage = 0;
    }
    renderGraft();
    if (clamped === 5) {
      announce("Amarração concluída com 5 voltas. Avance os dias para observar o broto.");
    } else {
      announce("Fita com " + clamped + " de 5 voltas.");
    }
  }

  function setTimeStage(stage) {
    if (!state.seated || state.tapeTurns < 5) return;
    const clamped = Math.max(0, Math.min(4, stage));
    if (clamped === state.timeStage) return;
    state.timeStage = clamped;
    renderGraft();
    announce(TIMELINE[clamped].label + ": " + TIMELINE[clamped].guidance);
  }

  function resetGraft() {
    state.seated = false;
    state.tapeTurns = 0;
    state.timeStage = 0;
    scion.style.transform = "";
    renderGraft();
    announce("Prática reiniciada. Encaixe o ramo na fenda novamente.");
  }

  // Bind radio hanging tags
  radios.forEach((radio) => {
    radio.addEventListener("change", (ev) => {
      applyVariety(ev.target.value);
    });
  });

  // Bind buttons & keyboard-friendly range sliders
  btnSeat.addEventListener("click", seatScion);
  btnWrap.addEventListener("click", () => setTapeTurns(state.tapeTurns + 1));
  tapeRange.addEventListener("input", (ev) => setTapeTurns(Number(ev.target.value)));
  timeRange.addEventListener("input", (ev) => setTimeStage(Number(ev.target.value)));
  btnAdvanceTime.addEventListener("click", () => setTimeStage(state.timeStage + 1));
  btnResetGraft.addEventListener("click", resetGraft);

  // Keyboard support on draggable SVG scion itself
  scion.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" || ev.key === " " || ev.key === "ArrowDown") {
      ev.preventDefault();
      seatScion();
    }
  });

  // Pointer drag down to seat the scion directly in the V-cleft
  let dragStartY = 0;
  let dragging = false;

  scion.addEventListener("pointerdown", (ev) => {
    if (state.seated) return;
    dragging = true;
    dragStartY = ev.clientY;
    scion.classList.add("is-dragging");
    scion.setPointerCapture(ev.pointerId);
  });

  scion.addEventListener("pointermove", (ev) => {
    if (!dragging || state.seated) return;
    const rect = scion.ownerSVGElement.getBoundingClientRect();
    const scale = 680 / Math.max(rect.height, 1);
    const delta = Math.max(0, Math.min(104, (ev.clientY - dragStartY) * scale));
    scion.style.transform = "translate(0px, " + (-104 + delta) + "px)";
    if (delta >= 72) {
      dragging = false;
      scion.classList.remove("is-dragging");
      scion.style.transform = "";
      seatScion();
    }
  });

  function cancelDrag() {
    if (!dragging) return;
    dragging = false;
    scion.classList.remove("is-dragging");
    scion.style.transform = "";
  }
  scion.addEventListener("pointerup", cancelDrag);
  scion.addEventListener("pointercancel", cancelDrag);

  // Pointer scrub across wound to wrap tape turns intuitively
  let wrapDragging = false;
  let wrapAccum = 0;
  let wrapLastX = 0;

  wrapPad.addEventListener("pointerdown", (ev) => {
    if (!state.seated || state.tapeTurns >= 5) return;
    wrapDragging = true;
    wrapLastX = ev.clientX;
    wrapAccum = 0;
    wrapPad.setPointerCapture(ev.pointerId);
  });

  wrapPad.addEventListener("pointermove", (ev) => {
    if (!wrapDragging) return;
    const dx = Math.abs(ev.clientX - wrapLastX);
    wrapLastX = ev.clientX;
    wrapAccum += dx;
    if (wrapAccum >= 38) {
      wrapAccum = 0;
      setTapeTurns(state.tapeTurns + 1);
      if (state.tapeTurns >= 5) {
        wrapDragging = false;
      }
    }
  });

  wrapPad.addEventListener("pointerup", () => { wrapDragging = false; });
  wrapPad.addEventListener("pointercancel", () => { wrapDragging = false; });

  // Demo reservation form validation (offline, zero network)
  function clearErrors() {
    [
      [resName, errName],
      [resEmail, errEmail],
      [resSlot, errSlot],
    ].forEach(([field, errEl]) => {
      field.removeAttribute("aria-invalid");
      errEl.textContent = "";
      errEl.hidden = true;
    });
  }

  function showError(field, errEl, message) {
    field.setAttribute("aria-invalid", "true");
    errEl.textContent = message;
    errEl.hidden = false;
  }

  reserveForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    clearErrors();

    const nameVal = resName.value.trim();
    const emailVal = resEmail.value.trim();
    const slotVal = resSlot.value;
    let firstInvalid = null;

    if (nameVal.length < 2) {
      showError(resName, errName, "Escreva seu nome para carimbar a simulação.");
      firstInvalid = firstInvalid || resName;
    }

    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(emailVal)) {
      showError(resEmail, errEmail, "Informe um e-mail válido no formato nome@exemplo.com (fictício).");
      firstInvalid = firstInvalid || resEmail;
    }

    if (!slotVal) {
      showError(resSlot, errSlot, "Escolha um sábado fictício na lista.");
      firstInvalid = firstInvalid || resSlot;
    }

    if (firstInvalid) {
      firstInvalid.focus();
      return;
    }

    const v = VARIETIES[state.variety];
    state.reserved = true;
    receiptDetails.textContent =
      nameVal + " (" + emailVal + ") · " + slotVal + " · ramo escolhido: " + v.name + ".";
    reserveForm.hidden = true;
    reserveReceipt.hidden = false;
    sealReserved.removeAttribute("hidden");
    sealReserved.classList.remove("is-stamping");
    void sealReserved.getBoundingClientRect();
    sealReserved.classList.add("is-stamping");
  });

  btnClearReserve.addEventListener("click", () => {
    state.reserved = false;
    reserveForm.reset();
    clearErrors();
    reserveReceipt.hidden = true;
    reserveForm.hidden = false;
    sealReserved.setAttribute("hidden", "");
    sealReserved.classList.remove("is-stamping");
    resName.focus();
  });

  // Initial sync
  applyVariety("limao");
  renderGraft();
})();
