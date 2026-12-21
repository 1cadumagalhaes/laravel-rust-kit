// Síntese Web Audio 100% local e procedural para "Insônia FM" (sem arquivos externos, sem autoplay).
// Gera estática FM orgânica, hum de 60 Hz, cliques mecânicos de botão/sintonia
// e 3 soundscapes ritmados distintos para 88.7, 94.3 e 101.9 MHz.

import { STATIONS } from './stories.js';

function createNoiseBuffer(ctx, seconds = 3.0) {
  const len = Math.floor(ctx.sampleRate * seconds);
  const buf = ctx.createBuffer(1, len, ctx.sampleRate);
  const data = buf.getChannelData(0);
  // Pink-ish noise (Paul Kellet filter) — warmer and closer to real FM inter-station static
  let b0 = 0, b1 = 0, b2 = 0, b3 = 0, b4 = 0, b5 = 0, b6 = 0;
  for (let i = 0; i < len; i++) {
    const white = Math.random() * 2 - 1;
    b0 = 0.99886 * b0 + white * 0.0555179;
    b1 = 0.99332 * b1 + white * 0.0750759;
    b2 = 0.96900 * b2 + white * 0.1538520;
    b3 = 0.86650 * b3 + white * 0.3104856;
    b4 = 0.55000 * b4 + white * 0.5329522;
    b5 = -0.7616 * b5 - white * 0.0168980;
    data[i] = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + white * 0.5362) * 0.065;
    b6 = white * 0.115926;
  }
  return buf;
}

export class RadioAudioEngine {
  constructor() {
    this.ctx = null;
    this.master = null;
    this.staticGain = null;
    this.humGain = null;
    this.stationGains = new Map();
    this.noiseBuffer = null;
    this.schedulerId = null;
    this.powered = false;
    this.volume = 0.72;
    this.freq = 91.2;
    this.step = 0;
    this.lastDetent = -1;
  }

  ensureContext() {
    if (this.ctx) return this.ctx;
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return null;
    const ctx = new AC();
    this.ctx = ctx;

    this.noiseBuffer = createNoiseBuffer(ctx, 3.0);

    // Master bus with gentle warm cabinet EQ & soft limiting
    const shelf = ctx.createBiquadFilter();
    shelf.type = 'lowshelf';
    shelf.frequency.value = 180;
    shelf.gain.value = 2.5;

    const cabCut = ctx.createBiquadFilter();
    cabCut.type = 'lowpass';
    cabCut.frequency.value = 6200;

    const comp = ctx.createDynamicsCompressor();
    comp.threshold.value = -16;
    comp.ratio.value = 4;

    this.master = ctx.createGain();
    this.master.gain.value = 0.0001;

    this.master.connect(shelf);
    shelf.connect(cabCut);
    cabCut.connect(comp);
    comp.connect(ctx.destination);

    // Static loop (FM hiss + distant crackle)
    const staticSrc = ctx.createBufferSource();
    staticSrc.buffer = this.noiseBuffer;
    staticSrc.loop = true;

    const staticBp = ctx.createBiquadFilter();
    staticBp.type = 'bandpass';
    staticBp.frequency.value = 2150;
    staticBp.Q.value = 0.6;

    this.staticGain = ctx.createGain();
    this.staticGain.gain.value = 0.0001;

    staticSrc.connect(staticBp);
    staticBp.connect(this.staticGain);
    this.staticGain.connect(this.master);
    staticSrc.start();

    // Subtle 60 Hz Brazilian mains hum
    const humOsc = ctx.createOscillator();
    humOsc.type = 'sine';
    humOsc.frequency.value = 60;
    const humLp = ctx.createBiquadFilter();
    humLp.type = 'lowpass';
    humLp.frequency.value = 130;
    this.humGain = ctx.createGain();
    this.humGain.gain.value = 0.0001;
    humOsc.connect(humLp);
    humLp.connect(this.humGain);
    this.humGain.connect(this.master);
    humOsc.start();

    // Individual station buses
    for (const st of STATIONS) {
      const g = ctx.createGain();
      g.gain.value = 0.0001;
      g.connect(this.master);
      this.stationGains.set(st.id, g);
    }

    // Station 1 (88.7): continuous warm diesel engine idle bed
    this._setupBusBed(this.stationGains.get('ultima-linha'));
    // Station 2 (94.3): continuous distant rain bed
    this._setupRainBed(this.stationGains.get('orelhao-praca'));
    // Station 3 (101.9): subtle vinyl warmth & tape flutter bed
    this._setupTapeBed(this.stationGains.get('cancao-inexistente'));

    return ctx;
  }

  _setupBusBed(dest) {
    const ctx = this.ctx;
    const osc = ctx.createOscillator();
    osc.type = 'sawtooth';
    osc.frequency.value = 51.5;

    const lfo = ctx.createOscillator();
    lfo.frequency.value = 6.2;
    const lfoG = ctx.createGain();
    lfoG.gain.value = 1.6;
    lfo.connect(lfoG);
    lfoG.connect(osc.frequency);

    const lp = ctx.createBiquadFilter();
    lp.type = 'lowpass';
    lp.frequency.value = 135;

    const g = ctx.createGain();
    g.gain.value = 0.14;

    osc.connect(lp);
    lp.connect(g);
    g.connect(dest);
    osc.start();
    lfo.start();
  }

  _setupRainBed(dest) {
    const ctx = this.ctx;
    const src = ctx.createBufferSource();
    src.buffer = this.noiseBuffer;
    src.loop = true;

    const hp = ctx.createBiquadFilter();
    hp.type = 'bandpass';
    hp.frequency.value = 1400;
    hp.Q.value = 0.45;

    const g = ctx.createGain();
    g.gain.value = 0.24;

    src.connect(hp);
    hp.connect(g);
    g.connect(dest);
    src.start();
  }

  _setupTapeBed(dest) {
    const ctx = this.ctx;
    const src = ctx.createBufferSource();
    src.buffer = this.noiseBuffer;
    src.loop = true;

    const bp = ctx.createBiquadFilter();
    bp.type = 'bandpass';
    bp.frequency.value = 2600;
    bp.Q.value = 1.0;

    const g = ctx.createGain();
    g.gain.value = 0.09;

    src.connect(bp);
    bp.connect(g);
    g.connect(dest);
    src.start();
  }

  _playClick(pitch = 160, amp = 0.14) {
    const ctx = this.ctx;
    if (!ctx) return;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(pitch, now);
    osc.frequency.exponentialRampToValueAtTime(48, now + 0.032);
    const g = ctx.createGain();
    g.gain.setValueAtTime(amp, now);
    g.gain.exponentialRampToValueAtTime(0.0001, now + 0.038);
    osc.connect(g);
    g.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.045);
  }

  _playTone(dest, freq, dur, type = 'sine', amp = 0.12, attack = 0.02, detune = 0) {
    const ctx = this.ctx;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now);
    if (detune) osc.detune.value = detune;

    const lp = ctx.createBiquadFilter();
    lp.type = 'lowpass';
    lp.frequency.setValueAtTime(Math.min(freq * 4.5, 2800), now);

    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(amp, now + attack);
    g.gain.exponentialRampToValueAtTime(0.0001, now + dur);

    osc.connect(lp);
    lp.connect(g);
    g.connect(dest);
    osc.start(now);
    osc.stop(now + dur + 0.04);
  }

  _playNoiseBurst(dest, freq, q, dur, amp) {
    const ctx = this.ctx;
    const now = ctx.currentTime;
    const src = ctx.createBufferSource();
    src.buffer = this.noiseBuffer;

    const f = ctx.createBiquadFilter();
    f.type = 'bandpass';
    f.frequency.setValueAtTime(freq, now);
    f.Q.value = q;

    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(amp, now + 0.015);
    g.gain.exponentialRampToValueAtTime(0.0001, now + dur);

    src.connect(f);
    f.connect(g);
    g.connect(dest);
    src.start(now, Math.random() * 1.5, dur + 0.03);
  }

  _tickScheduler() {
    if (!this.powered || !this.ctx || this.ctx.state !== 'running') return;
    const s = this.step++;

    // Station 1 (88.7): Última Linha — wipers, muffled coins, slow melancholic Rhodes minor-9th
    const b1 = this.stationGains.get('ultima-linha');
    if (s % 4 === 0) {
      // Windshield wiper soft swish + soft thump
      this._playNoiseBurst(b1, 920, 1.3, 0.28, 0.14);
      this._playTone(b1, 74, 0.16, 'sine', 0.11, 0.01);
    }
    if (s % 4 === 2) {
      this._playNoiseBurst(b1, 720, 1.5, 0.24, 0.09);
    }
    if (s % 8 === 4) {
      // Metallic coin / catraca clink
      this._playTone(b1, 3200, 0.08, 'triangle', 0.032, 0.004);
      this._playTone(b1, 4120, 0.06, 'sine', 0.024, 0.006);
    }
    if (s % 16 === 0) {
      // Dm9 chord stab
      for (const f of [146.83, 174.61, 220.0, 261.63, 329.63]) {
        this._playTone(b1, f, 2.4, 'triangle', 0.042, 0.08, (Math.random() - 0.5) * 6);
      }
    } else if (s % 16 === 8) {
      // Gm7 chord stab
      for (const f of [196.0, 233.08, 293.66, 349.23]) {
        this._playTone(b1, f, 2.1, 'triangle', 0.038, 0.08, (Math.random() - 0.5) * 6);
      }
    }

    // Station 2 (94.3): Orelhão do Ponto Final — authentic 425Hz payphone ring + dub bass + distant bell
    const b2 = this.stationGains.get('orelhao-praca');
    if (s % 16 === 0 || s % 16 === 2) {
      // Distant Brazilian payphone ring tone (425 Hz modulated)
      this._playTone(b2, 425, 0.42, 'sine', 0.09, 0.025);
      this._playTone(b2, 450, 0.42, 'sine', 0.035, 0.025);
    }
    if (s % 4 === 0) {
      // Deep heartbeat dub sub pulse
      this._playTone(b2, 55, 0.36, 'sine', 0.16, 0.02);
    }
    if (s % 4 === 3) {
      // Rim click echo
      this._playNoiseBurst(b2, 1900, 4.0, 0.05, 0.08);
    }
    const bellNotes = [293.66, 0, 349.23, 0, 440.0, 0, 392.0, 0, 261.63, 0, 0, 329.63, 0, 293.66, 0, 0];
    const bn = bellNotes[s % bellNotes.length];
    if (bn > 0) {
      this._playTone(b2, bn, 0.9, 'sine', 0.055, 0.02);
      this._playTone(b2, bn * 2, 0.55, 'sine', 0.018, 0.02);
    }

    // Station 3 (101.9): Canção que Ainda Não Existe — dusty late-night boom-bap soul groove
    const b3 = this.stationGains.get('cancao-inexistente');
    const step8 = s % 8;
    if (step8 === 0 || step8 === 3) {
      // Warm thumpy kick
      this._playTone(b3, 98, 0.20, 'sine', 0.20, 0.008);
    }
    if (step8 === 2 || step8 === 6) {
      // Soft dusty snare
      this._playNoiseBurst(b3, 1300, 0.9, 0.14, 0.13);
    }
    if (s % 2 === 1) {
      // Lo-fi shaker/hat
      this._playNoiseBurst(b3, 4600, 1.8, 0.04, 0.042);
    }
    const bassLine = [110.0, 110.0, 98.0, 130.81, 87.31, 87.31, 98.0, 110.0];
    if (step8 === 0 || step8 === 4 || step8 === 6) {
      this._playTone(b3, bassLine[Math.floor(s / 4) % bassLine.length], 0.52, 'triangle', 0.13, 0.02, 4);
    }
    if (s % 16 === 0) {
      for (const f of [220.0, 261.63, 329.63, 392.0]) {
        this._playTone(b3, f, 2.5, 'sine', 0.046, 0.12, Math.sin(s) * 8);
      }
    } else if (s % 16 === 8) {
      for (const f of [174.61, 220.0, 261.63, 349.23]) {
        this._playTone(b3, f, 2.5, 'sine', 0.046, 0.12, -Math.sin(s) * 8);
      }
    }
  }

  powerOn(freq, volume) {
    this.freq = freq;
    this.volume = volume;
    this.powered = true;
    try {
      const ctx = this.ensureContext();
      if (!ctx) return;
      if (ctx.state === 'suspended') {
        ctx.resume().catch(() => {});
      }
      this._playClick(210, 0.16);
      this.master.gain.setTargetAtTime(Math.max(0.0001, volume * 0.72), ctx.currentTime, 0.05);
      this.setFrequency(freq, false);
      if (!this.schedulerId) {
        this.schedulerId = window.setInterval(() => this._tickScheduler(), 240);
      }
    } catch {
      // Headless or restricted audio environment — UI continues smoothly
    }
  }

  powerOff() {
    this.powered = false;
    try {
      if (!this.ctx) return;
      this._playClick(125, 0.13);
      this.master.gain.setTargetAtTime(0.0001, this.ctx.currentTime, 0.045);
      if (this.schedulerId) {
        window.clearInterval(this.schedulerId);
        this.schedulerId = null;
      }
    } catch {
      // Safe no-op
    }
  }

  setVolume(volume) {
    this.volume = volume;
    if (!this.ctx || !this.powered) return;
    this.master.gain.setTargetAtTime(Math.max(0.0001, volume * 0.72), this.ctx.currentTime, 0.03);
  }

  setFrequency(freq, withDetent = true) {
    this.freq = freq;
    if (!this.ctx) return;
    const now = this.ctx.currentTime;

    if (withDetent && this.powered) {
      const detent = Math.round(freq * 5);
      if (detent !== this.lastDetent) {
        this.lastDetent = detent;
        this._playClick(340 + (detent % 3) * 35, 0.018);
      }
    }

    // Compute lock curve across the 3 pirate stations
    let maxLock = 0;
    for (const st of STATIONS) {
      const dist = Math.abs(freq - st.freq);
      // Sweet spot inside ±0.16 MHz, fades out cleanly by ±0.62 MHz
      const lock = dist >= 0.62 ? 0 : Math.pow(1 - dist / 0.62, 1.55);
      if (lock > maxLock) maxLock = lock;
      const g = this.stationGains.get(st.id);
      if (g) g.gain.setTargetAtTime(Math.max(0.0001, lock * 0.95), now, 0.06);
    }

    // Static dominates between stations, drops to a warm gentle analog hiss when locked
    const staticAmt = this.powered ? 0.045 + Math.pow(1 - maxLock, 1.25) * 0.56 : 0.0001;
    this.staticGain.gain.setTargetAtTime(staticAmt, now, 0.05);
    this.humGain.gain.setTargetAtTime(this.powered ? 0.055 + (1 - maxLock) * 0.05 : 0.0001, now, 0.06);
  }
}
