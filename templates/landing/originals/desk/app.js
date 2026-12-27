/* Recorte — Mesa de montagem
   Vanilla ES script · zero external deps · zero inline JS */
(() => {
  "use strict";

  const SCENES = {
    hierarquia: {
      index: "01",
      label: "HIERARQUIA",
      tcStartSec: 0,
      tabId: "tab-hierarquia",
      kicker: "Nota de revisão · 01/03",
      heading: "Uma promessa principal e um único pedido.",
      summary:
        "Na abertura anterior, a faixa promocional e três selos em caixa alta disputam o olhar com “Safra”, enquanto dois botões fracos diluem a compra. A revisão tira o ruído e estabelece ordem de leitura clara.",
      before:
        "3 selos concorrentes, título comprimido e 2 botões de peso parecido.",
      after:
        "Título serifado dominante, preço em algarismos tabulares e 1 CTA escuro.",
      metric: "Escala título/corpo: 1,4× → 3,6× · CTAs primários: 2 → 1",
      criterion:
        "O visitante identifica produto, preço e próxima ação em menos de 5 segundos.",
      filename: "skills/recorte-hierarquia/SKILL.md",
      cliSlug: "recorte-hierarquia",
      code: `---
name: recorte-hierarquia
description: Revisa dobra, escala tipográfica e CTAs.
---

# Checklist de hierarquia

1. Um título dominante por dobra (≥ 2,5× o corpo).
2. No máximo uma ação primária acima da dobra.
3. Remova selos e faixas sem impacto na decisão.
4. Use algarismos tabulares (tnum) em preço e régua.
5. Teste de 5s: produto, valor e próximo passo.`,
    },
    contraste: {
      index: "02",
      label: "CONTRASTE",
      tcStartSec: 10,
      tabId: "tab-contraste",
      kicker: "Nota de revisão · 02/03",
      heading: "Legível no fundo real, não na paleta isolada.",
      summary:
        "Cores suaves sobre creme e coral derrubam a leitura de título, descrição e botão para perto de 1,8:1. A revisão ancora o texto em tinta profunda, preserva o calor da cena e confirma cada estado com texto além da cor.",
      before:
        "Texto bege sobre creme (~1,7–1,8:1) e rótulo claro sobre coral suave (~1,9:1).",
      after:
        "Tinta escura sobre creme (≥ 14:1) e texto claro sobre terracota fechado (≥ 7:1).",
      metric: "Botão principal: 1,9:1 → 7,2:1 · Título: 1,8:1 → 14,9:1",
      criterion:
        "WCAG 1.4.3 / 1.4.11: 4,5:1 para corpo, 3:1 para texto grande e controles.",
      filename: "skills/recorte-contraste/SKILL.md",
      cliSlug: "recorte-contraste",
      code: `---
name: recorte-contraste
description: Mede contraste no fundo pintado real.
---

# Checklist de contraste

1. Meça a razão contra o pixel de fundo real.
2. Corpo ≥ 4,5:1; display e bordas ≥ 3:1 (WCAG).
3. Nunca use só cor: some texto, ícone ou forma.
4. Prefira scrim direcional em vez de escurecer foto.
5. Foco visível com anel ≥ 2 px e contraste ≥ 3:1.`,
    },
    espaco: {
      index: "03",
      label: "ESPAÇO",
      tcStartSec: 20,
      tabId: "tab-espaco",
      kicker: "Nota de revisão · 03/03",
      heading: "Respiro separa o que é grupo do que é item.",
      summary:
        "Quando margem, subtítulo, preço e botão ficam espremidos, tudo parece uma única frase urgente. Aplicar ritmo de 8 px e razão mínima de 2× entre grupos devolve calma editorial e área de toque confortável.",
      before:
        "Margem mínima na borda, título colado na legenda e CTA apertado.",
      after:
        "Margens generosas, respiro antes do bloco de preço e botão amplo.",
      metric: "Razão entre grupos/itens: 1,1× → 2,4× · alvo de toque ≥ 44 px",
      criterion:
        "Espaço externo entre blocos ≥ 2× o espaço interno, sem colisão em 375 px.",
      filename: "skills/recorte-espaco/SKILL.md",
      cliSlug: "recorte-espaco",
      code: `---
name: recorte-espaco
description: Revisa margens, proximidade e alvos.
---

# Checklist de espaço

1. Use escala de 4 px / 8 px; sem valores soltos.
2. Espaço entre grupos ≥ 2× o espaço interno.
3. Proteja a foto: texto não invade o assunto.
4. Alvos de toque ≥ 44 px (mobile) e ≥ 40 px.
5. Confira 375 px e 1280 px sem overflow horizontal.`,
    },
  };

  const SCENE_ORDER = ["hierarquia", "contraste", "espaco"];

  const MANIFEST_TEXT = `# Pack Recorte — Manifesto demonstrativo (sem rede)
skills/
  recorte-hierarquia/SKILL.md  # dobra e CTA único
  recorte-contraste/SKILL.md   # WCAG no fundo real
  recorte-espaco/SKILL.md      # 8 px e alvos 44 px

# Protótipo local standalone em pt-BR
# Nenhuma cobrança ou instalação remota ocorreu.`;

  const frame = document.getElementById("desk-frame");
  const stage = document.getElementById("compare-stage");
  const rangeInput = document.getElementById("compare-range");
  const railSceneLabel = document.getElementById("rail-scene-label");
  const railTc = document.getElementById("rail-tc");
  const railSplit = document.getElementById("rail-split");
  const sceneCounter = document.getElementById("scene-counter");
  const reviewPanel = document.getElementById("nota-painel");
  const reviewKicker = document.getElementById("review-kicker");
  const reviewHeading = document.getElementById("review-heading");
  const reviewSummary = document.getElementById("review-summary");
  const ledgerBefore = document.getElementById("ledger-before");
  const ledgerAfter = document.getElementById("ledger-after");
  const ledgerMetric = document.getElementById("ledger-metric");
  const ledgerCriterion = document.getElementById("ledger-criterion");
  const skillFilename = document.getElementById("skill-filename");
  const skillCodeText = document.getElementById("skill-code-text");
  const copySkillBtn = document.getElementById("copy-skill-btn");
  const copySkillLabel = document.getElementById("copy-skill-label");
  const installSimBtn = document.getElementById("install-sim-btn");
  const simConsole = document.getElementById("sim-console");
  const simConsoleTitle = document.getElementById("sim-console-title");
  const simConsoleBody = document.getElementById("sim-console-body");
  const simClearBtn = document.getElementById("sim-clear-btn");
  const liveStatus = document.getElementById("live-status");

  const packSimBtn = document.getElementById("pack-sim-btn");
  const packDialog = document.getElementById("pack-dialog");
  const packDialogClose = document.getElementById("pack-dialog-close");
  const packDialogDone = document.getElementById("pack-dialog-done");
  const packManifestText = document.querySelector("#pack-manifest-text code");
  const copyManifestBtn = document.getElementById("copy-manifest-btn");
  const copyManifestLabel = document.getElementById("copy-manifest-label");

  const tabButtons = Array.from(document.querySelectorAll("[data-scene-btn]"));
  const jumpButtons = Array.from(document.querySelectorAll("[data-scene-jump]"));
  const jumpMesaButtons = Array.from(document.querySelectorAll("[data-jump-mesa]"));

  const reducedMotionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");

  let currentScene = "hierarquia";
  let currentSplit = 26;
  let copyTimer = 0;
  let manifestCopyTimer = 0;
  let simTimer = 0;
  let lastTriggerEl = null;

  function announce(message) {
    if (!liveStatus) return;
    liveStatus.textContent = "";
    window.requestAnimationFrame(() => {
      liveStatus.textContent = message;
    });
  }

  function formatTimecode(totalSeconds) {
    const clamped = Math.max(0, Math.min(30, totalSeconds));
    const secs = Math.floor(clamped);
    const frames = Math.round((clamped - secs) * 24) % 24;
    return `TC 00:${String(secs).padStart(2, "0")}:${String(frames).padStart(2, "0")}`;
  }

  function setSplit(value) {
    const next = Math.max(0, Math.min(100, Math.round(Number(value))));
    currentSplit = next;
    stage.style.setProperty("--split", `${next}%`);
    rangeInput.value = String(next);
    railSplit.textContent = `CORTE ${next}%`;

    const scene = SCENES[currentScene];
    const tcSec = scene.tcStartSec + (next / 100) * 10;
    railTc.textContent = formatTimecode(tcSec);
    rangeInput.setAttribute(
      "aria-valuetext",
      `${next}% antes, ${100 - next}% depois — cena ${scene.label.toLowerCase()}`
    );
  }

  function selectScene(sceneKey, options = {}) {
    const scene = SCENES[sceneKey];
    if (!scene) return;
    currentScene = sceneKey;

    frame.setAttribute("data-scene", sceneKey);
    sceneCounter.textContent = `${scene.index}/03`;
    railSceneLabel.textContent = scene.label;
    reviewPanel.setAttribute("aria-labelledby", scene.tabId);

    reviewKicker.textContent = scene.kicker;
    reviewHeading.textContent = scene.heading;
    reviewSummary.textContent = scene.summary;
    ledgerBefore.textContent = scene.before;
    ledgerAfter.textContent = scene.after;
    ledgerMetric.textContent = scene.metric;
    ledgerCriterion.textContent = scene.criterion;
    skillFilename.textContent = scene.filename;
    skillCodeText.textContent = scene.code;

    tabButtons.forEach((btn) => {
      const active = btn.dataset.sceneBtn === sceneKey;
      btn.setAttribute("aria-selected", active ? "true" : "false");
      btn.tabIndex = active ? 0 : -1;
      if (active && options.focusTab) {
        btn.focus();
      }
    });

    jumpButtons.forEach((btn) => {
      const active = btn.dataset.sceneJump === sceneKey;
      btn.classList.toggle("is-active", active);
      btn.setAttribute("aria-pressed", active ? "true" : "false");
    });

    setSplit(currentSplit);

    // Hide stale console when switching scenes
    if (!simConsole.hidden && options.clearSim !== false) {
      clearSimulation();
    }

    if (options.announce !== false) {
      announce(`Cena ${scene.index} de 3 selecionada: ${scene.label.toLowerCase()}.`);
    }
  }

  function clearSimulation() {
    window.clearTimeout(simTimer);
    simConsole.hidden = true;
    simConsoleBody.textContent = "";
    installSimBtn.disabled = false;
    installSimBtn.removeAttribute("aria-busy");
  }

  async function copyTextSafe(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch {
        // Fallback below handles denied permissions or non-secure local origins
      }
    }
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.left = "-9999px";
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      ok = false;
    }
    document.body.removeChild(ta);
    return ok;
  }

  function updateSplitFromClientX(clientX) {
    const rect = stage.getBoundingClientRect();
    if (!rect.width) return;
    const pct = ((clientX - rect.left) / rect.width) * 100;
    setSplit(pct);
  }

  // Range input handles keyboard (ArrowLeft/Right, Home/End, PageUp/Down) & assistive tech
  rangeInput.addEventListener("input", () => {
    setSplit(rangeInput.value);
  });

  rangeInput.addEventListener("keydown", (event) => {
    if (!event.shiftKey) return;
    if (event.key === "ArrowLeft" || event.key === "ArrowDown") {
      event.preventDefault();
      setSplit(currentSplit - 10);
    } else if (event.key === "ArrowRight" || event.key === "ArrowUp") {
      event.preventDefault();
      setSplit(currentSplit + 10);
    }
  });

  // Smooth horizontal pointer & touch scrubbing while keeping vertical scroll natural on touch
  let dragState = null;

  stage.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 && event.pointerType === "mouse") return;
    const rect = stage.getBoundingClientRect();
    const handleX = rect.left + (currentSplit / 100) * rect.width;
    const nearHandle = Math.abs(event.clientX - handleX) <= 32;

    dragState = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      locked: event.pointerType === "mouse" || nearHandle,
      pointerType: event.pointerType,
    };

    if (dragState.locked) {
      stage.classList.add("is-dragging");
      try {
        stage.setPointerCapture(event.pointerId);
      } catch {
        // Ignore if element cannot capture
      }
      updateSplitFromClientX(event.clientX);
    }
  });

  stage.addEventListener("pointermove", (event) => {
    if (!dragState || event.pointerId !== dragState.pointerId) return;

    if (!dragState.locked) {
      const dx = Math.abs(event.clientX - dragState.startX);
      const dy = Math.abs(event.clientY - dragState.startY);
      if (dy > 8 && dy > dx) {
        dragState = null;
        return;
      }
      if (dx > 6 && dx >= dy) {
        dragState.locked = true;
        stage.classList.add("is-dragging");
        try {
          stage.setPointerCapture(event.pointerId);
        } catch {
          // Ignore
        }
      } else {
        return;
      }
    }

    updateSplitFromClientX(event.clientX);
  });

  function endDrag(event) {
    if (!dragState || (event && event.pointerId !== dragState.pointerId)) return;
    if (dragState.pointerId != null) {
      try {
        stage.releasePointerCapture(dragState.pointerId);
      } catch {
        // Ignore
      }
    }
    dragState = null;
    stage.classList.remove("is-dragging");
  }

  stage.addEventListener("pointerup", endDrag);
  stage.addEventListener("pointercancel", endDrag);

  // Timeline ruler tabs (click + roving tabindex arrow keys)
  tabButtons.forEach((btn, idx) => {
    btn.addEventListener("click", () => {
      selectScene(btn.dataset.sceneBtn);
    });

    btn.addEventListener("keydown", (event) => {
      let nextIdx = -1;
      if (event.key === "ArrowRight") nextIdx = (idx + 1) % SCENE_ORDER.length;
      if (event.key === "ArrowLeft")
        nextIdx = (idx - 1 + SCENE_ORDER.length) % SCENE_ORDER.length;
      if (event.key === "Home") nextIdx = 0;
      if (event.key === "End") nextIdx = SCENE_ORDER.length - 1;
      if (nextIdx !== -1) {
        event.preventDefault();
        selectScene(SCENE_ORDER[nextIdx], { focusTab: true });
      }
    });
  });

  // Secondary jump links in review note
  jumpButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      selectScene(btn.dataset.sceneJump);
    });
  });

  // "Ver cena" links inside the pack ledger
  jumpMesaButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      const targetScene = btn.dataset.jumpMesa;
      selectScene(targetScene);
      const mesa = document.getElementById("mesa");
      if (mesa) {
        mesa.scrollIntoView({
          behavior: reducedMotionQuery.matches ? "auto" : "smooth",
          block: "start",
        });
      }
    });
  });

  // Copy SKILL.md excerpt
  copySkillBtn.addEventListener("click", async () => {
    const scene = SCENES[currentScene];
    const ok = await copyTextSafe(scene.code);
    window.clearTimeout(copyTimer);
    copySkillLabel.textContent = ok ? "Trecho copiado ✓" : "Selecione para copiar";
    announce(
      ok
        ? `Trecho de ${scene.filename} copiado para a área de transferência.`
        : "Não foi possível copiar automaticamente; selecione o bloco de código."
    );
    copyTimer = window.setTimeout(() => {
      copySkillLabel.textContent = "Copiar trecho";
    }, 2400);
  });

  // Simulated local install (never touches network or filesystem)
  installSimBtn.addEventListener("click", () => {
    const scene = SCENES[currentScene];
    window.clearTimeout(simTimer);
    installSimBtn.disabled = true;
    installSimBtn.setAttribute("aria-busy", "true");
    simConsole.hidden = false;
    simConsoleTitle.textContent = "Executando simulação local…";
    simConsoleBody.textContent = `$ recorte add ${scene.cliSlug} --dry-run\nVerificando destino .agents/${scene.filename}…`;

    const finish = () => {
      installSimBtn.disabled = false;
      installSimBtn.removeAttribute("aria-busy");
      simConsoleTitle.textContent = "Simulação concluída · nada foi alterado";
      simConsoleBody.textContent = [
        `$ recorte add ${scene.cliSlug} --dry-run`,
        `[ok] destino previsto: .agents/${scene.filename}`,
        `[ok] conflitos encontrados: 0`,
        `[simulação] chamadas de rede: 0`,
        `[simulação] arquivos gravados no disco: 0`,
      ].join("\n");
      announce(`Simulação concluída para ${scene.cliSlug}. Nenhum arquivo foi alterado.`);
    };

    if (reducedMotionQuery.matches) {
      finish();
    } else {
      simTimer = window.setTimeout(finish, 320);
    }
  });

  simClearBtn.addEventListener("click", () => {
    clearSimulation();
    installSimBtn.focus();
    announce("Log de simulação limpo.");
  });

  // Single-pack simulated offer dialog
  if (packManifestText) {
    packManifestText.textContent = MANIFEST_TEXT;
  }

  function closePackDialog() {
    if (typeof packDialog.close === "function" && packDialog.open) {
      packDialog.close();
    } else {
      packDialog.removeAttribute("open");
    }
    if (lastTriggerEl && typeof lastTriggerEl.focus === "function") {
      lastTriggerEl.focus();
    }
  }

  packSimBtn.addEventListener("click", () => {
    lastTriggerEl = packSimBtn;
    if (typeof packDialog.showModal === "function") {
      packDialog.showModal();
    } else {
      packDialog.setAttribute("open", "");
    }
    packDialogClose.focus();
    announce("Janela de simulação do pack aberta. Nenhuma cobrança será feita.");
  });

  packDialogClose.addEventListener("click", closePackDialog);
  packDialogDone.addEventListener("click", closePackDialog);
  packDialog.addEventListener("cancel", (event) => {
    event.preventDefault();
    closePackDialog();
  });
  packDialog.addEventListener("click", (event) => {
    if (event.target === packDialog) {
      closePackDialog();
    }
  });

  copyManifestBtn.addEventListener("click", async () => {
    const ok = await copyTextSafe(MANIFEST_TEXT);
    window.clearTimeout(manifestCopyTimer);
    copyManifestLabel.textContent = ok
      ? "Manifesto copiado ✓"
      : "Selecione para copiar";
    announce(ok ? "Manifesto das três skills copiado." : "Selecione o texto manualmente.");
    manifestCopyTimer = window.setTimeout(() => {
      copyManifestLabel.textContent = "Copiar manifesto das 3 skills";
    }, 2400);
  });

  // Initial state hydration
  selectScene("hierarquia", { announce: false, clearSim: false });
  setSplit(26);
})();
