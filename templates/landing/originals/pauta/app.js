/**
 * PAUTA — estado interativo 100% local e em memória.
 * Zero rede, zero localStorage, zero HTML inline perigoso (sempre DOM seguro).
 * Um único show conecta hero, venda por lote, borderô da lista, portaria e canhoto destacável.
 */

import {
  LOTS,
  SHOW,
  SYNTHETIC_EXTRA_NAMES,
  createInitialDoorLog,
  createInitialGuests,
} from './data.js';

const brl = new Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' });

const state = {
  guests: createInitialGuests(),
  log: createInitialDoorLog(),
  filter: 'all',
  query: '',
  expanded: false,
  duplicateBlocks: 0,
  nextExtraNameIdx: 0,
  nextLogSeq: 1,
  receiptSeq: 1,
  lastStamp: null, // { state: 'idle'|'ok'|'dup'|'error', badge, name, detail, meta }
};

function byId(id) {
  return document.getElementById(id);
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

function formatNow() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, '0');
  const mm = String(now.getMinutes()).padStart(2, '0');
  return `${hh}:${mm}`;
}

function normalize(str) {
  return String(str || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim()
    .toLowerCase();
}

function pautaFee(count) {
  return count > SHOW.freeLimit ? SHOW.paidEventPrice : 0;
}

function computeStats() {
  const issued = state.guests.length;
  const entered = state.guests.filter((g) => Boolean(g.checkedInAt)).length;
  const pending = issued - entered;
  const occPct = Math.round((entered / SHOW.capacity) * 100);
  const enteredOfIssuedPct = issued > 0 ? Math.round((entered / issued) * 100) : 0;
  const revenue = state.guests.reduce((sum, g) => sum + g.price, 0);
  const cortesiaCount = state.guests.filter((g) => g.lotId === 'cortesia').length;
  const fee = pautaFee(issued);
  return { issued, entered, pending, occPct, enteredOfIssuedPct, revenue, cortesiaCount, fee };
}

function findGuest(rawInput) {
  const raw = String(rawInput || '').trim();
  if (!raw) return null;
  const codeNorm = raw.toUpperCase();
  const byCode = state.guests.find((g) => g.code.toUpperCase() === codeNorm);
  if (byCode) return byCode;

  const q = normalize(raw);
  const exactName = state.guests.find((g) => normalize(g.name) === q);
  if (exactName) return exactName;

  if (q.length >= 3) {
    return state.guests.find((g) => normalize(g.name).includes(q) || normalize(g.code).includes(q)) || null;
  }
  return null;
}

function pushLog(kind, code, name, time, detail) {
  state.log.unshift({
    id: `log-${state.nextLogSeq++}`,
    kind,
    code,
    name,
    time,
    detail,
  });
  if (state.log.length > 6) {
    state.log.length = 6;
  }
}

/**
 * Núcleo de check-in usado pelo Hero, pelo ingresso físico, pela Lista e pela Portaria.
 * - Primeira entrada: marca hora/portaria, atualiza contagens na hora.
 * - Segunda entrada: acusa duplicidade, NÃO incrementa lotação, incrementa duplicidades barradas.
 */
function performCheckIn(rawInput, { focusError = false } = {}) {
  const errorEl = byId('checkin-error');
  const inputEl = byId('checkin-input');
  const trimmed = String(rawInput || '').trim();

  if (!trimmed) {
    inputEl.setAttribute('aria-invalid', 'true');
    errorEl.hidden = false;
    errorEl.textContent = 'Digite um código (ex.: PT-014) ou nome da lista antes de validar.';
    state.lastStamp = {
      state: 'error',
      badge: '× Campo vazio',
      name: 'Nenhum ingresso informado',
      detail: 'Informe o código no formato PT-014 ou use os atalhos de demonstração ao lado.',
      meta: `${SHOW.gate} · ${SHOW.venue}`,
    };
    renderAll();
    if (focusError) inputEl.focus();
    return { ok: false, reason: 'empty' };
  }

  const guest = findGuest(trimmed);
  if (!guest) {
    inputEl.setAttribute('aria-invalid', 'true');
    errorEl.hidden = false;
    errorEl.textContent = `Código "${trimmed}" não encontrado nesta lista. Confira o código (ex.: PT-014) ou busque pelo nome.`;
    state.lastStamp = {
      state: 'error',
      badge: '× Não encontrado',
      name: `"${trimmed}" não consta no borderô`,
      detail: 'Nada foi somado à lotação. Verifique a digitação ou teste PT-014 (pendente) ou PT-007 (já entrou).',
      meta: `${SHOW.gate} · ${formatNow()}`,
    };
    renderAll();
    if (focusError) inputEl.focus();
    return { ok: false, reason: 'not_found' };
  }

  inputEl.removeAttribute('aria-invalid');
  errorEl.hidden = true;
  errorEl.textContent = '';

  const nowStr = formatNow();

  if (guest.checkedInAt) {
    guest.duplicateAttempts += 1;
    state.duplicateBlocks += 1;
    pushLog(
      'dup',
      guest.code,
      guest.name,
      nowStr,
      `Duplicado barrado · já entrou às ${guest.checkedInAt}`,
    );
    state.lastStamp = {
      state: 'dup',
      badge: '! Duplicado · já entrou',
      name: `${guest.name} (${guest.code})`,
      detail: `Primeira entrada registrada às ${guest.checkedInAt} na ${guest.gate}. Nenhuma nova entrada foi somada à lotação.`,
      meta: `Tentativa ${guest.duplicateAttempts + 1} · ${guest.seat} · ${nowStr}`,
    };
    renderAll();
    return { ok: false, reason: 'duplicate', guest };
  }

  guest.checkedInAt = nowStr;
  guest.gate = SHOW.gate;
  pushLog('ok', guest.code, guest.name, nowStr, `Entrada confirmada · ${guest.seat}`);
  state.lastStamp = {
    state: 'ok',
    badge: '✓ Entrada confirmada',
    name: `${guest.name} (${guest.code})`,
    detail: `Assento ${guest.seat} · ${guest.lotLabel}. Lotação atualizada na mesma tela.`,
    meta: `${SHOW.gate} · ${nowStr}`,
  };
  renderAll();
  return { ok: true, reason: 'checked_in', guest };
}

function renderHero(stats) {
  byId('hero-issued').textContent = String(stats.issued);
  byId('hero-entered').textContent = String(stats.entered);
  byId('hero-pending').textContent = String(stats.pending);
  byId('hero-occ').textContent = String(stats.occPct);

  const feeBadge = byId('hero-fee-badge');
  if (stats.fee === 0) {
    feeBadge.textContent = `R$ 0 · ${stats.issued}/50 grátis`;
    feeBadge.classList.remove('is-paid');
  } else {
    feeBadge.textContent = `R$ 49 · evento (${stats.issued})`;
    feeBadge.classList.add('is-paid');
  }

  const prog = byId('hero-progress');
  prog.max = Math.max(stats.issued, 1);
  prog.value = stats.entered;
  prog.textContent = `${stats.enteredOfIssuedPct}%`;
  byId('hero-progress-label').textContent = `${stats.entered} de ${stats.issued} emitidos`;

  const dupPill = byId('hero-dup-pill');
  dupPill.textContent = stats.dupText;
  dupPill.classList.toggle('has-dup', state.duplicateBlocks > 0);

  // Featured hero quick list: PT-014 (Marina), PT-007 (Heitor), PT-027 (Daniela)
  const featuredCodes = ['PT-014', 'PT-007', 'PT-027'];
  const quickList = byId('hero-quick-list');
  quickList.replaceChildren();

  featuredCodes.forEach((code) => {
    const g = state.guests.find((item) => item.code === code);
    if (!g) return;
    const li = el('li', 'quick-row');

    const main = el('div', 'quick-row__main');
    main.appendChild(el('span', 'quick-row__name', g.name));
    main.appendChild(el('span', 'quick-row__code', `${g.code} · ${g.lotLabel}`));

    const badge = el(
      'span',
      `status-tag ${
        g.duplicateAttempts > 0
          ? 'status-tag--dup'
          : g.checkedInAt
            ? 'status-tag--ok'
            : 'status-tag--pending'
      }`,
      g.duplicateAttempts > 0
        ? `! Dup. (${g.checkedInAt})`
        : g.checkedInAt
          ? `✓ ${g.checkedInAt}`
          : '• Aguardando',
    );

    const btn = el(
      'button',
      `mini-btn ${g.checkedInAt ? 'mini-btn--alt' : ''}`,
      g.checkedInAt ? 'Testar dup.' : 'Check-in',
    );
    btn.type = 'button';
    btn.setAttribute(
      'aria-label',
      g.checkedInAt
        ? `Testar dup. de ${g.name} (${g.code})`
        : `Check-in de ${g.name} (${g.code})`,
    );
    btn.addEventListener('click', () => {
      byId('checkin-input').value = g.code;
      performCheckIn(g.code);
    });

    li.append(main, badge, btn);
    quickList.appendChild(li);
  });

  // Physical overlapping ticket (PT-014) stamp & stub button
  const marina = state.guests.find((g) => g.code === SHOW.featuredCode);
  const stampEl = byId('hero-ticket-stamp');
  const stubBtn = byId('hero-ticket-btn');
  if (marina) {
    if (marina.duplicateAttempts > 0) {
      stampEl.hidden = false;
      stampEl.classList.add('is-dup');
      stampEl.textContent = `! DUP. BARRADA`;
      stubBtn.textContent = 'Testar dup.';
    } else if (marina.checkedInAt) {
      stampEl.hidden = false;
      stampEl.classList.remove('is-dup');
      stampEl.textContent = `✓ ENTROU ${marina.checkedInAt}`;
      stubBtn.textContent = 'Testar dup.';
    } else {
      stampEl.hidden = true;
      stampEl.classList.remove('is-dup');
      stubBtn.textContent = 'Validar PT-014';
    }
  }
}

function renderSales(stats) {
  byId('sale-total-revenue').textContent = brl.format(stats.revenue);
  byId('lots-total-count').textContent = `${stats.issued} / ${SHOW.capacity}`;
  byId('lots-total-rev').textContent = brl.format(stats.revenue);

  const tbody = byId('lots-tbody');
  tbody.replaceChildren();

  LOTS.forEach((lot) => {
    const count = state.guests.filter((g) => g.lotId === lot.id).length;
    const subtotal = count * lot.price;
    const tr = el('tr');
    tr.appendChild(el('th', null, lot.label)).setAttribute('scope', 'row');
    tr.appendChild(el('td', 'num', lot.price === 0 ? 'R$ 0,00' : brl.format(lot.price)));
    tr.appendChild(el('td', 'num', `${count} / ${lot.allocation}`));
    tr.appendChild(el('td', 'num', brl.format(subtotal)));
    tbody.appendChild(tr);
  });

  const tierStatus = byId('tier-meter-status');
  const tierHint = byId('tier-meter-hint');
  const tierProg = byId('tier-progress');
  tierProg.max = SHOW.freeLimit;
  tierProg.value = Math.min(stats.issued, SHOW.freeLimit);

  if (stats.fee === 0) {
    const remaining = SHOW.freeLimit - stats.issued;
    tierStatus.textContent = `R$ 0 · ${stats.issued}/${SHOW.freeLimit} no grátis`;
    tierStatus.classList.remove('is-paid');
    tierProg.classList.remove('meter--paid');
    tierProg.classList.add('meter--blue');
    tierHint.textContent =
      remaining === 0
        ? 'Limite gratuito atingido (50/50). O próximo ingresso muda a taxa única simulada para R$ 49 por evento.'
        : `Restam ${remaining} ${remaining === 1 ? 'ingresso' : 'ingressos'} no plano grátis. Ao emitir o 51º, a taxa única simulada muda para R$ 49 por evento.`;
  } else {
    tierStatus.textContent = `R$ 49 / evento · ${stats.issued} emitidos`;
    tierStatus.classList.add('is-paid');
    tierProg.classList.remove('meter--blue');
    tierProg.classList.add('meter--paid');
    tierHint.textContent = `Você passou de 50 convidados na simulação (${stats.issued} emitidos). A taxa única simulada do evento virou R$ 49 — sem cobrança real.`;
  }
}

function getFilteredGuests() {
  const q = normalize(state.query);
  const list = state.guests.filter((g) => {
    if (state.filter === 'pending' && g.checkedInAt) return false;
    if (state.filter === 'entered' && !g.checkedInAt) return false;
    if (state.filter === 'cortesia' && g.lotId !== 'cortesia') return false;
    if (!q) return true;
    return (
      normalize(g.code).includes(q) ||
      normalize(g.name).includes(q) ||
      normalize(g.seat).includes(q) ||
      normalize(g.lotLabel).includes(q)
    );
  });

  // Prioriza registros novos, PT-014 e PT-007 para descoberta imediata na visão resumida
  const priority = (g) => {
    if (g.isNewSale) return 0;
    if (g.code === SHOW.featuredCode) return 1;
    if (g.code === 'PT-007') return 2;
    if (!g.checkedInAt) return 3;
    return 4;
  };
  return list.slice().sort((a, b) => priority(a) - priority(b) || a.code.localeCompare(b.code));
}

function renderList(stats) {
  byId('filter-count-all').textContent = `(${stats.issued})`;
  byId('filter-count-pending').textContent = `(${stats.pending})`;
  byId('filter-count-entered').textContent = `(${stats.entered})`;
  byId('filter-count-cortesia').textContent = `(${stats.cortesiaCount})`;

  document.querySelectorAll('.filter-btn').forEach((btn) => {
    btn.setAttribute('aria-pressed', String(btn.dataset.filter === state.filter));
  });

  const filtered = getFilteredGuests();
  const limit = state.expanded ? filtered.length : 10;
  const visible = filtered.slice(0, limit);

  const tbody = byId('guest-tbody');
  tbody.replaceChildren();

  visible.forEach((g) => {
    const tr = el('tr', g.code === SHOW.featuredCode || g.isNewSale ? 'is-featured' : '');

    const tdCode = el('td', 'mono-cell', g.code);
    tdCode.dataset.col = 'code';

    const tdName = el('td', null, g.name);
    tdName.dataset.col = 'name';

    const tdLot = el('td', null, g.lotLabel);
    tdLot.dataset.col = 'lot';

    const tdSeat = el('td', null, g.seat);
    tdSeat.dataset.col = 'seat';

    const tdStatus = el('td');
    tdStatus.dataset.col = 'status';
    const statusText =
      g.duplicateAttempts > 0
        ? `! Dup. (${g.checkedInAt})`
        : g.checkedInAt
          ? `✓ Na casa ${g.checkedInAt}`
          : '• Aguardando';
    const statusCls =
      g.duplicateAttempts > 0
        ? 'status-tag--dup'
        : g.checkedInAt
          ? 'status-tag--ok'
          : 'status-tag--pending';
    tdStatus.appendChild(el('span', `status-tag ${statusCls}`, statusText));

    const tdAction = el('td', 'num');
    tdAction.dataset.col = 'action';
    const btn = el(
      'button',
      `row-btn ${g.checkedInAt ? 'row-btn--dup' : ''}`,
      g.checkedInAt ? 'Testar dup.' : 'Check-in',
    );
    btn.type = 'button';
    btn.setAttribute(
      'aria-label',
      g.checkedInAt
        ? `Testar dup. de ${g.name} (${g.code})`
        : `Check-in de ${g.name} (${g.code})`,
    );
    btn.addEventListener('click', () => {
      byId('checkin-input').value = g.code;
      performCheckIn(g.code);
    });
    tdAction.appendChild(btn);

    tr.append(tdCode, tdName, tdLot, tdSeat, tdStatus, tdAction);
    tbody.appendChild(tr);
  });

  const emptyEl = byId('guest-empty');
  emptyEl.hidden = filtered.length > 0;

  byId('guest-showing').textContent =
    filtered.length === 0
      ? '0 convidados exibidos'
      : `Mostrando ${visible.length} de ${filtered.length} convidados`;

  const expandBtn = byId('guest-expand-btn');
  if (filtered.length <= 10) {
    expandBtn.hidden = true;
  } else {
    expandBtn.hidden = false;
    expandBtn.setAttribute('aria-expanded', String(state.expanded));
    expandBtn.textContent = state.expanded
      ? 'Mostrar resumo (10)'
      : `Ver lista completa (${filtered.length})`;
  }
}

function renderDoor(stats) {
  byId('door-entered').textContent = String(stats.entered);
  byId('door-pending').textContent = String(stats.pending);
  byId('door-occ').textContent = String(stats.occPct);
  byId('door-dups').textContent = String(state.duplicateBlocks);

  const card = byId('stamp-card');
  const stamp = state.lastStamp || {
    state: 'idle',
    badge: 'Aguardando validação',
    name: 'Pronto para validar PT-014',
    detail:
      'Use o ingresso físico do topo, clique em um atalho ou digite um código da lista para ver o carimbo ao vivo.',
    meta: `${SHOW.gate} · Casa do Largo`,
  };
  card.dataset.state = stamp.state;
  byId('stamp-status').textContent = stamp.badge;
  byId('stamp-name').textContent = stamp.name;
  byId('stamp-detail').textContent = stamp.detail;
  byId('stamp-meta').textContent = stamp.meta;

  const logList = byId('door-log-list');
  logList.replaceChildren();
  state.log.forEach((entry) => {
    const li = el('li', `door-log__item door-log__item--${entry.kind}`);
    const prefix = entry.kind === 'dup' ? '!' : '✓';
    li.appendChild(el('span', null, `${prefix} ${entry.code} · ${entry.name} — ${entry.detail}`));
    li.appendChild(el('span', 'door-log__time', entry.time));
    logList.appendChild(li);
  });
}

function renderAll() {
  const base = computeStats();
  const stats = {
    ...base,
    dupText:
      state.duplicateBlocks === 1
        ? '1 duplicidade'
        : `${state.duplicateBlocks} duplicidades`,
  };
  renderHero(stats);
  renderSales(stats);
  renderList(stats);
  renderDoor(stats);
}

function updateEventPricePreview() {
  const rawCap = Number(byId('ev-cap').value);
  const preview = byId('ev-price-preview');
  if (!Number.isFinite(rawCap) || rawCap < 1) {
    preview.textContent = 'Informe a lotação estimada para ver a faixa de preço.';
    return;
  }
  const cap = Math.floor(rawCap);
  const fee = pautaFee(cap);
  preview.replaceChildren();
  preview.append(`Estimativa para ${cap} ${cap === 1 ? 'convidado' : 'convidados'}: `);
  preview.appendChild(
    el(
      'strong',
      null,
      fee === 0 ? 'R$ 0 (plano grátis até 50)' : 'R$ 49 (taxa única por evento)',
    ),
  );
}

function bindEvents() {
  // Ingresso físico do hero
  byId('hero-ticket-btn').addEventListener('click', () => {
    byId('checkin-input').value = SHOW.featuredCode;
    performCheckIn(SHOW.featuredCode);
    byId('entrada').scrollIntoView({ behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  });

  // Simular nova venda em memória
  byId('sale-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const lotId = byId('sale-lot').value;
    const lot = LOTS.find((l) => l.id === lotId);
    const fb = byId('sale-feedback');
    if (!lot) return;

    if (state.guests.length >= SHOW.capacity) {
      fb.className = 'sale-form__feedback is-warn';
      fb.textContent = `Lotação máxima da Casa do Largo (${SHOW.capacity} lugares) atingida nesta demo. Resete a demo para simular novamente.`;
      return;
    }

    const customBuyer = byId('sale-buyer').value.trim();
    const buyerName =
      customBuyer || SYNTHETIC_EXTRA_NAMES[state.nextExtraNameIdx++ % SYNTHETIC_EXTRA_NAMES.length];
    const nextNum = String(state.guests.length + 1).padStart(3, '0');
    const code = `PT-${nextNum}`;
    const lotCount = state.guests.filter((g) => g.lotId === lot.id).length + 1;

    state.guests.push({
      code,
      name: buyerName,
      lotId: lot.id,
      lotLabel: lot.short,
      price: lot.price,
      seat: `${lot.short} · Novo · ${String(lotCount).padStart(2, '0')}`,
      checkedInAt: null,
      gate: null,
      duplicateAttempts: 0,
      isNewSale: true,
    });

    byId('sale-buyer').value = '';
    fb.className = 'sale-form__feedback is-ok';
    const fee = pautaFee(state.guests.length);
    fb.textContent = `Emitido ${code} para ${buyerName} (${lot.short}). Total agora: ${state.guests.length}/${SHOW.capacity} · faixa Pauta ${fee === 0 ? 'R$ 0' : 'R$ 49'}.`;
    renderAll();
  });

  // Busca e filtros da lista
  byId('guest-search').addEventListener('input', (e) => {
    state.query = e.target.value;
    renderList({
      ...computeStats(),
    });
  });

  document.querySelectorAll('.filter-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.filter = btn.dataset.filter;
      renderList({
        ...computeStats(),
      });
    });
  });

  byId('guest-clear-btn').addEventListener('click', () => {
    state.query = '';
    state.filter = 'all';
    byId('guest-search').value = '';
    byId('guest-search').focus();
    renderList({
      ...computeStats(),
    });
  });

  byId('guest-expand-btn').addEventListener('click', () => {
    state.expanded = !state.expanded;
    renderList({
      ...computeStats(),
    });
  });

  // Validação de entrada na portaria
  byId('checkin-form').addEventListener('submit', (e) => {
    e.preventDefault();
    performCheckIn(byId('checkin-input').value, { focusError: true });
  });

  document.querySelectorAll('.chip').forEach((chip) => {
    chip.addEventListener('click', () => {
      const code = chip.dataset.sample;
      byId('checkin-input').value = code;
      performCheckIn(code);
    });
  });

  byId('reset-demo-btn').addEventListener('click', () => {
    state.guests = createInitialGuests();
    state.log = createInitialDoorLog();
    state.filter = 'all';
    state.query = '';
    state.expanded = false;
    state.duplicateBlocks = 0;
    state.nextExtraNameIdx = 0;
    state.lastStamp = null;
    byId('guest-search').value = '';
    byId('checkin-input').value = '';
    byId('checkin-input').removeAttribute('aria-invalid');
    byId('checkin-error').hidden = true;
    byId('checkin-error').textContent = '';
    const fb = byId('sale-feedback');
    fb.className = 'sale-form__feedback';
    fb.textContent = 'Demo restaurada para os 46 ingressos iniciais.';
    renderAll();
  });

  // Canhoto destacável (criação simulada de evento)
  byId('ev-cap').addEventListener('input', updateEventPricePreview);

  byId('create-event-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const fields = [
      { id: 'ev-name', err: 'ev-name-error', check: (v) => v.trim().length >= 3, msg: 'Informe o nome do evento (mínimo de 3 letras).' },
      { id: 'ev-date', err: 'ev-date-error', check: (v) => Boolean(v.trim()), msg: 'Escolha uma data para o evento.' },
      { id: 'ev-cap', err: 'ev-cap-error', check: (v) => Number.isFinite(Number(v)) && Number(v) >= 1 && Number(v) <= 5000, msg: 'Informe uma lotação entre 1 e 5000 convidados.' },
      { id: 'ev-venue', err: 'ev-venue-error', check: (v) => v.trim().length >= 3, msg: 'Informe o local ou cidade.' },
    ];

    let firstInvalid = null;
    fields.forEach((f) => {
      const input = byId(f.id);
      const errEl = byId(f.err);
      const ok = f.check(input.value);
      if (!ok) {
        input.setAttribute('aria-invalid', 'true');
        errEl.hidden = false;
        errEl.textContent = f.msg;
        if (!firstInvalid) firstInvalid = input;
      } else {
        input.removeAttribute('aria-invalid');
        errEl.hidden = true;
        errEl.textContent = '';
      }
    });

    if (firstInvalid) {
      firstInvalid.focus();
      return;
    }

    const name = byId('ev-name').value.trim();
    const dateVal = byId('ev-date').value;
    const cap = Math.floor(Number(byId('ev-cap').value));
    const venue = byId('ev-venue').value.trim();
    const fee = pautaFee(cap);

    const [yy, mm, dd] = dateVal.split('-');
    const formattedDate = yy && mm && dd ? `${dd}/${mm}/${yy}` : dateVal;
    const serial = `EVT-2026-${String(state.receiptSeq++).padStart(4, '0')}`;

    byId('receipt-serial').textContent = serial;
    byId('receipt-title').textContent = name;
    byId('receipt-date').textContent = formattedDate;
    byId('receipt-venue').textContent = venue;
    byId('receipt-cap').textContent = `${cap} convidados`;
    byId('receipt-tier').textContent = fee === 0 ? 'R$ 0 (grátis até 50)' : 'R$ 49 por evento';

    byId('create-event-form').hidden = true;
    byId('event-receipt').hidden = false;
    byId('finale-stub').classList.add('is-detached');
    byId('receipt-reset-btn').focus();
  });

  byId('receipt-reset-btn').addEventListener('click', () => {
    byId('event-receipt').hidden = true;
    byId('create-event-form').hidden = false;
    byId('finale-stub').classList.remove('is-detached');
    byId('ev-name').focus();
  });
}

document.querySelectorAll('[data-demo-js-submit]').forEach((btn) => {
  btn.disabled = false;
});
bindEvents();
updateEventPricePreview();
renderAll();
