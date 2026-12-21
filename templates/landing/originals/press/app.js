(() => {
  "use strict";

  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const spreadPanel = document.getElementById("spread-panel");
  const tabs = Array.from(document.querySelectorAll(".page-tab"));
  const spreads = Array.from(document.querySelectorAll(".spread-view"));
  const prevBtn = document.getElementById("prev-page");
  const nextBtn = document.getElementById("next-page");
  const statusEl = document.getElementById("spread-status");

  const pageLabels = [
    "Pág. 18 — Fronteira",
    "Pág. 19 — Consulta",
    "Pág. 20 — Prova e fila",
  ];

  // Mirror recto marginal notes cleanly into verso on mobile (<=959px) for spread 0 and 1
  // so every numbered inline note marker (1..6) remains immediately readable in single-page mode!
  function ensureMobileNotes() {
    const pairs = [
      { spread: 0, targetSelector: "#p18-heading", sourceSelector: '[data-spread="0"] .page-recto .marginal-notes' },
      { spread: 1, targetSelector: "#p19b-heading", sourceSelector: '[data-spread="1"] .page-recto .marginal-notes' },
    ];
    for (const pair of pairs) {
      const verso = document.querySelector(`[data-spread="${pair.spread}"] .page-verso`);
      const source = document.querySelector(pair.sourceSelector);
      if (!verso || !source || verso.querySelector(".mobile-notes-slot")) continue;
      const clone = source.cloneNode(true);
      clone.classList.add("mobile-notes-slot");
      const footer = verso.querySelector(".page-footer");
      verso.insertBefore(clone, footer);
    }
  }
  ensureMobileNotes();

  let currentPage = 0;

  function clearNoteHighlights() {
    document.querySelectorAll(".note-ref.is-active").forEach((el) => el.classList.remove("is-active"));
    document.querySelectorAll(".marginal-item.is-active").forEach((el) => el.classList.remove("is-active"));
    document.querySelectorAll(".diag-node.is-highlighted, .m-step.is-highlighted").forEach((el) => el.classList.remove("is-highlighted"));
  }

  function highlightNote(noteId) {
    clearNoteHighlights();
    const activeSpread = spreads[currentPage];
    if (!activeSpread) return;

    activeSpread.querySelectorAll(`.note-ref[data-note="${noteId}"]`).forEach((btn) => {
      btn.classList.add("is-active");
    });

    const items = activeSpread.querySelectorAll(`.marginal-item[data-note-item="${noteId}"]`);
    items.forEach((item) => item.classList.add("is-active"));

    activeSpread.querySelectorAll(`.diag-node[data-node="${noteId}"], .m-step[data-node="${noteId}"]`).forEach((node) => {
      node.classList.add("is-highlighted");
    });

    // On mobile, scroll the visible cloned marginal note smoothly into view if off-screen
    if (window.innerWidth < 960 && items.length) {
      const visibleItem = Array.from(items).find((el) => el.offsetParent !== null);
      if (visibleItem) {
        visibleItem.scrollIntoView({ behavior: reducedMotion ? "auto" : "smooth", block: "nearest" });
      }
    }
  }

  function setPage(index, moveFocus = false) {
    const next = Math.max(0, Math.min(spreads.length - 1, index));
    currentPage = next;
    clearNoteHighlights();

    spreads.forEach((spread, idx) => {
      const active = idx === next;
      spread.hidden = !active;
    });

    tabs.forEach((tab, idx) => {
      const active = idx === next;
      tab.setAttribute("aria-selected", active ? "true" : "false");
      tab.setAttribute("tabindex", active ? "0" : "-1");
      if (active && moveFocus) tab.focus();
    });

    if (spreadPanel && tabs[next]) {
      spreadPanel.setAttribute("aria-labelledby", tabs[next].id);
      spreadPanel.setAttribute("data-active-page", String(next));
    }

    if (prevBtn) prevBtn.disabled = next === 0;
    if (nextBtn) nextBtn.disabled = next === spreads.length - 1;
    if (statusEl) {
      statusEl.textContent = `${pageLabels[next]} (${next + 1}/3)`;
    }
  }

  tabs.forEach((tab, idx) => {
    tab.addEventListener("click", () => setPage(idx));
    tab.addEventListener("keydown", (event) => {
      let target = null;
      if (event.key === "ArrowRight") target = (idx + 1) % tabs.length;
      else if (event.key === "ArrowLeft") target = (idx - 1 + tabs.length) % tabs.length;
      else if (event.key === "Home") target = 0;
      else if (event.key === "End") target = tabs.length - 1;
      if (target !== null) {
        event.preventDefault();
        setPage(target, true);
      }
    });
  });

  if (prevBtn) {
    prevBtn.addEventListener("click", () => setPage(currentPage - 1));
  }
  if (nextBtn) {
    nextBtn.addEventListener("click", () => setPage(currentPage + 1));
  }

  // Event delegation for inline superscript marginal note triggers inside any spread
  if (spreadPanel) {
    spreadPanel.addEventListener("click", (event) => {
      const btn = event.target.closest(".note-ref[data-note]");
      if (!btn) return;
      const noteId = btn.getAttribute("data-note");
      if (btn.classList.contains("is-active")) {
        clearNoteHighlights();
      } else {
        highlightNote(noteId);
      }
    });
  }

  // Gentle scroll-opening choreography for the open book spread
  if (spreadPanel && !reducedMotion && "IntersectionObserver" in window) {
    spreadPanel.classList.add("is-pre-open");
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            spreadPanel.classList.remove("is-pre-open");
            observer.disconnect();
            break;
          }
        }
      },
      { threshold: 0.14 }
    );
    observer.observe(spreadPanel);
  }

  // Initialize status label cleanly
  setPage(0);

  // =========================================================================
  // Accessible local simulated checkout dialog (zero network requests!)
  // =========================================================================
  const dialog = document.getElementById("checkout-dialog");
  const openButtons = Array.from(document.querySelectorAll("[data-open-checkout]"));
  const closeButtons = Array.from(document.querySelectorAll("[data-close-checkout]"));
  const resetBtn = document.querySelector("[data-reset-checkout]");
  const form = document.getElementById("demo-checkout-form");
  const emailInput = document.getElementById("demo-email");
  const emailError = document.getElementById("email-error");
  const receipt = document.getElementById("demo-receipt");
  const receiptSummary = document.getElementById("receipt-summary");

  let lastTrigger = null;

  function resetFormState() {
    if (form) form.hidden = false;
    if (receipt) receipt.hidden = true;
    if (emailInput) {
      emailInput.removeAttribute("aria-invalid");
      emailInput.value = "";
    }
    if (emailError) {
      emailError.hidden = true;
      emailError.textContent = "";
    }
  }

  function openDialog(trigger) {
    if (!dialog || typeof dialog.showModal !== "function") return;
    lastTrigger = trigger;
    resetFormState();
    dialog.showModal();
    const firstRadio = dialog.querySelector('input[type="radio"]:checked');
    if (firstRadio) firstRadio.focus();
  }

  function closeDialog() {
    if (dialog && dialog.open) dialog.close();
  }

  openButtons.forEach((btn) => {
    btn.addEventListener("click", () => openDialog(btn));
  });

  closeButtons.forEach((btn) => {
    btn.addEventListener("click", () => closeDialog());
  });

  if (dialog) {
    dialog.addEventListener("close", () => {
      if (lastTrigger && typeof lastTrigger.focus === "function") {
        lastTrigger.focus();
      }
    });
    // Allow clicking outside the dialog sheet backdrop to close cleanly
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) closeDialog();
    });
  }

  if (resetBtn) {
    resetBtn.addEventListener("click", () => {
      resetFormState();
      if (emailInput) emailInput.focus();
    });
  }

  if (form && emailInput && emailError && receipt && receiptSummary) {
    const submitBtn = form.querySelector("[data-demo-js-submit]");
    if (submitBtn) submitBtn.disabled = false;
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const rawEmail = emailInput.value.trim();
      const looksValid = rawEmail.length >= 5 && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(rawEmail);

      if (!looksValid) {
        emailInput.setAttribute("aria-invalid", "true");
        emailError.textContent = "Informe um endereço de e-mail válido (por exemplo, nome@dominio.com.br) para exibir o comprovante fictício.";
        emailError.hidden = false;
        emailInput.focus();
        return;
      }

      emailInput.removeAttribute("aria-invalid");
      emailError.hidden = true;
      emailError.textContent = "";

      const selectedFormat = form.querySelector('input[name="format"]:checked');
      const formatLabel = selectedFormat ? selectedFormat.value : "PDF + ePub";

      receiptSummary.textContent = `Reserva fictícia registrada para ${rawEmail} no formato ${formatLabel} — valor de exemplo R$ 49.`;
      form.hidden = true;
      receipt.hidden = false;
      if (resetBtn) resetBtn.focus();
    });
  }
})();
