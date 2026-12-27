// Controlador principal do protótipo "Insônia FM" (100% local, zero rede, zero JS inline).
import { SCENE_LAYOUT } from './layout.js';
import { STATIONS, SIDE_B_TRACKS, EDITIONS, TUNER_MIN, TUNER_MAX, INITIAL_FREQ } from './stories.js';
import { RadioAudioEngine } from './audio.js';

const SVG_NS = 'http://www.w3.org/2000/svg';

// Authentic chamfered 7-segment display polygons inside a 48×68 cell
const SEG_PATHS = {
  a: 'M9,4 L39,4 L34,10 L14,10 Z',
  b: 'M41,6 L45,10 L42,31 L37,33 L35,28 L37,11 Z',
  c: 'M37,35 L42,37 L39,58 L34,62 L32,57 L34,40 Z',
  d: 'M7,64 L35,64 L31,58 L13,58 Z',
  e: 'M4,37 L9,35 L11,40 L9,57 L4,62 L1,58 Z',
  f: 'M7,6 L13,11 L11,28 L6,33 L3,31 L5,10 Z',
  g: 'M9,34 L14,30 L34,30 L37,34 L33,38 L13,38 Z'
};

const CHAR_MAP = {
  '0': 'abcdef',
  '1': 'bc',
  '2': 'abged',
  '3': 'abgcd',
  '4': 'fgbc',
  '5': 'afgcd',
  '6': 'afgecd',
  '7': 'abc',
  '8': 'abcdefg',
  '9': 'abcdfg',
  'O': 'abcdef',
  'F': 'afge',
  '-': 'g',
  ' ': ''
};

const state = {
  powered: false,
  freq: INITIAL_FREQ,
  volume: 72,
  stationId: null,
  beatIndex: 0,
  beatTimer: null,
  selectedEditionId: EDITIONS[0].id
};

const audio = new RadioAudioEngine();

const viewport = document.getElementById('scene-viewport');
const powerBtn = document.getElementById('power-btn');
const powerLabel = document.getElementById('power-label');
const volRange = document.getElementById('volume-range');
const volKnobVisual = document.getElementById('vol-knob-visual');
const volLabel = document.getElementById('vol-label');
const tuningWheel = document.getElementById('tuning-wheel');
const wheelRibs = document.getElementById('wheel-ribs');
const wheelMarker = document.getElementById('wheel-marker');
const dialNeedle = document.getElementById('dial-needle');
const segGhosts = document.getElementById('seg-ghosts');
const segActive = document.getElementById('seg-active');
const flagFm = document.getElementById('led-flag-fm');
const flagStereo = document.getElementById('led-flag-stereo');
const flagLock = document.getElementById('led-flag-lock');
const captionFreq = document.getElementById('caption-freq');
const captionStation = document.getElementById('caption-station');
const captionText = document.getElementById('caption-text');
const captionControls = document.getElementById('caption-controls');
const prevBeatBtn = document.getElementById('prev-beat-btn');
const nextBeatBtn = document.getElementById('next-beat-btn');
const capCounter = document.getElementById('cap-counter');
const ticketBtn = document.getElementById('ticket-btn');
const dialog = document.getElementById('encarte-dialog');
const closeDialogBtn = document.getElementById('jcard-close-btn');
const purchaseForm = document.getElementById('purchase-form');
const buyerEmail = document.getElementById('buyer-email');
const buyerEmailError = document.getElementById('buyer-email-error');
const buySubmitBtn = document.getElementById('buy-submit-btn');
const receiptBox = document.getElementById('purchase-receipt');
const receiptDetail = document.getElementById('receipt-detail');
const receiptResetBtn = document.getElementById('receipt-reset-btn');

const HW_MAP = [
  ['hw-speaker', 'speakerGrille'],
  ['hw-brand', 'brand'],
  ['hw-dial', 'dial'],
  ['hw-led', 'led'],
  ['hw-cassette', 'cassette'],
  ['hw-sticker', 'sticker'],
  ['power-btn', 'power'],
  ['hw-volume', 'volume'],
  ['hw-wheel-wrap', 'wheel'],
  ['ticket-btn', 'ticket']
];

const portraitQuery = window.matchMedia('(max-aspect-ratio: 1 / 1)');

function applyLayout() {
  const isMobile = portraitQuery.matches;
  const layout = isMobile ? SCENE_LAYOUT.mobile : SCENE_LAYOUT.desktop;
  for (const [id, key] of HW_MAP) {
    const el = document.getElementById(id);
    const r = layout[key];
    if (!el || !r) continue;
    if (key === 'power' || key === 'volume') {
      // Anchor on center so min-width/min-height (44px) stays dead-center over the 3D well
      const nudgeX = isMobile ? (key === 'power' ? -0.014 : 0.010) : 0;
      el.style.left = `${(r.left + r.width / 2 + nudgeX) * 100}%`;
      el.style.top = `${(r.top + r.height / 2) * 100}%`;
      el.style.width = `${r.width * 100}%`;
      el.style.height = `${r.height * 100}%`;
    } else if (key === 'wheel') {
      // Align overlay squarely over the protruding curved barrel edge of the 3D wheel
      const shiftX = isMobile ? 0.012 : 0.008;
      el.style.left = `${(r.left + shiftX) * 100}%`;
      el.style.top = `${r.top * 100}%`;
      el.style.width = `${r.width * 100}%`;
      el.style.height = `${r.height * 100}%`;
    } else if (key === 'ticket' && !isMobile) {
      // Tuck ticket slightly higher on desktop so a clean band of teal seat separates ticket & cinema captions
      el.style.left = `${r.left * 100}%`;
      el.style.top = `${(r.top - 0.024) * 100}%`;
      el.style.width = `${r.width * 100}%`;
      el.style.height = `${(r.height - 0.014) * 100}%`;
    } else {
      el.style.left = `${r.left * 100}%`;
      el.style.top = `${r.top * 100}%`;
      el.style.width = `${r.width * 100}%`;
      el.style.height = `${r.height * 100}%`;
    }
  }
}

function buildDialTicks() {
  const marks = document.getElementById('dial-marks');
  const stationsRow = document.getElementById('dial-stations');
  for (let f = TUNER_MIN; f <= TUNER_MAX + 0.001; f += 0.5) {
    const pct = ((f - TUNER_MIN) / (TUNER_MAX - TUNER_MIN)) * 100;
    const tick = document.createElement('span');
    const isMajor = Math.abs(f - Math.round(f / 2) * 2) < 0.01;
    tick.className = isMajor ? 'dial-tick dial-tick-major' : 'dial-tick';
    tick.style.left = `${pct}%`;
    marks.appendChild(tick);
  }
  for (const st of STATIONS) {
    const pct = ((st.freq - TUNER_MIN) / (TUNER_MAX - TUNER_MIN)) * 100;
    const dot = document.createElement('span');
    dot.className = 'dial-station-dot';
    dot.dataset.stationId = st.id;
    dot.style.left = `${pct}%`;
    stationsRow.appendChild(dot);
  }
}

function createSvgEl(tag, attrs) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    el.setAttribute(k, String(v));
  }
  return el;
}

// 4 digit slots (with decimal point after slot 2 — e.g. 101.9 or " 88.7" or "OFF ")
const SLOT_X = [0, 50, 100, 162];

function buildSegDisplay() {
  for (let i = 0; i < SLOT_X.length; i++) {
    const g = createSvgEl('g', { transform: `translate(${SLOT_X[i]}, 0)` });
    for (const d of Object.values(SEG_PATHS)) {
      g.appendChild(createSvgEl('path', { d }));
    }
    segGhosts.appendChild(g);
  }
  segGhosts.appendChild(createSvgEl('circle', { cx: 153, cy: 59, r: 4.5 }));
}

function renderSegText(chars, showDot) {
  segActive.textContent = '';
  for (let i = 0; i < 4; i++) {
    const ch = chars[i] || ' ';
    const segs = CHAR_MAP[ch] || '';
    if (!segs) continue;
    const g = createSvgEl('g', { transform: `translate(${SLOT_X[i]}, 0)` });
    for (const s of segs) {
      g.appendChild(createSvgEl('path', { d: SEG_PATHS[s] }));
    }
    segActive.appendChild(g);
  }
  if (showDot) {
    segActive.appendChild(createSvgEl('circle', { cx: 153, cy: 59, r: 4.5 }));
  }
}

function formatFreqPt(f) {
  return f.toFixed(1).replace('.', ',');
}

function getLockedStation(freq) {
  let best = null;
  let bestDist = 99;
  for (const st of STATIONS) {
    const d = Math.abs(freq - st.freq);
    if (d <= 0.35 && d < bestDist) {
      best = st;
      bestDist = d;
    }
  }
  return best;
}

function stopBeatTimer() {
  if (state.beatTimer) {
    window.clearInterval(state.beatTimer);
    state.beatTimer = null;
  }
}

function startBeatTimer() {
  stopBeatTimer();
  state.beatTimer = window.setInterval(() => {
    if (!state.powered || !state.stationId) return;
    const st = STATIONS.find((s) => s.id === state.stationId);
    if (!st) return;
    state.beatIndex = (state.beatIndex + 1) % st.beats.length;
    updateCaption();
  }, 5400);
}

function updateCaption() {
  if (!state.powered) {
    captionFreq.textContent = 'DESLIGADO';
    captionStation.textContent = 'Aperte LIGAR para ouvir · estações em 88,7 / 94,3 / 101,9';
    captionText.textContent = 'Áudio local sintetizado só após seu clique. Sem rede externa.';
    captionControls.hidden = true;
    return;
  }
  const st = getLockedStation(state.freq);
  if (st) {
    captionFreq.textContent = `${formatFreqPt(st.freq)} MHz · ${st.code}`;
    captionStation.textContent = `${st.title} (${st.location})`;
    captionText.textContent = st.beats[state.beatIndex];
    capCounter.textContent = `${state.beatIndex + 1}/${st.beats.length}`;
    captionControls.hidden = false;
  } else {
    const nearest = STATIONS.reduce((a, b) =>
      Math.abs(a.freq - state.freq) < Math.abs(b.freq - state.freq) ? a : b
    );
    const dir = nearest.freq > state.freq ? 'acima' : 'abaixo';
    captionFreq.textContent = `${formatFreqPt(state.freq)} MHz · ESTÁTICA`;
    captionStation.textContent = `Chiado FM — gire para ${dir} até ${formatFreqPt(nearest.freq)}`;
    captionText.textContent = 'Entre uma estação e outra sobra só chuva no vidro, chiado e zumbido da rede de 60 Hz.';
    captionControls.hidden = true;
  }
}

function renderRadio() {
  const locked = getLockedStation(state.freq);
  viewport.dataset.power = state.powered ? 'on' : 'off';
  viewport.dataset.tuned = state.powered && Boolean(locked) ? 'true' : 'false';

  powerBtn.setAttribute('aria-pressed', state.powered ? 'true' : 'false');
  powerBtn.setAttribute('aria-label', state.powered ? 'Desligar rádio Insônia FM' : 'Ligar rádio Insônia FM');
  powerLabel.textContent = state.powered ? 'DESL.' : 'LIGAR';

  // 7-segment display
  if (!state.powered) {
    renderSegText([' ', 'O', 'F', 'F'], false);
  } else {
    const raw = state.freq.toFixed(1); // e.g. "91.2" or "101.9"
    const [intPart, decPart] = raw.split('.');
    const padded = intPart.padStart(3, ' ');
    renderSegText([padded[0], padded[1], padded[2], decPart], true);
  }

  flagFm.classList.toggle('is-on', state.powered);
  flagStereo.classList.toggle('is-on', state.powered && Boolean(locked));
  flagLock.classList.toggle('is-on', state.powered && Boolean(locked));

  // Dial needle & station dots
  const norm = (state.freq - TUNER_MIN) / (TUNER_MAX - TUNER_MIN);
  dialNeedle.style.left = `${norm * 100}%`;
  for (const dot of document.querySelectorAll('.dial-station-dot')) {
    dot.classList.toggle('is-locked', Boolean(state.powered && locked && dot.dataset.stationId === locked.id));
  }

  // Rolling ribbed wheel texture & marker offset
  const ribOffset = ((state.freq - TUNER_MIN) * 44) % 33;
  wheelRibs.style.backgroundPosition = `0 ${ribOffset}px`;
  wheelMarker.style.top = `${16 + norm * 68}%`;

  const valueText = locked
    ? `${formatFreqPt(state.freq)} MHz — ${locked.shortTitle}`
    : `${formatFreqPt(state.freq)} MHz — estática`;
  tuningWheel.setAttribute('aria-valuenow', state.freq.toFixed(1));
  tuningWheel.setAttribute('aria-valuetext', valueText);

  // Volume visual rotation (-135° at 0 to +135° at 100)
  const deg = -135 + (state.volume / 100) * 270;
  volKnobVisual.style.transform = `rotate(${deg}deg)`;
  volLabel.textContent = `VOL ${state.volume}`;
  volRange.setAttribute('aria-valuetext', `${state.volume}%`);

  updateCaption();
}

function setFrequency(nextFreq, fromUser = true) {
  const clamped = Math.max(TUNER_MIN, Math.min(TUNER_MAX, Math.round(nextFreq * 10) / 10));
  if (clamped === state.freq) return;
  state.freq = clamped;

  const locked = getLockedStation(state.freq);
  const nextId = locked ? locked.id : null;
  if (nextId !== state.stationId) {
    state.stationId = nextId;
    state.beatIndex = 0;
    if (nextId && state.powered) {
      startBeatTimer();
    } else {
      stopBeatTimer();
    }
  }

  if (state.powered) {
    audio.setFrequency(state.freq, fromUser);
  }
  renderRadio();
}

function togglePower() {
  state.powered = !state.powered;
  if (state.powered) {
    const locked = getLockedStation(state.freq);
    state.stationId = locked ? locked.id : null;
    audio.powerOn(state.freq, state.volume / 100);
    if (state.stationId) startBeatTimer();
  } else {
    stopBeatTimer();
    audio.powerOff();
  }
  renderRadio();
}

function bindWheelControls() {
  let dragging = false;
  let startY = 0;
  let startX = 0;
  let startFreq = state.freq;

  tuningWheel.addEventListener('pointerdown', (e) => {
    dragging = true;
    startY = e.clientY;
    startX = e.clientX;
    startFreq = state.freq;
    tuningWheel.classList.add('is-dragging');
    try {
      tuningWheel.setPointerCapture(e.pointerId);
    } catch {
      // Synthetic pointer events in tests may omit capture support
    }
  });

  tuningWheel.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    // Vertical drag feels like rolling the thumbwheel; horizontal drag also assists desktop users
    const dy = startY - e.clientY;
    const dx = e.clientX - startX;
    const delta = Math.abs(dy) >= Math.abs(dx) ? dy : dx;
    const spanPx = Math.max(120, tuningWheel.getBoundingClientRect().height * 1.15);
    const freqDelta = (delta / spanPx) * (TUNER_MAX - TUNER_MIN) * 0.65;
    setFrequency(startFreq + freqDelta, true);
  });

  const endDrag = (e) => {
    if (!dragging) return;
    dragging = false;
    tuningWheel.classList.remove('is-dragging');
    try {
      tuningWheel.releasePointerCapture(e.pointerId);
    } catch {
      // Safe no-op
    }
  };

  tuningWheel.addEventListener('pointerup', endDrag);
  tuningWheel.addEventListener('pointercancel', endDrag);

  tuningWheel.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const step = e.deltaY < 0 ? 0.2 : -0.2;
      setFrequency(state.freq + step, true);
    },
    { passive: false }
  );

  tuningWheel.addEventListener('keydown', (e) => {
    let handled = true;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
      setFrequency(state.freq + 0.1, true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
      setFrequency(state.freq - 0.1, true);
    } else if (e.key === 'PageUp') {
      setFrequency(state.freq + 1.0, true);
    } else if (e.key === 'PageDown') {
      setFrequency(state.freq - 1.0, true);
    } else if (e.key === 'Home') {
      setFrequency(TUNER_MIN, true);
    } else if (e.key === 'End') {
      setFrequency(TUNER_MAX, true);
    } else {
      handled = false;
    }
    if (handled) e.preventDefault();
  });
}

function populateEncarte() {
  const sideA = document.getElementById('side-a-list');
  for (const st of STATIONS) {
    const li = document.createElement('li');
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'track-btn';
    btn.dataset.freq = String(st.freq);

    const code = document.createElement('span');
    code.className = 'track-code';
    code.textContent = st.code;

    const name = document.createElement('span');
    name.className = 'track-name';
    name.textContent = st.shortTitle;

    const freq = document.createElement('span');
    freq.className = 'track-freq';
    freq.textContent = `${formatFreqPt(st.freq)} MHz`;

    const dur = document.createElement('span');
    dur.className = 'track-dur';
    dur.textContent = st.duration;

    btn.append(code, name, freq, dur);
    btn.addEventListener('click', () => {
      if (!state.powered) {
        togglePower();
      }
      setFrequency(st.freq, true);
      dialog.close();
      tuningWheel.focus();
    });
    li.appendChild(btn);
    sideA.appendChild(li);
  }

  const sideB = document.getElementById('side-b-list');
  for (const tr of SIDE_B_TRACKS) {
    const li = document.createElement('li');
    li.className = 'track-row-static';
    const c = document.createElement('span');
    c.className = 'track-code';
    c.textContent = tr.code;
    const t = document.createElement('span');
    t.textContent = `${tr.title} — ${tr.note}`;
    const d = document.createElement('span');
    d.className = 'track-dur';
    d.textContent = tr.duration;
    li.append(c, t, d);
    sideB.appendChild(li);
  }

  const edWrap = document.getElementById('edition-options');
  for (const ed of EDITIONS) {
    const label = document.createElement('label');
    label.className = 'edition-label';

    const head = document.createElement('span');
    head.className = 'edition-head';
    const radio = document.createElement('input');
    radio.type = 'radio';
    radio.name = 'edition';
    radio.value = ed.id;
    radio.checked = ed.id === state.selectedEditionId;
    radio.addEventListener('change', () => {
      state.selectedEditionId = ed.id;
      buySubmitBtn.textContent = `Simular aquisição · ${ed.priceText}`;
    });
    const titleSpan = document.createElement('span');
    titleSpan.textContent = ed.label;
    head.append(radio, titleSpan);

    const price = document.createElement('span');
    price.className = 'edition-price';
    price.textContent = ed.priceText;

    const desc = document.createElement('span');
    desc.className = 'edition-desc';
    desc.textContent = ed.desc;

    label.append(head, price, desc);
    edWrap.appendChild(label);
  }
}

function bindDialogAndForm() {
  const demoSubmit = purchaseForm.querySelector('[data-demo-js-submit]');
  if (demoSubmit) demoSubmit.disabled = false;

  ticketBtn.addEventListener('click', () => {
    if (typeof dialog.showModal === 'function') {
      dialog.showModal();
      closeDialogBtn.focus();
    } else {
      dialog.setAttribute('open', 'open');
    }
  });

  closeDialogBtn.addEventListener('click', () => dialog.close());
  dialog.addEventListener('click', (e) => {
    if (e.target === dialog) dialog.close();
  });
  dialog.addEventListener('close', () => {
    ticketBtn.focus();
  });

  purchaseForm.addEventListener('submit', (e) => {
    e.preventDefault();
    const val = buyerEmail.value.trim();
    const valid = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(val);
    if (!valid) {
      buyerEmail.setAttribute('aria-invalid', 'true');
      buyerEmailError.textContent = 'Informe um e-mail válido para simular o recibo local (nenhum dado é enviado).';
      buyerEmailError.hidden = false;
      buyerEmail.focus();
      return;
    }

    buyerEmail.removeAttribute('aria-invalid');
    buyerEmailError.hidden = true;
    buyerEmailError.textContent = '';

    const ed = EDITIONS.find((x) => x.id === state.selectedEditionId) || EDITIONS[0];
    const code = `IFM-98-${String(Math.floor(1000 + Math.random() * 8999))}`;
    receiptDetail.textContent = `Pedido ${code} registrado apenas na memória desta página: ${ed.label} (${ed.priceText}) para ${val}. Zero cobrança real e zero transmissão de rede.`;
    purchaseForm.hidden = true;
    receiptBox.hidden = false;
    receiptResetBtn.focus();
  });

  receiptResetBtn.addEventListener('click', () => {
    receiptBox.hidden = true;
    purchaseForm.hidden = false;
    buyerEmail.value = '';
    buyerEmail.focus();
  });
}

function init() {
  buildDialTicks();
  buildSegDisplay();
  populateEncarte();
  applyLayout();
  bindWheelControls();
  bindDialogAndForm();

  portraitQuery.addEventListener('change', applyLayout);

  powerBtn.addEventListener('click', togglePower);

  volRange.addEventListener('input', () => {
    state.volume = Number(volRange.value);
    audio.setVolume(state.volume / 100);
    renderRadio();
  });

  prevBeatBtn.addEventListener('click', () => {
    const st = STATIONS.find((s) => s.id === state.stationId);
    if (!st) return;
    state.beatIndex = (state.beatIndex - 1 + st.beats.length) % st.beats.length;
    startBeatTimer();
    updateCaption();
  });

  nextBeatBtn.addEventListener('click', () => {
    const st = STATIONS.find((s) => s.id === state.stationId);
    if (!st) return;
    state.beatIndex = (state.beatIndex + 1) % st.beats.length;
    startBeatTimer();
    updateCaption();
  });

  renderRadio();
}

init();
