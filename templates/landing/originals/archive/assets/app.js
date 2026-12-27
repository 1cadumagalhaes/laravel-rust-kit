(() => {
  "use strict";

  const MAPS = window.ARCHIVE_MAPS || { facade: { windows: [] }, blueprint: { bays: [] } };

  const ARTIFACT_META = {
    photo: {
      title: "Foto · Ed. Solimar (jul/1976)",
      frontSrc: () => (state.revealed ? "assets/img/photo-fachada-revelada.webp" : "assets/img/photo-fachada-bw.webp"),
      backSrc: () => "assets/img/photo-verso.webp",
      frontAlt: () =>
        state.revealed
          ? "Fotografia revelada do Edifício Solimar com a janela do 403 entreaberta em luz âmbar e círculo vermelho alinhado ao 303 e ao 503."
          : "Fotografia P&B da fachada do Edifício Solimar: quatro andares visíveis (2º ao 5º) e quatro colunas de janelas alinhadas.",
      backAlt: () =>
        "Verso da fotografia com carimbo Foto Naval (16 jul 1976) e anotação a lápis sobre a veneziana apagada e 14 cm mais recuada no 4º andar.",
      instruction: () =>
        state.revealed
          ? "Revelação concluída: a terceira coluna do 4º andar abriu-se em luz âmbar."
          : "Clique ou use Tab/Enter sobre a janela suspeita da fachada.",
      transcriptFront: [
        "Ed. Solimar, 118 — Boqueirão, Santos (jul/1976).",
        "Quatro andares visíveis (2º ao 5º), quatro colunas verticais de janelas.",
        "Compare a luz e o recuo de cada coluna no 4º andar com o 3º e o 5º.",
      ],
      transcriptBack: [
        "Carimbo: FOTO NAVAL — Rua do Comércio, 48 · Santos, SP · 16 JUL 1976 · Chapa 04-A.",
        "“Edifício Solimar — fachada norte. Foto tirada às 19h10, dia de ressaca. Contei quatro janelas por andar do 2º ao 5º — todas iguais. Mas no 4º andar há uma veneziana totalmente fechada e apagada, exatamente alinhada acima do 303 e abaixo do 503. O caixilho dela parece 14 cm mais recuado para dentro. Nenhuma luz. Nenhum reflexo.”",
      ],
    },
    blueprint: {
      title: "Planta · 4º pavimento (Esc. 1:100)",
      frontSrc: () => "assets/img/blueprint-front.webp",
      backSrc: () => "assets/img/blueprint-back.webp",
      frontAlt: () =>
        "Planta heliográfica dobrada do 4º pavimento do Edifício Solimar. Total 24,00 m divididos em 4 módulos de 6,00 m: 401, 402, vão sem porta marcado como recuo técnico, e 404.",
      backAlt: () =>
        "Verso da planta com corte vertical do 3º, 4º e 5º andares mostrando que não existe poço técnico acima nem abaixo do vão do 4º andar.",
      instruction: () => "Clique ou use Tab/Enter sobre o módulo que falta no registro do 4º andar.",
      transcriptFront: [
        "Prancha A-04 · Rev. 02 — Out/1974 · Norte (Praia) ↑.",
        "Cota total da fachada: 24,00 m (quatro módulos de 6,00 m).",
        "Unidades numeradas: 401 (6,00 m), 402 (6,00 m) e 404 (6,00 m). Entre 402 e 404 consta um trecho hachurado rotulado “RECUO TÉCNICO (SEM ACESSO)” com uma marca vermelha de porta fechada no corredor.",
        "Anotação em vermelho: “401 (6,0) + 402 (6,0) + 404 (6,0) = 18,00 m. Faltam 6,00 m!”",
      ],
      transcriptBack: [
        "Verso da prancha A-04 — Corte esquemático da prumada norte:",
        "5º andar: 501 · 502 · 503 · 504 (todos 6,00 m).",
        "4º andar: 401 · 402 · [??? 6,00 m sem porta] · 404.",
        "3º andar: 301 · 302 · 303 · 304 (todos 6,00 m).",
        "“Não existe poço técnico no 3º nem no 5º andar. O encanamento do 503 desce reto até o 303 pela coluna C. A alvenaria do corredor do 4º andar foi levantada por fora em 1974.”",
      ],
    },
    note: {
      title: "Bilhete · Hotel Atlântico (14/07/76)",
      frontSrc: () => "assets/img/hotel-note-front.webp",
      backSrc: () => "assets/img/hotel-note-back.webp",
      frontAlt: () =>
        "Bilhete manuscrito em papel timbrado do Hotel Atlântico do Boqueirão, Santos, 14 de julho de 1976.",
      backAlt: () =>
        "Verso do bilhete com carimbo da portaria de 14 jul 1976 e tabela do claviculário apontando a retirada da chave 403 em 12/07/76.",
      instruction: () => "Vire o papel para ler o registro do claviculário da portaria.",
      transcriptFront: [
        "Hotel Atlântico do Boqueirão · Av. Vicente de Carvalho · Santos — SP · Tel. 2-4419.",
        "“Seu Ivo, no livro da portaria o 4º andar pula direto do 402 para o 404. Fui conferir o corredor às duas da manhã: a fenda de cartas entre os dois ainda está lá, só que pintada por cima. Da calçada da praia, conte da esquerda pra direita no 4º andar. A terceira janela nunca reflete o poste nem acende às sete. Se o arquiteto não mentiu, sobram seis metros trancados ali. — M. (portaria da noite)”",
      ],
      transcriptBack: [
        "Carimbo: PORTARIA · 14 JUL 76 · RECEBIDO.",
        "Claviculário — gancho 4º andar: 401 OK · 402 OK · 403 RETIRADA em 12/07/76 (sem nome) · 404 OK (Sr. Arnaldo).",
        "“Para conferir sem subir: 1. Na foto da fachada, localize a terceira janela do 4º andar (a única apagada da prumada). 2. Na planta dobrada, marque o vão de 6,00 m entre o 402 e o 404. A chave de latão encaixa lá. Deixe a foto revelar o resto.”",
      ],
    },
  };

  const state = {
    stage: "closed",
    mobileActive: "photo",
    photoFound: false,
    blueprintFound: false,
    revealed: false,
    zTop: 30,
    flipped: { photo: false, blueprint: false, note: false },
    offsets: {
      photo: { x: 0, y: 0, rot: -2.4 },
      blueprint: { x: 0, y: 0, rot: 0.9 },
      note: { x: 0, y: 0, rot: 3.1 },
    },
    inspectTarget: null,
    inspectBack: false,
    lastOpener: null,
  };

  const $ = (sel) => document.querySelector(sel);
  const body = document.body;
  const openBtn = $("#open-envelope-btn");
  const flapHinge = $("#flap-hinge");
  const envAssembly = $("#envelope-assembly");
  const evidenceTable = $("#evidence-table");
  const statusLine = $("#status-line");
  const clueCounter = $("#clue-counter");
  const toggleIndexBtn = $("#toggle-index-btn");
  const reorganizeBtn = $("#reorganize-btn");
  const indexDrawer = $("#index-drawer");
  const replySealBtn = $("#reply-letter-btn");
  const openReplyIndexBtn = $("#open-reply-index-btn");
  const tabLetter = $("#tab-letter");

  const inspectDialog = $("#inspect-dialog");
  const inspectTitle = $("#inspect-title");
  const inspectInstruction = $("#inspect-instruction");
  const inspectImg = $("#inspect-img");
  const inspectHotspots = $("#inspect-hotspots");
  const inspectCopy = $("#inspect-copy");
  const inspectFeedback = $("#inspect-feedback");
  const inspectFlipBtn = $("#inspect-flip-btn");
  const inspectCloseBtn = $("#inspect-close-btn");

  const letterDialog = $("#letter-dialog");
  const letterCloseBtn = $("#letter-close-btn");
  const inviteForm = $("#invite-form");
  const inviteSubmitBtn = inviteForm.querySelector("[data-demo-js-submit]");
  if (inviteSubmitBtn) inviteSubmitBtn.disabled = false;
  const subName = $("#sub-name");
  const subEmail = $("#sub-email");
  const errName = $("#err-name");
  const errEmail = $("#err-email");
  const stubReceipt = $("#stub-receipt");
  const receiptSummary = $("#receipt-summary");
  const receiptResetBtn = $("#receipt-reset-btn");

  function setStatus(msg, alsoInspect = false) {
    statusLine.textContent = msg;
    if (alsoInspect && inspectDialog.open) {
      inspectFeedback.textContent = msg;
    }
  }

  function updateCounter() {
    if (state.stage === "closed") {
      clueCounter.textContent = "Envelope selado";
      return;
    }
    const found = (state.photoFound ? 1 : 0) + (state.blueprintFound ? 1 : 0);
    if (state.revealed) {
      clueCounter.textContent = "Contradição resolvida · 403";
    } else {
      clueCounter.textContent = `${found} de 2 marcas cruzadas`;
    }
    const pMark = $("#mark-photo-state");
    const bMark = $("#mark-blueprint-state");
    if (pMark) {
      pMark.textContent = state.photoFound ? "marcada (4º/3ª)" : "pendente";
      pMark.classList.toggle("is-found", state.photoFound);
    }
    if (bMark) {
      bMark.textContent = state.blueprintFound ? "marcado (6,00 m)" : "pendente";
      bMark.classList.toggle("is-found", state.blueprintFound);
    }
  }

  function applyTransform(id) {
    const el = $(`#obj-${id}`);
    if (!el) return;
    const o = state.offsets[id];
    if (window.matchMedia("(max-width: 780px)").matches) {
      el.style.transform = "";
      return;
    }
    el.style.transform = `translate3d(${o.x}px, ${o.y}px, 0) rotate(${o.rot}deg)`;
  }

  function bringToFront(id) {
    const el = $(`#obj-${id}`);
    if (!el) return;
    state.zTop += 1;
    el.style.zIndex = String(state.zTop);
  }

  function isReducedMotion() {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  function openEnvelope() {
    if (state.stage === "open") return;
    state.stage = "open";
    envAssembly.classList.add("is-opening");
    flapHinge.style.transform = "rotateX(168deg)";
    const delay = isReducedMotion() ? 20 : 420;
    window.setTimeout(() => {
      evidenceTable.hidden = false;
      body.dataset.stage = "open";
      toggleIndexBtn.hidden = false;
      reorganizeBtn.hidden = false;
      updateCounter();
      setStatus(
        "Examine a foto, a planta e o bilhete. Marque a janela apagada no 4º andar e o vão de 6,00 m na planta."
      );
      // Focus the first object's action on open for keyboard users
      const firstHandle = $('[data-handle="photo"]');
      if (firstHandle && !window.matchMedia("(max-width: 780px)").matches) {
        firstHandle.focus();
      } else {
        const tabPhoto = $("#tab-photo");
        if (tabPhoto) tabPhoto.focus();
      }
    }, delay);
  }

  /* Flap pull-down drag OR click OR Enter/Space */
  let flapDrag = null;
  openBtn.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    flapDrag = { id: e.pointerId, startY: e.clientY, moved: false };
    openBtn.setPointerCapture(e.pointerId);
  });

  openBtn.addEventListener("pointermove", (e) => {
    if (!flapDrag || e.pointerId !== flapDrag.id) return;
    const delta = e.clientY - flapDrag.startY;
    if (Math.abs(delta) > 8) flapDrag.moved = true;
    const angle = Math.max(0, Math.min(155, Math.abs(delta) * 1.4));
    flapHinge.style.transform = `rotateX(${angle}deg)`;
    if (Math.abs(delta) > 48) {
      flapDrag = null;
      openEnvelope();
    }
  });

  openBtn.addEventListener("pointerup", () => {
    if (!flapDrag) return;
    flapDrag = null;
    openEnvelope();
  });

  openBtn.addEventListener("pointercancel", () => {
    if (flapDrag) {
      flapDrag = null;
      flapHinge.style.transform = "rotateX(0deg)";
    }
  });

  openBtn.addEventListener("click", (e) => {
    // Handles keyboard Enter/Space and standard click fallback
    if (e.detail === 0 || state.stage === "closed") {
      openEnvelope();
    }
  });

  /* Build clickable + keyboard-accessible hotspots for facade & blueprint */
  function buildHotspots(container, type) {
    container.innerHTML = "";
    if (type === "facade") {
      for (const win of MAPS.facade.windows) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "hotspot-btn";
        btn.dataset.kind = "facade";
        btn.dataset.unit = String(win.unit);
        btn.dataset.target = win.is_target ? "true" : "false";
        btn.style.left = `${win.left_pct}%`;
        btn.style.top = `${win.top_pct}%`;
        btn.style.width = `${win.width_pct}%`;
        btn.style.height = `${win.height_pct}%`;
        btn.setAttribute("aria-label", `${win.floor}º andar, ${win.col}ª coluna`);
        if (state.photoFound && win.is_target) {
          btn.classList.add("is-marked");
          btn.setAttribute("aria-pressed", "true");
        } else {
          btn.setAttribute("aria-pressed", "false");
        }
        btn.addEventListener("click", () => handleFacadePick(win, btn));
        container.appendChild(btn);
      }
    } else if (type === "blueprint") {
      for (const bay of MAPS.blueprint.bays) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "hotspot-btn";
        btn.dataset.kind = "blueprint";
        btn.dataset.bay = bay.id;
        btn.dataset.target = bay.is_target ? "true" : "false";
        btn.style.left = `${bay.left_pct}%`;
        btn.style.top = `${bay.top_pct}%`;
        btn.style.width = `${bay.width_pct}%`;
        btn.style.height = `${bay.height_pct}%`;
        btn.setAttribute("aria-label", bay.is_target ? "Vão entre 402 e 404 na planta" : `Apartamento ${bay.label} na planta`);
        if (state.blueprintFound && bay.is_target) {
          btn.classList.add("is-marked");
          btn.setAttribute("aria-pressed", "true");
        } else {
          btn.setAttribute("aria-pressed", "false");
        }
        btn.addEventListener("click", () => handleBlueprintPick(bay, btn));
        container.appendChild(btn);
      }
    }
  }

  function syncMarkedHotspots() {
    document.querySelectorAll('.hotspot-btn[data-kind="facade"][data-target="true"]').forEach((el) => {
      el.classList.toggle("is-marked", state.photoFound);
      el.setAttribute("aria-pressed", String(state.photoFound));
    });
    document.querySelectorAll('.hotspot-btn[data-kind="blueprint"][data-target="true"]').forEach((el) => {
      el.classList.toggle("is-marked", state.blueprintFound);
      el.setAttribute("aria-pressed", String(state.blueprintFound));
    });
  }

  function handleFacadePick(win, btn) {
    if (win.is_target) {
      state.photoFound = true;
      syncMarkedHotspots();
      updateCounter();
      setStatus(
        state.blueprintFound
          ? "As duas marcas coincidem: apartamento 403 encontrado."
          : "Janela localizada: 4º andar, 3ª coluna (acima do 303 e abaixo do 503). Agora marque o vão de 6,00 m na planta.",
        true
      );
      checkRevelation();
    } else {
      btn.classList.add("is-wrong");
      window.setTimeout(() => btn.classList.remove("is-wrong"), 900);
      setStatus(
        win.floor === 4
          ? `${win.floor}º andar, ${win.col}ª coluna tem cortina ou reflexo de vidro. Procure a veneziana fechada e mais escura do 4º andar.`
          : `Essa janela fica no ${win.floor}º andar. O bilhete e a planta apontam para o 4º andar.`,
        true
      );
    }
  }

  function handleBlueprintPick(bay, btn) {
    if (bay.is_target) {
      state.blueprintFound = true;
      syncMarkedHotspots();
      updateCounter();
      setStatus(
        state.photoFound
          ? "As duas marcas coincidem: apartamento 403 encontrado."
          : "Vão encontrado: 6,00 m sem porta entre o 402 e o 404. Agora marque a janela correspondente na foto da fachada.",
        true
      );
      checkRevelation();
    } else {
      btn.classList.add("is-wrong");
      window.setTimeout(() => btn.classList.remove("is-wrong"), 900);
      setStatus(
        `O apartamento ${bay.label} existe no registro e mede 6,00 m. Procure o trecho hachurado sem porta entre o 402 e o 404.`,
        true
      );
    }
  }

  function checkRevelation() {
    if (!state.photoFound || !state.blueprintFound || state.revealed) return;
    state.revealed = true;
    body.dataset.revealed = "true";
    // Flip photo back to front if user was looking at verso
    if (state.flipped.photo) {
      setFlip("photo", false);
    }
    // Update inspect modal live if currently showing photo front
    if (inspectDialog.open && state.inspectTarget === "photo" && !state.inspectBack) {
      renderInspectContent();
    }
    if (openReplyIndexBtn) openReplyIndexBtn.hidden = false;
    tabLetter.hidden = false;
    updateCounter();
    setStatus(
      "Contradição resolvida: a prumada 303–503 coincide com a janela apagada e os 6,00 m ocultos. A foto revelou a luz do 403 — e uma carta de resposta ficou disponível.",
      true
    );
  }

  /* Flip front/back */
  function setFlip(id, flipped) {
    state.flipped[id] = flipped;
    const el = $(`#obj-${id}`);
    if (!el) return;
    el.dataset.flipped = String(flipped);
    const btn = el.querySelector('[data-action="flip"]');
    if (btn) {
      btn.setAttribute("aria-pressed", String(flipped));
      btn.textContent = flipped ? "Frente" : "Virar";
    }
    bringToFront(id);
    if (flipped) {
      setStatus(
        id === "photo"
          ? "Verso da foto: laboratório Foto Naval (16 jul 1976) e nota sobre o caixilho 14 cm mais recuado."
          : id === "blueprint"
            ? "Verso da planta: o corte prova que não existe poço técnico no 3º nem no 5º andar."
            : "Verso do bilhete: a chave 403 foi retirada da portaria em 12/07/76 sem nome."
      );
    }
  }

  /* Dragging on desktop + keyboard arrow nudge */
  document.querySelectorAll(".artifact").forEach((card) => {
    const id = card.dataset.obj;
    const handle = card.querySelector("[data-handle]");
    let drag = null;

    card.addEventListener("pointerdown", (e) => {
      if (e.target.closest("button:not(.drag-handle)")) return;
      bringToFront(id);
    });

    const startDrag = (e) => {
      if (window.matchMedia("(max-width: 780px)").matches) return;
      if (e.button !== 0 && e.pointerType === "mouse") return;
      if (e.target.closest("button:not(.drag-handle)")) return;
      bringToFront(id);
      drag = {
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        origX: state.offsets[id].x,
        origY: state.offsets[id].y,
      };
      card.classList.add("is-dragging");
      card.setPointerCapture(e.pointerId);
    };

    if (handle) {
      handle.addEventListener("pointerdown", startDrag);
      handle.addEventListener("keydown", (e) => {
        if (window.matchMedia("(max-width: 780px)").matches) return;
        const step = e.shiftKey ? 40 : 18;
        let moved = false;
        if (e.key === "ArrowLeft") { state.offsets[id].x -= step; moved = true; }
        if (e.key === "ArrowRight") { state.offsets[id].x += step; moved = true; }
        if (e.key === "ArrowUp") { state.offsets[id].y -= step; moved = true; }
        if (e.key === "ArrowDown") { state.offsets[id].y += step; moved = true; }
        if (e.key === "v" || e.key === "V") {
          setFlip(id, !state.flipped[id]);
          e.preventDefault();
          return;
        }
        if (e.key === "z" || e.key === "Z") {
          openInspect(id, handle);
          e.preventDefault();
          return;
        }
        if (moved) {
          e.preventDefault();
          bringToFront(id);
          applyTransform(id);
        }
      });
    }

    card.addEventListener("pointermove", (e) => {
      if (!drag || e.pointerId !== drag.pointerId) return;
      state.offsets[id].x = Math.round(drag.origX + (e.clientX - drag.startX));
      state.offsets[id].y = Math.round(drag.origY + (e.clientY - drag.startY));
      applyTransform(id);
    });

    const endDrag = () => {
      if (!drag) return;
      drag = null;
      card.classList.remove("is-dragging");
    };
    card.addEventListener("pointerup", endDrag);
    card.addEventListener("pointercancel", endDrag);
  });

  /* Toolbar flip & zoom buttons */
  document.querySelectorAll('[data-action="flip"]').forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.target;
      setFlip(id, !state.flipped[id]);
    });
  });

  document.querySelectorAll('[data-action="zoom"]').forEach((btn) => {
    btn.addEventListener("click", () => openInspect(btn.dataset.target, btn));
  });

  /* Mobile tabs (one object at a time) */
  document.querySelectorAll("[data-select-obj]").forEach((tab) => {
    tab.addEventListener("click", () => {
      const id = tab.dataset.selectObj;
      if (id === "letter") {
        openLetter(tab);
        return;
      }
      selectMobileTab(id);
    });
  });

  function selectMobileTab(id) {
    state.mobileActive = id;
    body.dataset.mobileActive = id;
    document.querySelectorAll("[data-select-obj]").forEach((t) => {
      t.setAttribute("aria-selected", String(t.dataset.selectObj === id));
    });
  }

  /* Accessible index drawer */
  toggleIndexBtn.addEventListener("click", () => {
    const open = indexDrawer.hidden;
    indexDrawer.hidden = !open;
    toggleIndexBtn.setAttribute("aria-expanded", String(open));
  });

  reorganizeBtn.addEventListener("click", () => {
    state.offsets.photo = { x: 0, y: 0, rot: -2.4 };
    state.offsets.blueprint = { x: 0, y: 0, rot: 0.9 };
    state.offsets.note = { x: 0, y: 0, rot: 3.1 };
    ["photo", "blueprint", "note"].forEach((id) => {
      applyTransform(id);
      setFlip(id, false);
    });
    $("#obj-photo").style.zIndex = "20";
    $("#obj-blueprint").style.zIndex = "22";
    $("#obj-note").style.zIndex = "24";
    setStatus("Mesa reorganizada nas posições iniciais.");
  });

  document.querySelectorAll("[data-index-action]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const action = btn.dataset.indexAction;
      const id = btn.dataset.target;
      if (window.matchMedia("(max-width: 780px)").matches) {
        selectMobileTab(id);
      }
      bringToFront(id);
      if (action === "focus") {
        indexDrawer.hidden = true;
        toggleIndexBtn.setAttribute("aria-expanded", "false");
        const handle = $(`[data-handle="${id}"]`);
        if (handle) handle.focus();
      } else if (action === "flip") {
        setFlip(id, !state.flipped[id]);
      } else if (action === "zoom") {
        openInspect(id, btn);
      }
    });
  });

  /* Inspect / Zoom modal */
  function renderInspectContent() {
    const id = state.inspectTarget;
    if (!id) return;
    const meta = ARTIFACT_META[id];
    const back = state.inspectBack;
    inspectTitle.textContent = meta.title;
    inspectInstruction.textContent = back ? "Verso da peça com anotações." : meta.instruction();
    inspectImg.src = back ? meta.backSrc() : meta.frontSrc();
    inspectImg.alt = back ? meta.backAlt() : meta.frontAlt();
    inspectFlipBtn.textContent = back ? "Ver frente" : "Ver verso";
    inspectFlipBtn.setAttribute("aria-pressed", String(back));

    inspectHotspots.innerHTML = "";
    if (!back && id === "photo") {
      buildHotspots(inspectHotspots, "facade");
    } else if (!back && id === "blueprint") {
      buildHotspots(inspectHotspots, "blueprint");
    }

    inspectCopy.innerHTML = "";
    const paragraphs = back ? meta.transcriptBack : meta.transcriptFront;
    for (const text of paragraphs) {
      const p = document.createElement("p");
      p.textContent = text;
      inspectCopy.appendChild(p);
    }
    inspectFeedback.textContent = statusLine.textContent;
  }

  function openInspect(id, opener) {
    state.inspectTarget = id;
    state.inspectBack = state.flipped[id];
    state.lastOpener = opener || null;
    renderInspectContent();
    if (!inspectDialog.open) inspectDialog.showModal();
    inspectCloseBtn.focus();
  }

  inspectFlipBtn.addEventListener("click", () => {
    state.inspectBack = !state.inspectBack;
    if (state.inspectTarget) {
      setFlip(state.inspectTarget, state.inspectBack);
    }
    renderInspectContent();
  });

  inspectCloseBtn.addEventListener("click", () => inspectDialog.close());

  inspectDialog.addEventListener("keydown", (e) => {
    if (e.key === "v" || e.key === "V") {
      state.inspectBack = !state.inspectBack;
      if (state.inspectTarget) setFlip(state.inspectTarget, state.inspectBack);
      renderInspectContent();
    }
  });

  inspectDialog.addEventListener("close", () => {
    if (state.lastOpener && typeof state.lastOpener.focus === "function") {
      state.lastOpener.focus();
    }
  });

  /* Reply letter & local-only invitation form */
  function openLetter(opener) {
    state.lastOpener = opener || null;
    if (!letterDialog.open) letterDialog.showModal();
    letterCloseBtn.focus();
  }

  if (replySealBtn) replySealBtn.addEventListener("click", () => openLetter(replySealBtn));
  openReplyIndexBtn.addEventListener("click", () => openLetter(openReplyIndexBtn));
  letterCloseBtn.addEventListener("click", () => letterDialog.close());
  letterDialog.addEventListener("close", () => {
    if (state.lastOpener && typeof state.lastOpener.focus === "function") {
      state.lastOpener.focus();
    }
  });

  function clearFieldError(input, errEl) {
    input.removeAttribute("aria-invalid");
    errEl.textContent = "";
    errEl.hidden = true;
  }

  function showFieldError(input, errEl, message) {
    input.setAttribute("aria-invalid", "true");
    errEl.textContent = message;
    errEl.hidden = false;
  }

  inviteForm.addEventListener("submit", (e) => {
    e.preventDefault();
    clearFieldError(subName, errName);
    clearFieldError(subEmail, errEmail);

    const nameVal = subName.value.trim();
    const emailVal = subEmail.value.trim();
    let firstInvalid = null;

    if (nameVal.length < 2) {
      showFieldError(subName, errName, "Informe um nome com ao menos 2 letras para o envelope.");
      firstInvalid = firstInvalid || subName;
    }
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(emailVal)) {
      showFieldError(subEmail, errEmail, "Informe um endereço de e-mail válido para a simulação.");
      firstInvalid = firstInvalid || subEmail;
    }

    if (firstInvalid) {
      firstInvalid.focus();
      return;
    }

    const planRadio = inviteForm.querySelector('input[name="plan"]:checked');
    const planLabel =
      planRadio && planRadio.value === "trimestral"
        ? "Trimestral — R$ 132,00 / trimestre (valor de exemplo)"
        : "Mensal — R$ 49,00 / mês (valor de exemplo)";

    receiptSummary.textContent = `Envelope fictício endereçado a ${nameVal} (${emailVal}) · modalidade ${planLabel}. Protocolo local: 403-SANTOS-76.`;
    inviteForm.hidden = true;
    stubReceipt.hidden = false;
    receiptResetBtn.focus();
    setStatus("Reserva de exemplo registrada localmente (nenhum dado enviado).");
  });

  receiptResetBtn.addEventListener("click", () => {
    stubReceipt.hidden = true;
    inviteForm.hidden = false;
    subName.focus();
  });

  /* Resize listener clears inline desk transforms on mobile breakpoint */
  window.addEventListener("resize", () => {
    ["photo", "blueprint", "note"].forEach(applyTransform);
  });

  /* Initialize hotspots on the desk cards */
  const tableFacadeHs = document.querySelector('[data-hotspots="facade-table"]');
  const tableBlueprintHs = document.querySelector('[data-hotspots="blueprint-table"]');
  if (tableFacadeHs) buildHotspots(tableFacadeHs, "facade");
  if (tableBlueprintHs) buildHotspots(tableBlueprintHs, "blueprint");
  updateCounter();
})();
