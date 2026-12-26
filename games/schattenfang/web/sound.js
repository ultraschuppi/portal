// All sounds are made on the spot; there is nothing to load.
let ctx = null, out = null;
export let muted = false;
try { muted = localStorage.getItem('schattenfang.muted') === '1'; } catch {}

export function wake() {
  try {
    if (!ctx) {
      ctx = new AudioContext();
      out = ctx.createGain();
      out.gain.value = muted ? 0 : 0.35;
      out.connect(ctx.destination);
    }
    ctx.resume();
  } catch {}
}

export function toggle() {
  muted = !muted;
  if (out) out.gain.value = muted ? 0 : 0.35;
  try { localStorage.setItem('schattenfang.muted', muted ? '1' : '0'); } catch {}
  return muted;
}

function tone(freq, to, time, { type = 'sine', gain = 0.4, wait = 0 } = {}) {
  if (!ctx || muted) return;
  const at = ctx.currentTime + wait, o = ctx.createOscillator(), g = ctx.createGain();
  o.type = type;
  o.frequency.setValueAtTime(freq, at);
  o.frequency.exponentialRampToValueAtTime(to, at + time);
  g.gain.setValueAtTime(0.0001, at);
  g.gain.exponentialRampToValueAtTime(gain, at + 0.012);
  g.gain.exponentialRampToValueAtTime(0.0001, at + time);
  o.connect(g).connect(out);
  o.start(at);
  o.stop(at + time + 0.02);
}

const SCALE = [523, 587, 659, 784, 880, 1047];
let step = 0, last = 0;
export const play = {
  // Sparks in quick succession climb a scale.
  spark() {
    const now = performance.now();
    step = now - last < 1500 ? Math.min(step + 1, SCALE.length - 1) : 0;
    last = now;
    tone(SCALE[step], SCALE[step], 0.22, { type: 'triangle' });
  },
  dash() { tone(260, 620, 0.14, { gain: 0.25 }); },
  catch() { [0, 4, 7, 12].forEach((n, i) => tone(392 * 2 ** (n / 12), 392 * 2 ** (n / 12), 0.25, { type: 'triangle', wait: i * 0.055 })); },
  caught() { tone(330, 90, 0.5, { type: 'sawtooth', gain: 0.22 }); },
  golden() { [523, 659, 784].forEach((f, i) => tone(f, f, 1.4, { gain: 0.25, wait: i * 0.14 })); },
  end() { [784, 659, 523, 392].forEach((f, i) => tone(f, f, 0.9, { gain: 0.28, wait: i * 0.2 })); },
  day() { [392, 523, 659].forEach((f, i) => tone(f, f, 0.5, { type: 'triangle', gain: 0.25, wait: i * 0.1 })); },
};
