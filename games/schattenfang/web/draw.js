// Draws the square on a canvas. Everything is computed; there are no pictures to load.
//
// Shadows have a layer of their own: players' shadows in colour first, then the shade of
// things over them, all opaque. Laid over the ground at once, shade is equally dark
// everywhere and a player's shadow vanishes where it falls into shade, as the rules say.

const FLAT = 0.74;   // how much the ground is tilted away
const UP = 0.72;     // how high a metre stands on the screen
const PAD = 14;      // metres of meadow around the square
const GROUND = 26;   // pixels per metre of the prepared ground
export const SHADE = 1, GHOST = 2, DASH = 4, FROZEN = 8;
const [HOUSE, WALL, TREE, GNOMON] = [0, 1, 2, 3];
const ROMAN = ['VII', 'VIII', 'IX', 'X', 'XI', 'XII', 'I', 'II', 'III', 'IV', 'V', 'VI'];
const TINT = [[0, 255, 214, 178], [22, 255, 244, 226], [55, 255, 255, 255], [85, 255, 236, 200], [104, 255, 190, 128], [120, 226, 130, 140]];

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hull(pts) {
  pts.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const half = list => {
    const h = [];
    for (const p of list) {
      while (h.length > 1) {
        const [a, b] = [h[h.length - 2], h[h.length - 1]];
        if ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0) break;
        h.pop();
      }
      h.push(p);
    }
    h.pop();
    return h;
  };
  return half(pts).concat(half(pts.slice().reverse()));
}

const mix = (a, b, f) => a + (b - a) * f;
function tint(s, dark) {
  let i = 1;
  while (i < TINT.length - 1 && s > TINT[i][0]) i++;
  const [a, b] = [TINT[i - 1], TINT[i]], f = Math.min(1, Math.max(0, (s - a[0]) / (b[0] - a[0])));
  const c = [1, 2, 3].map(n => Math.round(mix(mix(a[n], b[n], f), [58, 64, 128][n - 1], dark)));
  return `rgb(${c})`;
}

export class Painter {
  constructor(canvas, rules) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d', { alpha: false });
    this.layer = document.createElement('canvas');
    this.shade = this.layer.getContext('2d');
    this.rules = rules; // { width, height, fall(s), tall(light) }
    this.cam = { x: rules.width / 2, y: rules.height / 2 };
    this.bits = [];
    this.words = [];
    this.dark = 0;
    this.size();
  }

  size() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.w = innerWidth;
    this.h = innerHeight;
    this.dpr = dpr;
    for (const c of [this.canvas, this.layer]) { c.width = Math.round(this.w * dpr); c.height = Math.round(this.h * dpr); }
    this.k = Math.max(24, Math.sqrt(this.w * this.h) / 21);
  }

  // The square of a new day: things as [{kind,x,y,hx,hy,low,high}].
  setDay(seed, things) {
    this.things = things.map((t, i) => ({ ...t, look: rng(seed + i * 77)() }));
    this.bits = [];
    this.words = [];
    const { width: W, height: H } = this.rules, r = rng(seed);
    const g = this.ground = document.createElement('canvas');
    g.width = (W + 2 * PAD) * GROUND;
    g.height = (H + 2 * PAD) * GROUND * FLAT;
    const c = g.getContext('2d');
    c.fillStyle = '#93a35c';
    c.fillRect(0, 0, g.width, g.height);
    for (let i = 0; i < 2600; i++) {
      c.fillStyle = r() < 0.5 ? '#8a9a55' : '#9fae66';
      c.fillRect(r() * g.width, r() * g.height, 3 + r() * 9, 2 + r() * 3);
    }
    c.scale(GROUND, GROUND * FLAT);
    c.translate(PAD, PAD);
    c.fillStyle = '#a98a5c';
    c.beginPath(); c.roundRect(-0.7, -0.7, W + 1.4, H + 1.4, 1.2); c.fill();
    c.fillStyle = '#ecd2a0';
    c.beginPath(); c.roundRect(-0.25, -0.25, W + 0.5, H + 0.5, 0.8); c.fill();
    // Paving: rows of slabs in slightly different sand.
    for (let y = 0; y < H; y += 1) {
      for (let x = -r() * 2; x < W;) {
        const w = 1.3 + r() * 1.3, a = Math.max(0, x), b = Math.min(W, x + w - 0.06);
        c.fillStyle = `hsl(${36 + r() * 6} ${58 + r() * 10}% ${75 + r() * 6}%)`;
        if (b > a) c.fillRect(a, y, b - a, 0.95);
        x += w;
      }
    }
    // The dial: a ring with the hours where the pointer's shadow will fall.
    const [mx, my] = [W / 2, H / 2];
    c.strokeStyle = '#8c5f3a';
    c.lineCap = 'round';
    for (const [rad, wide] of [[7.4, 0.16], [9.3, 0.1]]) { c.lineWidth = wide; c.beginPath(); c.arc(mx, my, rad, 0, 7); c.stroke(); }
    c.fillStyle = '#8c5f3a';
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    c.font = 'bold 1.15px Georgia, serif';
    ROMAN.forEach((name, i) => {
      const f = this.rules.fall(i * 10 + 0.01), a = Math.atan2(f[1], f[0]);
      c.lineWidth = 0.1;
      c.beginPath();
      c.moveTo(mx + Math.cos(a) * 2, my + Math.sin(a) * 2);
      c.lineTo(mx + Math.cos(a) * 7.1, my + Math.sin(a) * 7.1);
      c.globalAlpha = 0.45;
      c.stroke();
      c.globalAlpha = 1;
      c.fillText(name, mx + Math.cos(a) * 8.35, my + Math.sin(a) * 8.35);
    });
  }

  X(x) { return (x - this.cam.x) * this.k + this.w / 2; }
  Y(y, z = 0) { return (y - this.cam.y) * this.k * FLAT + this.h / 2 - z * this.k * UP; }

  look(x, y, snap) {
    const { width: W, height: H } = this.rules;
    const [hw, hh] = [this.w / this.k / 2, this.h / this.k / FLAT / 2];
    // Near the edge the view stops, but leaves room for what lies over the canvas there.
    const keep = (v, half, size) => {
      const over = Math.min(7, half * 0.45);
      return size + over < half * 2 ? size / 2 : Math.min(Math.max(v, half - over), size - half + over);
    };
    const [tx, ty] = [keep(x, hw, W), keep(y, hh, H)], f = snap ? 1 : 0.16;
    this.cam.x += (tx - this.cam.x) * f;
    this.cam.y += (ty - this.cam.y) * f;
  }

  // A caught shadow tears off and flies to the one who caught it.
  tear(from, to, color) {
    for (let i = 0; i < 26; i++) {
      this.bits.push({ x: from.x + (Math.random() - 0.5), y: from.y + (Math.random() - 0.5), to, age: -Math.random() * 0.2, life: 0.55 + Math.random() * 0.3, bend: (Math.random() - 0.5) * 5, color });
    }
  }
  puff(x, y, color, n = 8) {
    for (let i = 0; i < n; i++) {
      const a = Math.random() * 6.3, v = 1 + Math.random() * 2.5;
      this.bits.push({ x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, age: 0, life: 0.4 + Math.random() * 0.3, color });
    }
  }
  say(x, y, text, color) { this.words.push({ x, y, text, color, age: 0 }); }

  frame(scene, dt) {
    const { ctx, w, h, k } = this;
    this.dark += ((scene.night ? 0.75 : 0) - this.dark) * Math.min(1, dt * 1.8);
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.fillStyle = '#93a35c';
    ctx.fillRect(0, 0, w, h);
    const { width: W, height: H } = this.rules;
    ctx.drawImage(this.ground, this.X(-PAD), this.Y(-PAD), (W + 2 * PAD) * k, (H + 2 * PAD) * k * FLAT);
    this.shadows(scene);
    if (scene.me) this.ring(scene.me);
    for (const s of scene.sparks) this.spark(s, scene.time);

    const order = [
      ...this.things.map(t => [t.y + (t.kind === TREE || t.kind === GNOMON ? 0 : t.hy), () => this.thing(t, scene)]),
      ...scene.players.map(p => [p.y, () => this.player(p, scene)]),
    ].sort((a, b) => a[0] - b[0]);
    for (const [, draw] of order) draw();

    ctx.globalCompositeOperation = 'multiply';
    ctx.fillStyle = tint(scene.s, this.dark);
    ctx.fillRect(0, 0, w, h);
    ctx.globalCompositeOperation = 'source-over';
    this.windows(scene);
    this.flying(dt);
    for (const p of scene.players) this.tag(p, scene);
  }

  shadows(scene) {
    const c = this.shade, fall = this.rules.fall(scene.s);
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, this.layer.width, this.layer.height);
    c.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    const path = pts => { pts.forEach(([x, y], i) => i ? c.lineTo(this.X(x), this.Y(y)) : c.moveTo(this.X(x), this.Y(y))); c.closePath(); };
    const len = Math.hypot(...fall), side = [-fall[1] / len, fall[0] / len];
    const shape = [[-0.4, 0], [-0.5, 0.3], [-0.42, 0.55], [-0.3, 0.8], [0, 1.02], [0.3, 0.8], [0.42, 0.55], [0.5, 0.3], [0.4, 0]];
    for (const p of scene.players) {
      if (p.flags & (GHOST | SHADE)) continue;
      const tall = this.rules.tall(p.light);
      c.beginPath();
      path(shape.map(([u, z]) => [p.x + fall[0] * tall * z + side[0] * u, p.y + fall[1] * tall * z + side[1] * u]));
      c.lineJoin = 'round';
      c.fillStyle = p.mine ? '#1f6bff' : '#d4124a';
      c.fill();
      c.lineWidth = Math.max(2, this.k * 0.07);
      c.strokeStyle = p.mine ? (p.danger ? '#ff2a2a' : '#0a2f9e') : '#7d0a30';
      c.stroke();
    }
    c.fillStyle = '#3a2f5e';
    c.beginPath();
    for (const t of this.things) {
      const pts = [];
      for (const z of [t.low, t.high]) {
        const [ox, oy] = [t.x + fall[0] * z, t.y + fall[1] * z];
        if (t.kind === TREE || t.kind === GNOMON) for (let i = 0; i < 18; i++) pts.push([ox + Math.cos(i * Math.PI / 9) * t.hx, oy + Math.sin(i * Math.PI / 9) * t.hx]);
        else for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) pts.push([ox + a * t.hx, oy + b * t.hy]);
      }
      path(hull(pts));
    }
    c.fill();
    for (const q of scene.clouds) {
      c.beginPath();
      c.ellipse(this.X(q.x), this.Y(q.y), q.rx * this.k, q.ry * this.k * FLAT, 0, 0, 7);
      c.fill();
    }
    const ctx = this.ctx;
    ctx.globalAlpha = 0.66 * (1 - this.dark * 0.8);
    ctx.drawImage(this.layer, 0, 0, this.w, this.h);
    ctx.globalAlpha = 1;
  }

  // Around the own feet: how much warmth is left.
  ring(p) {
    const { ctx, k } = this, [x, y] = [this.X(p.x), this.Y(p.y)];
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(1, FLAT);
    ctx.lineWidth = k * 0.09;
    ctx.strokeStyle = 'rgba(255,255,255,.35)';
    ctx.beginPath(); ctx.arc(0, 0, k * 0.78, 0, 7); ctx.stroke();
    ctx.strokeStyle = p.warm > 0.35 ? '#fff6d8' : '#58c8ff';
    ctx.lineWidth = k * 0.13;
    ctx.beginPath(); ctx.arc(0, 0, k * 0.78, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * p.warm); ctx.stroke();
    ctx.restore();
  }

  glow(x, y, r, color, alpha) {
    const { ctx } = this, g = ctx.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, color);
    g.addColorStop(1, 'rgba(255,220,120,0)');
    ctx.globalAlpha = alpha;
    ctx.fillStyle = g;
    ctx.fillRect(x - r, y - r, 2 * r, 2 * r);
    ctx.globalAlpha = 1;
  }

  spark(s, time) {
    const { ctx, k } = this, z = 0.35 + Math.sin(time * 3 + s.id) * 0.1, x = this.X(s.x), y = this.Y(s.y, z);
    if (x < -40 || y < -40 || x > this.w + 40 || y > this.h + 40) return;
    this.glow(x, y, k * 0.7, 'rgba(255,214,90,.9)', 0.9);
    ctx.fillStyle = '#fffbe6';
    ctx.strokeStyle = '#d98a1a';
    ctx.lineWidth = Math.max(1, k * 0.04);
    ctx.beginPath();
    for (let i = 0; i < 8; i++) {
      const a = i * Math.PI / 4 + time + s.id, r = k * (i % 2 ? 0.1 : 0.26);
      ctx.lineTo(x + Math.cos(a) * r, y + Math.sin(a) * r);
    }
    ctx.closePath(); ctx.fill(); ctx.stroke();
  }

  thing(t, scene) {
    const { ctx, k } = this;
    const behind = scene.me && t.kind !== WALL && Math.abs(scene.me.x - t.x) < t.hx + 0.5 && scene.me.y < t.y + t.hy && scene.me.y > t.y - t.hy - t.high * UP / FLAT;
    ctx.globalAlpha = behind ? 0.5 : 1;
    const x = this.X(t.x);
    const rect = (x0, y0, z0, z1, wide, color) => { ctx.fillStyle = color; ctx.fillRect(this.X(x0), this.Y(y0, z1), wide * k, (z1 - z0) * k * UP); };
    if (t.kind === HOUSE || t.kind === WALL) {
      const house = t.kind === HOUSE, hue = house ? [18, 40, 205, 350][Math.floor(t.look * 4)] : 34;
      rect(t.x - t.hx, t.y + t.hy, 0, t.high, 2 * t.hx, house ? `hsl(${hue} 34% 62%)` : '#a08a6c');
      rect(t.x - t.hx, t.y + t.hy, 0, 0.18, 2 * t.hx, 'rgba(40,25,50,.25)');
      const top = this.Y(t.y - t.hy, t.high), deep = 2 * t.hy * k * FLAT, left = this.X(t.x - t.hx), wide = 2 * t.hx * k;
      if (house) {
        ctx.fillStyle = '#c4573a'; ctx.fillRect(left - k * 0.12, top, wide + k * 0.24, deep / 2);
        ctx.fillStyle = '#a2412d'; ctx.fillRect(left - k * 0.12, top + deep / 2, wide + k * 0.24, deep / 2 + k * 0.1);
        ctx.strokeStyle = 'rgba(70,15,20,.22)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        for (let i = 1; i < 8; i++) if (i !== 4) { ctx.moveTo(left, top + deep * i / 8); ctx.lineTo(left + wide, top + deep * i / 8); }
        ctx.stroke();
        ctx.fillStyle = '#d9785a'; ctx.fillRect(left - k * 0.12, top + deep / 2 - k * 0.05, wide + k * 0.24, k * 0.1);
        rect(t.x + t.hx * 0.45, t.y - t.hy * 0.2, t.high, t.high + 0.9, 0.5, '#8d6a5c');
        rect(t.x - 0.35, t.y + t.hy, 0, 1.25, 0.7, '#5b3527');
        for (const [wx, z] of this.panes(t)) rect(wx - 0.28, t.y + t.hy, z, z + 0.6, 0.56, '#4a4560');
      } else {
        ctx.fillStyle = '#d6c19a'; ctx.fillRect(left, top, wide, deep);
        ctx.strokeStyle = 'rgba(90,60,40,.35)'; ctx.lineWidth = 1; ctx.strokeRect(left, top, wide, deep);
      }
    } else if (t.kind === TREE) {
      const y = this.Y(t.y);
      ctx.fillStyle = '#6d4a30';
      ctx.fillRect(x - k * 0.17, y - k * 1.5, k * 0.34, k * 1.5);
      const mid = this.Y(t.y, (t.low + t.high) / 2), sway = Math.sin(scene.time * 0.9 + t.look * 9) * k * 0.04;
      for (const [dx, dy, r, color] of [[0, 0.22, 1, '#3f6b3c'], [-0.35, 0, 0.72, '#4d7f45'], [0.38, -0.02, 0.7, '#4d7f45'], [0, -0.3, 0.75, '#659a52'], [-0.15, -0.5, 0.38, '#83b765']]) {
        ctx.fillStyle = color;
        ctx.beginPath(); ctx.ellipse(x + sway + dx * t.hx * k, mid + dy * t.hx * k, r * t.hx * k, r * t.hx * k * 0.85, 0, 0, 7); ctx.fill();
      }
    } else {
      const y = this.Y(t.y), top = this.Y(t.y, t.high);
      ctx.fillStyle = '#b89d74';
      ctx.beginPath(); ctx.ellipse(x, y, t.hx * k, t.hx * k * FLAT, 0, 0, 7); ctx.fill();
      const [a, b] = [t.hx * 0.62 * k, t.hx * 0.34 * k];
      ctx.fillStyle = '#e8d3a8';
      ctx.beginPath(); ctx.moveTo(x - a, y); ctx.lineTo(x - b, top); ctx.lineTo(x, top); ctx.lineTo(x, y + k * 0.12); ctx.fill();
      ctx.fillStyle = '#b99a70';
      ctx.beginPath(); ctx.moveTo(x + a, y); ctx.lineTo(x + b, top); ctx.lineTo(x, top); ctx.lineTo(x, y + k * 0.12); ctx.fill();
      ctx.fillStyle = '#f7c948';
      ctx.beginPath(); ctx.moveTo(x - b, top); ctx.lineTo(x, top - k * 0.6); ctx.lineTo(x + b, top); ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  panes(t) {
    const list = [];
    for (let x = t.x - t.hx + 0.7; x < t.x + t.hx - 0.5; x += 1.15) {
      if (Math.abs(x - t.x) > 0.75) list.push([x, 0.6]);
      if (t.high > 2.6) list.push([x, 1.65]);
    }
    return list;
  }

  // In the evening the windows light up, one after the other.
  windows(scene) {
    if (scene.s < 80 && this.dark < 0.1) return;
    const { ctx, k } = this;
    for (const t of this.things) {
      if (t.kind !== HOUSE) continue;
      this.panes(t).forEach(([x, z], i) => {
        if ((t.look * 37 + i * 0.37) % 1 * 45 + 78 > scene.s + this.dark * 60) return;
        // Not where somebody stands in front of it.
        if (scene.players.some(p => p.y > t.y + t.hy && p.y - t.y - t.hy < 2 && Math.abs(p.x - x) < 0.7)) return;
        const [px, py] = [this.X(x - 0.28), this.Y(t.y + t.hy, z + 0.6)];
        ctx.fillStyle = '#ffd36b';
        ctx.fillRect(px, py, 0.56 * k, 0.6 * k * UP);
        this.glow(px + 0.28 * k, py + 0.2 * k, k * 0.9, 'rgba(255,190,80,.5)', 0.6);
      });
    }
  }

  player(p, scene) {
    const { ctx, k } = this, x = this.X(p.x), hop = p.moving ? Math.abs(Math.sin(scene.time * 11 + p.slot)) * 0.16 : Math.sin(scene.time * 2 + p.slot) * 0.02;
    const y = this.Y(p.y, hop), size = k * (1 + Math.min(p.light, 60) / 240);
    if (p.light) this.glow(x, y - size * 0.5, size * (0.8 + Math.min(p.light, 60) / 50), 'rgba(255,225,130,.8)', 0.55);
    ctx.save();
    ctx.translate(x, y);
    const lean = p.flags & DASH ? 0.35 : p.moving ? 0.1 : 0;
    ctx.transform(1, 0, -p.fx * lean, 1, 0, 0);
    ctx.scale(size, size);
    ctx.globalAlpha = p.flags & GHOST ? 0.45 + 0.2 * Math.sin(scene.time * 14) : 1;
    const [cloak, trim] = p.flags & FROZEN ? ['#7fa9c9', '#e8f7ff'] : p.colors;
    ctx.fillStyle = cloak;
    ctx.strokeStyle = 'rgba(30,18,40,.75)';
    ctx.lineWidth = 0.05;
    ctx.beginPath();
    ctx.moveTo(-0.42, 0.02);
    ctx.quadraticCurveTo(-0.44, -0.62, -0.27, -0.82);
    ctx.quadraticCurveTo(-0.16, -1.02, 0.04 - p.fx * 0.12, -1.2);
    ctx.quadraticCurveTo(0.2, -1.0, 0.28, -0.82);
    ctx.quadraticCurveTo(0.44, -0.62, 0.42, 0.02);
    ctx.quadraticCurveTo(0, 0.17, -0.42, 0.02);
    ctx.fill(); ctx.stroke();
    ctx.strokeStyle = trim;
    ctx.lineWidth = 0.08;
    ctx.beginPath(); ctx.moveTo(-0.38, -0.05); ctx.quadraticCurveTo(0, 0.1, 0.38, -0.05); ctx.stroke();
    if (p.fy > -0.6) {
      const e = p.fx * 0.1;
      ctx.fillStyle = '#1b1430';
      ctx.beginPath(); ctx.ellipse(e, -0.72, 0.2, 0.19, 0, 0, 7); ctx.fill();
      ctx.fillStyle = trim;
      const blink = (scene.time * 0.31 + p.slot * 0.37) % 1 < 0.03 ? 0.01 : 0.055;
      for (const s of [-0.08, 0.08]) { ctx.beginPath(); ctx.ellipse(e * 1.4 + s, -0.72, 0.045, blink, 0, 0, 7); ctx.fill(); }
    }
    ctx.restore();
  }

  tag(p, scene) {
    const { ctx, k } = this, x = this.X(p.x), y = this.Y(p.y, 2.05 + Math.min(p.light, 60) / 200);
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineJoin = 'round';
    ctx.font = `600 ${Math.max(11, k * 0.34)}px "Segoe UI", system-ui, sans-serif`;
    const text = p.mine ? `${p.light}` : `${p.name} · ${p.light}`;
    ctx.lineWidth = 3.5;
    ctx.strokeStyle = 'rgba(30,18,40,.8)';
    ctx.strokeText(text, x, y);
    ctx.fillStyle = p.mine ? '#ffe9a8' : '#fff';
    ctx.fillText(text, x, y);
    if (p.crest) { const s = k * 0.5; ctx.drawImage(p.crest, x - ctx.measureText(text).width / 2 - s - 3, y - s / 2, s, s); }
    if (p.slot === scene.leader) {
      const [cy, s] = [y - k * 0.38, k * 0.24];
      ctx.fillStyle = '#ffcf3f';
      ctx.strokeStyle = '#7a4a10';
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      for (const [a, b] of [[-1, 0.5], [-1.1, -0.6], [-0.45, 0], [0, -0.9], [0.45, 0], [1.1, -0.6], [1, 0.5]]) ctx.lineTo(x + a * s, cy + b * s);
      ctx.closePath(); ctx.stroke(); ctx.fill();
    }
  }

  flying(dt) {
    const { ctx, k } = this;
    this.bits = this.bits.filter(b => (b.age += dt) < b.life);
    for (const b of this.bits) {
      if (b.age < 0) continue;
      const f = b.age / b.life;
      let { x, y } = b;
      if (b.to) {
        const e = f * f, bow = Math.sin(f * Math.PI) * b.bend * 0.4;
        x = mix(b.x, b.to.x, e) + bow; y = mix(b.y, b.to.y, e) + bow * 0.5;
      } else { x += b.vx * b.age; y += b.vy * b.age; }
      ctx.globalAlpha = b.to ? 0.9 : 1 - f;
      ctx.fillStyle = b.color;
      const r = k * 0.13 * (b.to ? 1 : 1 - f * 0.6);
      ctx.beginPath(); ctx.arc(this.X(x), this.Y(y, 0.4), r, 0, 7); ctx.fill();
    }
    ctx.globalAlpha = 1;
    this.words = this.words.filter(m => (m.age += dt) < 1.3);
    ctx.textAlign = 'center';
    for (const m of this.words) {
      ctx.globalAlpha = Math.min(1, (1.3 - m.age) * 2);
      ctx.font = `800 ${k * 0.62}px "Segoe UI", system-ui, sans-serif`;
      ctx.lineWidth = 5;
      ctx.lineJoin = 'round';
      ctx.strokeStyle = 'rgba(30,18,40,.8)';
      const y = this.Y(m.y, 2.6 + m.age * 1.2);
      ctx.strokeText(m.text, this.X(m.x), y);
      ctx.fillStyle = m.color;
      ctx.fillText(m.text, this.X(m.x), y);
    }
    ctx.globalAlpha = 1;
  }
}
