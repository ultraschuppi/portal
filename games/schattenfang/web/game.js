// Schattenfang in the browser: the pass, the connection, the own player ahead of the server,
// everybody else a moment behind it, and the page around the canvas.

import init, * as wasm from './pkg/client.js';
import { Painter, SHADE, GHOST } from './draw.js';
import { play, wake, toggle, muted } from './sound.js';

const $ = id => document.getElementById(id);
const de = (navigator.language || 'en').toLowerCase().startsWith('de');
const t = (en, d) => de ? d : en;
const store = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch {} },
};

await init();
const [WIDTH, HEIGHT, DAY, GOLDEN, TICK, , DASH_WAIT] = wasm.constants();
const DT = 1 / TICK, BEHIND = 0.14;
const rules = { width: WIDTH, height: HEIGHT, fall: s => wasm.shadow_fall(s), tall: l => wasm.tallness(l) };
const painter = new Painter($('view'), rules);

// ---- The pass (docs/pass.md): the game has no identity of its own -------------------------

// A key for this visit only, where the browser stores nothing.
let passing = null;
function root() {
  const r = store.get('pass.root');
  return r && /^[0-9a-f]{64}$/.test(r) ? r : passing;
}
function makePass(name) {
  const key = [...crypto.getRandomValues(new Uint8Array(32))].map(b => b.toString(16).padStart(2, '0')).join('');
  if (store.get('pass.root') === null) {
    store.set('pass.root', key);
    store.set('pass.name', name);
  }
  passing = key;
}

// ---- State ---------------------------------------------------------------------------------

let day = null, seed = 0;
let socket = null, playing = false, retry = 0, retryTimer = 0;
let you = 0, who = new Map(), sparks = new Map();
let snaps = [], offset = null, night = 0;
let body = null, before = null, pending = [], seq = 0, slip = { x: 0, y: 0 };
let fresh = true, light = 0, golden = false, danger = false, dashed = false;
const seen = new Set();

function openDay(number) {
  seed = number;
  day?.free();
  day = new wasm.Day(number);
  const list = day.things(), things = [];
  for (let i = 0; i < list.length; i += 7) {
    const [kind, x, y, hx, hy, low, high] = list.subarray(i, i + 7);
    things.push({ kind, x, y, hx, hy, low, high });
  }
  painter.setDay(number, things);
}

const now = () => performance.now() / 1000;
const clock = () => night > 0 || offset === null ? (snaps.at(-1)?.s ?? 0) : Math.min(DAY, now() + offset);

const crests = new Map();
function face(id, slot) {
  const key = id ?? `bot ${slot}`;
  let f = crests.get(key);
  if (f) return f;
  if (id) {
    const crest = document.createElement('canvas');
    paintCrest(crest, wasm.crest_of(id, 64), 64);
    f = { colors: wasm.crest_colors(id).split(' '), crest };
  } else {
    f = { colors: [['#6d6580', '#d9d3e8'], ['#7b6a5f', '#efe0cf'], ['#5f7376', '#d3e6e6']][slot % 3], crest: null };
  }
  crests.set(key, f);
  return f;
}
function paintCrest(canvas, pixels, size) {
  canvas.width = canvas.height = size;
  canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(pixels), size, size), 0, 0);
}

// ---- Connection ----------------------------------------------------------------------------

function connect() {
  clearTimeout(retryTimer);
  const ws = socket = new WebSocket(new URL('ws', location.href.split(/[?#]/)[0]).href.replace(/^http/, 'ws'));
  ws.onmessage = e => { if (ws === socket) hear(JSON.parse(e.data)); };
  ws.onclose = () => {
    if (ws !== socket) return;
    socket = null;
    if (!playing) return;
    toast(t('Connection lost. Trying again…', 'Verbindung weg. Ich versuche es wieder …'), 60);
    retryTimer = setTimeout(connect, Math.min(8000, 700 * 2 ** retry++));
  };
}

function hear(m) {
  if (m.t === 's') return snapshot(m);
  if (m.t === 'hello') {
    const key = root();
    socket.send(JSON.stringify({ t: 'join', key: wasm.public_key(key), sig: wasm.sign_join(key, m.nonce), name: store.get('pass.name') ?? '' }));
  } else if (m.t === 'welcome') {
    you = m.you;
    [snaps, pending, body, before, offset, seq] = [[], [], null, null, null, 0];
    retry = 0;
    fresh = true;
    // After a rescue card the name is unknown: the server may remember it.
    if (store.get('pass.root') && store.get('pass.name') === null) store.set('pass.name', m.name);
    enter();
  } else if (m.t === 'who') {
    who = new Map(m.p.map(([slot, name, id]) => [slot, { name, id, ...face(id, slot) }]));
  } else if (m.t === 'day') {
    openDay(m.seed);
    sparks = new Map(m.k.map(([id, x, y]) => [id, { id, x, y }]));
    [snaps, pending, body, before, offset, night, golden] = [[], [], null, null, null, 0, false];
    $('end').hidden = true;
    // Not on the first one: that is when the first hint stands there.
    if (!fresh) { play.day(); toast(t('A new day. Everybody starts without light.', 'Ein neuer Tag. Alle fangen ohne Licht an.'), 2.5); }
    fresh = false;
  } else if (m.t === 'elsewhere') {
    leave(t('You went on playing in another window.', 'Du spielst in einem anderen Fenster weiter.'));
  } else if (m.t === 'full') {
    leave(t('Every square is full. Try again in a moment.', 'Alle Plätze sind voll. Versuch es gleich noch einmal.'));
  } else if (m.t === 'refused') {
    leave(t('The server did not accept the pass.', 'Der Server hat den Pass nicht angenommen.'));
  }
}

function snapshot(m) {
  if (!day) return;
  const players = new Map(m.p.map(([slot, x, y, fx, fy, l, flags, catches]) => [slot, { x, y, fx, fy, light: l, flags, catches }]));
  snaps.push({ s: m.s, players });
  if (snaps.length > 30) snaps.shift();
  const wasDay = night <= 0;
  night = m.n;
  const aim = m.s - now();
  offset = offset === null || Math.abs(aim - offset) > 0.4 ? aim : offset + (aim - offset) * 0.08;
  light = players.get(you)?.light ?? 0;

  // Go on from the server's body with the inputs it has not used yet.
  const was = body;
  body = m.me;
  pending = pending.filter(i => i.seq > m.a);
  if (night <= 0) for (const i of pending) body = day.step(body, i.s, i.x, i.y, i.dash);
  if (!was) { before = body; painter.look(body[0], body[1], true); }
  else {
    const [dx, dy] = [was[0] - body[0], was[1] - body[1]];
    // Small corrections glide, big ones jump.
    if (Math.hypot(dx, dy) < 3) { slip.x += dx; slip.y += dy; } else slip = { x: 0, y: 0 };
    before = [before[0] - dx, before[1] - dy];
  }
  for (const e of m.e) happen(e, players);
  if (night > 0 && wasDay && $('end').hidden && !m.e.some(e => e[0] === 'end')) toast(t('Night. The next day begins soon.', 'Nacht. Gleich beginnt der nächste Tag.'), night);
  ranking(players);
}

function happen([what, ...a], players) {
  const near = slot => { const p = slot === you && body ? { x: body[0], y: body[1] } : players.get(slot); return p ?? { x: WIDTH / 2, y: HEIGHT / 2 }; };
  if (what === 'spark') sparks.set(a[0], { id: a[0], x: a[1], y: a[2] });
  else if (what === 'take') {
    const s = sparks.get(a[0]);
    sparks.delete(a[0]);
    if (s) painter.puff(s.x, s.y, '#ffd34d');
    if (a[1] === you) play.spark();
  } else if (what === 'dash') { if (a[0] === you) play.dash(); }
  else if (what === 'catch') {
    const [by, of, gain, taken] = a, target = near(by);
    painter.tear(near(of), target, of === you ? '#2f7ad0' : '#a5304f');
    const name = slot => who.get(slot)?.name ?? '?';
    if (by === you) {
      play.catch();
      painter.say(target.x, target.y, `+${gain}`, '#ffd34d');
      toast(t(`${name(of)}’s shadow is yours!`, `Du hast den Schatten von ${name(of)}!`), 1.4);
    } else if (of === you) {
      play.caught();
      navigator.vibrate?.(120);
      const p = near(you);
      if (taken) painter.say(p.x, p.y, `−${taken}`, '#ff9d9d');
      toast(t(`${name(by)} caught your shadow. It grows back in a moment.`, `${name(by)} hat deinen Schatten. Er wächst gleich nach.`), 2);
    }
  } else if (what === 'end') sunset(a[0]);
}

// ---- Input ---------------------------------------------------------------------------------

const keys = new Set();
const KEYS = { KeyW: [0, -1], ArrowUp: [0, -1], KeyS: [0, 1], ArrowDown: [0, 1], KeyA: [-1, 0], ArrowLeft: [-1, 0], KeyD: [1, 0], ArrowRight: [1, 0] };
let stick = null;
addEventListener('keydown', e => {
  if (!playing || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.code === 'Space' || e.code.startsWith('Shift')) { if (!e.repeat) dashed = true; e.preventDefault(); }
  if (KEYS[e.code]) { keys.add(e.code); e.preventDefault(); }
});
addEventListener('keyup', e => keys.delete(e.code));
addEventListener('blur', () => { keys.clear(); letGo(); });

const view = $('view');
view.addEventListener('pointerdown', e => {
  if (!playing) return;
  // The stick is wherever the first finger lands; a second finger dashes.
  if (stick) { dashed = true; return; }
  stick = { id: e.pointerId, x: e.clientX, y: e.clientY, dx: 0, dy: 0 };
  view.setPointerCapture(e.pointerId);
  $('stick').hidden = false;
  $('stick').style.left = `${e.clientX}px`;
  $('stick').style.top = `${e.clientY}px`;
  $('stick').firstElementChild.style.transform = '';
});
view.addEventListener('pointermove', e => {
  if (stick?.id !== e.pointerId) return;
  let [dx, dy] = [(e.clientX - stick.x) / 48, (e.clientY - stick.y) / 48];
  const l = Math.hypot(dx, dy);
  if (l > 1) { dx /= l; dy /= l; }
  [stick.dx, stick.dy] = l < 0.15 ? [0, 0] : [dx, dy];
  $('stick').firstElementChild.style.transform = `translate(${dx * 48}px, ${dy * 48}px)`;
});
function letGo(e) { if (!e || stick?.id === e.pointerId) { stick = null; $('stick').hidden = true; } }
view.addEventListener('pointerup', letGo);
view.addEventListener('pointercancel', letGo);
$('dash').addEventListener('pointerdown', e => { dashed = true; e.preventDefault(); });

let padHeld = false;
function direction() {
  if (stick) return [stick.dx, stick.dy];
  let [x, y] = [0, 0];
  for (const k of keys) { x += KEYS[k][0]; y += KEYS[k][1]; }
  const pad = navigator.getGamepads?.().find(p => p);
  if (pad) {
    if (Math.hypot(pad.axes[0], pad.axes[1]) > 0.2) [x, y] = [pad.axes[0], pad.axes[1]];
    const held = pad.buttons.some(b => b.pressed);
    if (held && !padHeld) dashed = true;
    padHeld = held;
  }
  const l = Math.hypot(x, y);
  return l > 1 ? [x / l, y / l] : [x, y];
}

function step() {
  if (!body || socket?.readyState !== 1) return;
  const [x, y] = direction(), s = clock(), dash = dashed;
  dashed = false;
  seq++;
  socket.send(JSON.stringify({ t: 'i', q: seq, d: [Math.round(x * 1000) / 1000, Math.round(y * 1000) / 1000], b: dash }));
  before = body;
  if (night > 0 || s >= DAY) return;
  const i = { seq, s, x: Math.round(x * 1000) / 1000, y: Math.round(y * 1000) / 1000, dash };
  pending.push(i);
  if (pending.length > 60) pending.shift();
  body = day.step(body, s, i.x, i.y, dash);
}

// ---- Page ----------------------------------------------------------------------------------

let toastTimer = 0;
function toast(text, seconds) {
  $('toast').textContent = text;
  $('toast').classList.add('on');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('toast').classList.remove('on'), seconds * 1000);
}
// Explains a thing the first time it happens.
function hint(id, en, d) {
  if (seen.has(id)) return;
  seen.add(id);
  toast(t(en, d), 4);
}

let leader = 0;
function ranking(players) {
  const list = [...players].map(([slot, p]) => ({ slot, ...p })).sort((a, b) => b.light - a.light || b.catches - a.catches);
  leader = list[0]?.light > 0 ? list[0].slot : 0;
  const mine = list.findIndex(p => p.slot === you), top = list.slice(0, 5);
  if (mine >= 5) top[4] = list[mine];
  $('ranking').replaceChildren(...top.map(p => {
    const li = document.createElement('li'), name = document.createElement('span'), n = document.createElement('b'), w = who.get(p.slot);
    li.className = p.slot === you ? 'me' : w?.id ? '' : 'bot';
    name.textContent = `${list.indexOf(p) + 1}. ${w?.name ?? ''}${w && !w.id ? ' (Bot)' : ''}`;
    n.textContent = p.light;
    li.append(name, n);
    return li;
  }));
}

function sunset(rows) {
  play.end();
  $('toast').classList.remove('on');
  const win = who.get(rows[0]?.[0]);
  $('end').querySelector('h2').textContent = rows[0]?.[0] === you ? t('The day is yours!', 'Der Tag gehört dir!') : t(`${win?.name} wins the day`, `${win?.name} gewinnt den Tag`);
  const row = (cells, tag, me) => {
    const tr = document.createElement('tr');
    tr.className = me ? 'me' : '';
    for (const c of cells) { const td = document.createElement(tag); td.textContent = c; tr.append(td); }
    return tr;
  };
  $('end').querySelector('thead').replaceChildren(row(['', t('Player', 'Spieler'), t('Light', 'Licht'), t('Catches', 'Fänge')], 'th'));
  const mine = rows.findIndex(r => r[0] === you), show = rows.map((r, i) => [i + 1, ...r]).filter((_, i) => i < 6 || i === mine);
  $('end').querySelector('tbody').replaceChildren(...show.map(([place, slot, l, c]) => row([`${place}.`, who.get(slot)?.name ?? '?', l, c], 'td', slot === you)));
  $('end').hidden = false;
}

function enter() {
  playing = true;
  $('start').hidden = true;
  $('hud').hidden = false;
  document.activeElement?.blur();
  $('toast').classList.remove('on');
  hint('start', 'Step on the red shadows. Yours is the blue one.', 'Tritt auf die roten Schatten. Deiner ist der blaue.');
}

function leave(why = '') {
  playing = false;
  clearTimeout(retryTimer);
  const s = socket;
  socket = null;
  s?.close();
  body = null;
  letGo();
  $('hud').hidden = $('end').hidden = true;
  $('frost').style.opacity = 0;
  $('note').textContent = why;
  startPage();
}

function startPage() {
  const key = root();
  $('start').hidden = false;
  $('go').disabled = false;
  $('name').value = store.get('pass.name') ?? '';
  $('crest').hidden = $('words').hidden = !key;
  if (key) {
    paintCrest($('crest'), wasm.pass_crest(key, 96), 96);
    $('words').open = false;
    $('words').querySelector('ol').replaceChildren();
  }
  fetch('top.json').then(r => r.json()).then(list => {
    $('best').hidden = !list.length;
    $('best').querySelector('ol').replaceChildren(...list.map(p => {
      const li = document.createElement('li'), b = document.createElement('b');
      b.textContent = p.best;
      li.append(p.name, b);
      return li;
    }));
  }).catch(() => {});
}

document.documentElement.lang = de ? 'de' : 'en';
$('lead').textContent = t('Shadow tag on a giant sundial. When the sun sets, the most light wins.', 'Schattenfangen auf einer riesigen Sonnenuhr. Wer bei Sonnenuntergang das meiste Licht hat, gewinnt.');
[
  t('Step on somebody’s shadow and take a third of their light.', 'Tritt auf fremde Schatten und nimm ein Drittel vom Licht.'),
  t('Guard your own. The more light you carry, the longer it gets.', 'Pass auf deinen auf. Je mehr Licht du trägst, desto länger wird er.'),
  t('In the shade nobody can catch you, but you get cold.', 'Im Schatten der Häuser fängt dich niemand, aber dir wird kalt.'),
  t('Collect sparks. At noon shadows are short, in the evening they are huge.', 'Sammle Funken. Mittags sind Schatten kurz, abends riesig.'),
].forEach((text, i) => { $('rules').children[i].lastElementChild.textContent = text; });
$('name').placeholder = t('Your name', 'Dein Name');
$('name').setAttribute('aria-label', $('name').placeholder);
$('go').textContent = t('Play', 'Spielen');
$('best').querySelector('summary').textContent = t('Best days', 'Die besten Tage');
$('words').querySelector('summary').textContent = t('Rescue words', 'Rettungswörter');
$('words').querySelector('p').textContent = t('These 24 words are your player. Write them down and show them to nobody.', 'Diese 24 Wörter sind dein Spieler. Schreib sie auf und zeig sie niemandem.');
$('words').addEventListener('toggle', () => {
  const list = $('words').open && root() ? wasm.pass_words(root()).split(' ') : [];
  $('words').querySelector('ol').replaceChildren(...list.map(w => { const li = document.createElement('li'); li.textContent = w; return li; }));
});
// Below a path means behind the portal: only there are these pages.
$('links').hidden = location.pathname === '/' || location.pathname === '/index.html';
$('games').textContent = t('All games', 'Alle Spiele');
$('pass').textContent = t('Your pass', 'Dein Pass');
$('dash').firstElementChild.textContent = matchMedia('(pointer: coarse)').matches ? t('Dash', 'Sprint') : t('Dash: Space', 'Sprint: Leertaste');
const speaker = () => { $('mute').textContent = muted ? '🔇' : '🔊'; $('mute').setAttribute('aria-label', muted ? t('Sound on', 'Ton an') : t('Sound off', 'Ton aus')); };
speaker();
$('mute').onclick = () => { toggle(); speaker(); $('mute').blur(); };
$('quit').setAttribute('aria-label', t('Leave the game', 'Spiel verlassen'));
$('quit').onclick = () => leave();
$('join').onsubmit = e => {
  e.preventDefault();
  wake();
  const typed = $('name').value.trim();
  if (!root()) makePass(wasm.pass_name(typed));
  else if (typed) store.set('pass.name', wasm.pass_name(typed));
  $('go').disabled = true;
  $('note').textContent = '';
  playing = true;
  retry = 0;
  connect();
  // The start page stays until the server lets us in; without an answer it says so.
  setTimeout(() => { if (playing && !$('start').hidden) leave(t('The game does not answer.', 'Das Spiel antwortet nicht.')); }, 8000);
};
addEventListener('resize', () => { painter.size(); if (body) painter.look(body[0], body[1], true); });
document.addEventListener('visibilitychange', () => { if (!document.hidden && playing && !socket) { retry = 0; connect(); } });

// ---- Every frame ---------------------------------------------------------------------------

function others(at) {
  // Between the two snapshots around `at`.
  let b = snaps.length - 1;
  while (b > 0 && snaps[b - 1].s > at) b--;
  const [A, B] = [snaps[Math.max(0, b - 1)], snaps[b]];
  if (!B) return [];
  const f = B.s > A.s ? Math.min(1, Math.max(0, (at - A.s) / (B.s - A.s))) : 1, list = [];
  for (const [slot, q] of B.players) {
    const p = A.players.get(slot) ?? q, far = Math.hypot(q.x - p.x, q.y - p.y);
    const w = who.get(slot);
    if (slot === you || !w) continue;
    list.push({ ...q, slot, ...w, x: p.x + (q.x - p.x) * f, y: p.y + (q.y - p.y) * f, moving: far > 0.05 });
  }
  return list;
}

let last = now(), owed = 0, demo = 0;
function frame() {
  requestAnimationFrame(frame);
  const time = now(), dt = Math.min(0.25, time - last);
  last = time;
  if (!body) {
    // Behind the start page a day passes in half a minute.
    demo = (demo + dt * 4) % DAY;
    painter.look(WIDTH / 2, HEIGHT / 2, true);
    painter.frame({ s: demo, night: false, time, players: [], sparks: [], clouds: clouds(demo), me: null, leader: 0 }, dt);
    return;
  }
  owed += dt;
  while (owed >= DT) { step(); owed -= DT; }
  const s = clock(), f = owed / DT, ease = Math.exp(-dt * 12);
  slip.x *= ease; slip.y *= ease;
  const x = before[0] + (body[0] - before[0]) * f + slip.x, y = before[1] + (body[1] - before[1]) * f + slip.y;
  const shaded = day.shaded(body[0], body[1], s), ghost = body[7] > 0, warm = body[6];
  const w = who.get(you) ?? { name: '', colors: ['#555', '#fff'] };
  const flags = (shaded ? SHADE : 0) | (ghost ? GHOST : 0) | (body[4] > 0 ? 4 : 0) | (warm <= 0 ? 8 : 0);
  const me = { slot: you, ...w, x, y, fx: body[2], fy: body[3], light, flags, warm, mine: true, moving: Math.hypot(body[0] - before[0], body[1] - before[1]) > 0.02 };
  const rest = others(night > 0 ? s : s - BEHIND);

  // Somebody close to the own shadow makes its edge red.
  danger = false;
  if (!(flags & (SHADE | GHOST)) && night <= 0) {
    const [fx, fy] = rules.fall(s), tall = rules.tall(light), [ax, ay] = [fx * tall, fy * tall], l2 = ax * ax + ay * ay;
    for (const o of rest) {
      if (o.flags & (SHADE | GHOST)) continue;
      const u = Math.min(1, Math.max(0, ((o.x - x) * ax + (o.y - y) * ay) / l2));
      if (Math.hypot(o.x - x - ax * u, o.y - y - ay * u) < 2.2) danger = true;
    }
  }
  me.danger = danger;

  if (night <= 0) {
    if (shaded && warm < 0.75) hint('shade', 'Nobody can catch you in the shade, but you are getting cold.', 'Im Schatten fängt dich niemand, aber dir wird kalt.');
    if (warm <= 0) hint('cold', 'Frozen! You lose light until you are back in the sun.', 'Durchgefroren! Du verlierst Licht, bis du wieder in der Sonne bist.');
    if (!golden && s >= DAY - GOLDEN) { golden = true; play.golden(); toast(t('Golden hour: long shadows, every catch counts double!', 'Goldene Stunde: lange Schatten, jeder Fang zählt doppelt!'), 3); }
  }
  painter.look(x, y);
  painter.frame({ s, night: night > 0, time, players: [...rest, me], sparks: sparks.values(), clouds: clouds(s), me, leader }, dt);

  const a = Math.PI * (1 - s / DAY);
  $('sun').setAttribute('cx', 50 + Math.cos(a) * 42);
  $('sun').setAttribute('cy', 36 - Math.sin(a) * 34);
  $('left').textContent = `${Math.ceil(DAY - s)} s`;
  $('left').style.color = golden ? '#ffd34d' : '';
  $('frost').style.opacity = Math.max(0, (0.6 - warm) / 0.6) * 0.9;
  $('dash').style.setProperty('--full', `${100 - body[5] / DASH_WAIT * 100}%`);
  if (!$('end').hidden) $('end').querySelector('p').textContent = t(`The sun rises in ${Math.ceil(night)} s`, `In ${Math.ceil(night)} s geht die Sonne auf`);
}
function clouds(s) {
  const c = day.clouds(s), list = [];
  for (let i = 0; i < c.length; i += 4) list.push({ x: c[i], y: c[i + 1], rx: c[i + 2], ry: c[i + 3] });
  return list;
}

openDay(1 + Math.floor(Math.random() * 1e6));
startPage();
frame();
