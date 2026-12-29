// The pass page: one player for every game behind this portal.
//
// The pass is two entries in this address's local storage, which all the games share:
//   pass.root  the root key, 64 hex digits (what the rescue card holds)
//   pass.name  the player's name (missing while unknown, after taking a rescue card)
// A game that knows the pass uses this player instead of one of its own. The page only
// reads and writes that storage; the pass leaves the page only encrypted, for another device
// of the player or another portal the player named (below).

import init, { pass_id, pass_words, pass_crest, pass_import, pass_name, pass_qr } from './pass.js';

const ROOT = 'pass.root', NAME = 'pass.name';
const de = (navigator.language || 'en').toLowerCase().startsWith('de');
const t = (en, d) => de ? d : en;
const $ = id => document.getElementById(id);
const get = key => { try { return localStorage.getItem(key); } catch { return null; } };
const isKey = s => typeof s === 'string' && /^[0-9a-f]{64}$/i.test(s);

document.documentElement.lang = de ? 'de' : 'en';
document.title = t('Pass', 'Pass');
$('title').textContent = t('Your pass', 'Dein Pass');
$('front').textContent = t('All games', 'Alle Spiele');
$('rename-go').textContent = t('Rename', 'Umbenennen');
$('rename').placeholder = t('Your name', 'Dein Name');
$('words-title').textContent = t('Rescue words', 'Rettungswörter');
$('words-note').textContent = t(
  'These 24 words are your pass. With them you are the same player on another device, and so is anybody else who has them: write them down and show them to nobody.',
  'Diese 24 Wörter sind dein Pass. Mit ihnen bist du auf einem anderen Gerät derselbe Spieler, und jeder andere, der sie hat, auch: schreib sie auf und zeig sie niemandem.');
$('found-title').textContent = t('Players in this browser', 'Spieler in diesem Browser');
$('found-note').textContent = t('You have played here before. Take one of these as your pass:', 'Du hast hier schon gespielt. Nimm einen davon als Pass:');
$('import-title').textContent = t('Or type the rescue words', 'Oder die Rettungswörter eintippen');
$('get-title').textContent = t('Bring your pass from another device', 'Pass von einem anderen Gerät holen');
$('get-note').textContent = t('Is your pass on your phone or another computer? Show a code here and scan it there.', 'Liegt dein Pass schon auf dem Handy oder einem anderen Rechner? Zeig hier einen Code und scanne ihn dort.');
$('get-go').textContent = t('Show the code', 'Code zeigen');
$('get-copy').textContent = t('Copy as a link', 'Als Link kopieren');
$('get-stop').textContent = t('Cancel', 'Abbrechen');
$('carry-title').textContent = t('On another device', 'Auf einem anderen Gerät');
$('carry-note').textContent = t(
  'Show a code here and scan it with the new device\u2019s camera. If this device has the camera, choose \u201cBring your pass from another device\u201d on the other one and scan the code it shows.',
  'Zeig hier einen Code und scanne ihn mit der Kamera des neuen Geräts. Hat nur dieses Gerät eine Kamera, wähle auf dem anderen „Pass von einem anderen Gerät holen“ und scanne den Code, den es zeigt.');
$('send-go').textContent = t('Bring it to a new device', 'Auf ein neues Gerät bringen');
$('send-wait').textContent = t('Scan this with the new device. It has to open in the browser you play in; if it does not, copy the link there. The code works for five minutes.', 'Scanne das mit dem neuen Gerät. Es muss sich in dem Browser öffnen, in dem du spielst; sonst kopiere den Link dorthin. Der Code gilt fünf Minuten.');
$('send-stop').textContent = t('Cancel', 'Abbrechen');
$('send-ask').textContent = t('A device wants this pass. Does it show exactly this number?', 'Ein Gerät möchte diesen Pass. Zeigt es genau diese Zahl?');
$('send-yes').textContent = t('Yes, give the pass', 'Ja, Pass geben');
$('send-no').textContent = t('No', 'Nein');
$('take-title').textContent = t('Take the pass from the other device', 'Pass vom anderen Gerät übernehmen');
$('take-warn').textContent = t(
  'Only do this if you are holding both devices yourself. Whoever has the other device is this player too.',
  'Mach das nur, wenn du beide Geräte selbst in der Hand hast. Wer das andere Gerät hat, ist auch dieser Spieler.');
$('portal-title').textContent = t('Bring your pass from another portal', 'Pass von einem anderen Portal holen');
$('portal-note').textContent = t(
  'Do you have a pass at another address, in this same browser? Type that portal\u2019s address. It asks you there and sends you back with your pass.',
  'Hast du unter einer anderen Adresse schon einen Pass, in diesem Browser? Gib die Adresse des Portals ein. Es fragt dich dort und schickt dich mit deinem Pass zurück.');
$('portal-go').textContent = t('Bring the pass', 'Pass holen');
$('give-go').textContent = t('Give the pass', 'Pass geben');
$('give-no').textContent = t('Cancel', 'Abbrechen');
const bothDevices = t(
  'Only do this if you are holding both devices yourself. Whoever receives the pass is you in every game.',
  'Mach das nur, wenn du beide Geräte selbst in der Hand hast. Wer den Pass bekommt, ist du in jedem Spiel.');
$('send-warn').textContent = bothDevices;
$('import-note').textContent = t('The 24 words, or the text of the rescue card\u2019s QR code.', 'Die 24 Wörter oder der Text aus dem QR-Code der Rettungskarte.');
$('import-go').textContent = t('Take this pass', 'Diesen Pass nehmen');
$('new-title').textContent = t('Or start as a new player', 'Oder als neuer Spieler anfangen');
$('new-name').placeholder = t('Your name', 'Dein Name');
$('new-go').textContent = t('Make a pass', 'Pass anlegen');
$('forget').textContent = t('Remove the pass from this device', 'Pass von diesem Gerät entfernen');
$('others-have-title').textContent = t('Other players in this browser', 'Andere Spieler in diesem Browser');
$('others-have-note').textContent = t(
  'These games still have a different player here. A game that knows the pass switches to it the next time it starts; keep that player\u2019s rescue words if you want it back.',
  'Diese Spiele haben hier noch einen anderen Spieler. Ein Spiel, das den Pass kennt, wechselt beim nächsten Start zu ihm; heb die Rettungswörter des alten Spielers auf, wenn du ihn behalten willst.');

/// The player's name in open-world-game's `identity.toml`: `name` inside the table `[card]`.
/// The other `name` lines there (`device_name`, `[[card.devices]]`) are names of devices.
export function cardName(toml) {
  const start = /^\[card\][ \t]*\r?$/m.exec(toml);
  if (!start) return '';
  let table = toml.slice(start.index + start[0].length);
  const next = table.search(/^\s*\[/m);
  if (next >= 0) table = table.slice(0, next);
  const name = /^\s*name\s*=\s*"((?:[^"\\]|\\.)*)"/m.exec(table);
  return name ? name[1].replace(/\\(["\\])/g, '$1') : '';
}

/// The players the games have stored in this browser on their own, by root key.
function stored() {
  const list = [];
  const add = (game, root, name) => { if (isKey(root)) list.push({ game, root: root.toLowerCase(), name: name || '' }); };
  try { add('Breachline', get('breachline.root'), get('breachline.name')); } catch {}
  // Players the pass or a rescue card replaced in Breachline: a list of {root, name}.
  try { for (const p of JSON.parse(get('breachline.earlier') || '[]')) if (p) add(t('Breachline, earlier', 'Breachline, früher'), p.root, p.name); } catch {}
  try { const f = JSON.parse(get('floe-rumble.identity') || 'null'); if (f) add('Floe Rumble', f.root_secret, f.card && f.card.name); } catch {}
  // Players the pass replaced in Floe Rumble: an array of such identities as JSON strings.
  try {
    for (const one of JSON.parse(get('floe-rumble.identity.earlier') || '[]')) {
      try { const f = typeof one === 'string' ? JSON.parse(one) : one; if (f) add(t('Floe Rumble, earlier', 'Floe Rumble, früher'), f.root_secret, f.card && f.card.name); } catch {}
    }
  } catch {}
  // open-world-game keeps its player as `<dir>/identity.toml` and the players the pass
  // replaced next to it as `<dir>/identity.earlier`: a list of {root, name}.
  const earlier = new Set(['owg/identity.earlier']);
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (!key || !key.endsWith('identity.toml')) continue;
      earlier.add(key.replace(/toml$/, 'earlier'));
      const text = get(key) || '';
      const root = /^\s*root_secret\s*=\s*"([0-9a-fA-F]{64})"/m.exec(text);
      if (root) add('Open World Game', root[1], cardName(text));
    }
  } catch {}
  for (const key of earlier) {
    try { for (const p of JSON.parse(get(key) || '[]')) if (p) add(t('Open World Game, earlier', 'Open World Game, früher'), p.root, p.name); } catch {}
  }
  return list;
}

function crest(canvas, root) {
  const size = canvas.width;
  const px = pass_crest(root, size);
  if (px.length !== size * size * 4) return;
  canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(px), size, size), 0, 0);
}

/// The root key of the pass on this device right now, or '' without one.
const passNow = () => { const root = (get(ROOT) || '').toLowerCase(); return isKey(root) && pass_id(root) ? root : ''; };

const shortId = root => (pass_id(root) || '').slice(0, 8).replace(/(.{4})/, '$1 ');

function setPass(root, name) {
  // Before the first write: a name that is no text throws here and changes nothing.
  const clean = (name || '').trim() ? pass_name(name) : '';
  localStorage.setItem(ROOT, root.toLowerCase());
  // A rescue card carries no name: without one the games keep the name they know.
  if (clean) localStorage.setItem(NAME, clean); else localStorage.removeItem(NAME);
  draw();
}

function row(player, action, label) {
  const div = document.createElement('div'); div.className = 'card pick';
  const c = document.createElement('canvas'); c.className = 'crest'; c.width = c.height = 128; crest(c, player.root);
  const text = document.createElement('div'); text.className = 'text';
  const b = document.createElement('b'); b.textContent = player.name || t('(no name)', '(ohne Namen)');
  const s = document.createElement('small'); s.textContent = player.games.join(', ') + ' · ' + shortId(player.root);
  text.append(b, s);
  const go = document.createElement('button'); go.className = 'plain'; go.textContent = label; go.onclick = () => action(player);
  div.append(c, text, go);
  return div;
}

/// The stored players without the pass itself, one entry per player with all its games.
function others(pass) {
  const by = new Map();
  for (const p of stored()) {
    if (p.root === pass) continue;
    const have = by.get(p.root);
    if (have) { have.games.push(p.game); have.name = have.name || p.name; }
    else by.set(p.root, { root: p.root, name: p.name, games: [p.game] });
  }
  return [...by.values()];
}

function showWords(list, root) {
  list.textContent = '';
  for (const w of (pass_words(root) || '').split(' ')) { const li = document.createElement('li'); li.textContent = w; list.append(li); }
  list.hidden = false;
}

function take(player) {
  const mine = get(ROOT);
  if (mine && !confirm(t('Replace your pass with this player?', 'Deinen Pass durch diesen Spieler ersetzen?'))) return;
  setPass(player.root, player.name);
}

function draw() {
  const root = (get(ROOT) || '').toLowerCase();
  const have = isKey(root) && pass_id(root);
  if (have) stopGetting();
  if (sending && sending.root !== root) stopSending();
  const asked = !!(giving || taking);
  $('have').hidden = !have || asked; $('none').hidden = !!have || asked; $('forget').hidden = !have || asked; $('portal').hidden = asked;
  $('words').hidden = true; $('words-show').textContent = t('Show the 24 words', 'Die 24 Wörter zeigen');
  if (have) {
    const name = (get(NAME) || '').trim() ? pass_name(get(NAME)) : '';
    $('lead').textContent = t('You are this player in every game here that knows the pass.', 'Du bist dieser Spieler in jedem Spiel hier, das den Pass kennt.');
    crest($('my-crest'), root);
    $('my-name').textContent = name || t('(no name yet)', '(noch kein Name)'); $('my-id').textContent = shortId(root); $('rename').value = name;
    const rest = others(root);
    $('others-have').hidden = !rest.length;
    $('others-have-list').textContent = '';
    for (const p of rest) {
      const r = row(p, take, t('Take as pass', 'Als Pass nehmen'));
      const words = document.createElement('ol'); words.className = 'words'; words.hidden = true;
      const show = document.createElement('button'); show.className = 'quiet';
      show.textContent = t('Show this player\u2019s rescue words', 'Rettungswörter dieses Spielers zeigen');
      show.onclick = () => { if (words.hidden) showWords(words, p.root); else words.hidden = true; };
      $('others-have-list').append(r, show, words);
    }
  } else {
    $('lead').textContent = t('One pass makes you the same player, with the same crest, in every game here.', 'Ein Pass macht dich in jedem Spiel hier zum selben Spieler mit demselben Wappen.');
    const rest = others('');
    $('found').hidden = !rest.length;
    $('found-list').textContent = '';
    for (const p of rest) $('found-list').append(row(p, take, t('Take as pass', 'Als Pass nehmen')));
    if (!$('new-name').value && rest[0]) $('new-name').placeholder = t('Your name', 'Dein Name');
  }
}

$('rename-go').onclick = () => { if ($('rename').value.trim()) { localStorage.setItem(NAME, pass_name($('rename').value)); draw(); } else $('rename').focus(); };
$('words-show').onclick = () => {
  if ($('words').hidden) { showWords($('words'), get(ROOT)); $('words-show').textContent = t('Hide the words', 'Wörter verbergen'); }
  else draw();
};
$('new-go').onclick = () => {
  const name = $('new-name').value.trim();
  if (!name) { $('new-name').focus(); return; }
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  setPass([...bytes].map(b => b.toString(16).padStart(2, '0')).join(''), name);
};
$('import-go').onclick = () => {
  const got = pass_import($('import-text').value);
  if (!got.startsWith('!')) { $('import-text').value = ''; $('import-msg').textContent = ''; const known = stored().find(p => p.root === got && p.name); setPass(got, known ? known.name : $('new-name').value); return; }
  const [what, arg] = got.slice(1).split(' ');
  $('import-msg').textContent =
    what === 'count' ? t('That is ' + arg + ' words; the rescue card has 24.', 'Das sind ' + arg + ' Wörter; die Rettungskarte hat 24.')
    : what === 'word' ? t('Word ' + arg + ' is not on the list. Check its spelling.', 'Wort ' + arg + ' steht nicht auf der Liste. Prüf die Schreibweise.')
    : what === 'oneof' ? t('One of the words ' + arg + ' is wrong.', 'Eines der Wörter ' + arg + ' ist falsch.')
    : what === 'checksum' ? t('The words do not belong together. One of them is a different word from the list.', 'Die Wörter passen nicht zusammen. Eines davon ist ein anderes Wort der Liste.')
    : t('That is no rescue card.', 'Das ist keine Rettungskarte.');
};
$('forget').onclick = () => {
  if (!confirm(t('Remove the pass from this device? Without the rescue words it cannot be brought back.', 'Den Pass von diesem Gerät entfernen? Ohne die Rettungswörter lässt er sich nicht zurückholen.'))) return;
  localStorage.removeItem(ROOT); localStorage.removeItem(NAME); draw();
};
// --- From one device to another ---------------------------------------------------------
// Either device can show the code. Here the device without a pass does: it shows a link as QR code: this page, and after the # a random
// channel id and a fresh public key. The device with the pass opens it, encrypts the pass
// for that key and leaves it at the portal under the id; this device fetches it once.
// The portal sees neither the key (it stays in the #) nor the pass.

const b64 = bytes => btoa(String.fromCharCode(...new Uint8Array(bytes))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const unb64 = text => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0));
const hex = bytes => [...new Uint8Array(bytes)].map(b => b.toString(16).padStart(2, '0')).join('');
const curve = { name: 'ECDH', namedCurve: 'P-256' };

/// Six digits both devices show for the same key: a look tells that they talk to each other.
async function checkCode(publicKey) {
  const h = new Uint8Array(await crypto.subtle.digest('SHA-256', publicKey));
  const n = ((h[0] << 16 | h[1] << 8 | h[2]) % 1000000).toString().padStart(6, '0');
  return n.slice(0, 3) + ' ' + n.slice(3);
}

/// The key both sides derive from their own private and the other's public key.
async function sharedKey(mine, theirs, id, info = 'portal pass hand-over 1') {
  const other = await crypto.subtle.importKey('raw', theirs, curve, false, []);
  const bits = await crypto.subtle.deriveBits({ name: 'ECDH', public: other }, mine, 256);
  const base = await crypto.subtle.importKey('raw', bits, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    { name: 'HKDF', hash: 'SHA-256', salt: new TextEncoder().encode(id), info: new TextEncoder().encode(info) },
    base, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
}

let getting = null;   // { id, timer } while this device shows a code
let giving = null;    // { id, key } while this device was asked to give its pass; for another portal also { to, root }

function stopGetting() {
  if (!getting) return;
  clearInterval(getting.timer); getting = null;
  $('get-box').hidden = true; $('get-go').hidden = false;
}

function drawQr(canvas, text) {
  const modules = pass_qr(text), n = Math.round(Math.sqrt(modules.length)), quiet = 4, scale = 6;
  canvas.width = canvas.height = (n + 2 * quiet) * scale;
  const g = canvas.getContext('2d');
  g.fillStyle = '#fff'; g.fillRect(0, 0, canvas.width, canvas.height);
  g.fillStyle = '#000';
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) if (modules[y * n + x]) g.fillRect((x + quiet) * scale, (y + quiet) * scale, scale, scale);
  return n > 0;
}

$('get-go').onclick = async () => {
  $('get-msg').textContent = '';
  try {
    const pair = await crypto.subtle.generateKey(curve, false, ['deriveBits']);
    const mine = await crypto.subtle.exportKey('raw', pair.publicKey);
    const id = hex(crypto.getRandomValues(new Uint8Array(16)));
    const link = location.origin + location.pathname + '#give=' + id + '.' + b64(mine);
    if (!drawQr($('get-qr'), link)) throw new Error('qr');
    $('get-code').textContent = await checkCode(mine);
    $('get-wait').textContent = t('Scan this with the device that has your pass and check that it shows the same number. The code works for five minutes.', 'Scanne das mit dem Gerät, auf dem dein Pass liegt, und prüfe, dass es dieselbe Zahl zeigt. Der Code gilt fünf Minuten.');
    $('get-copy').onclick = async () => { try { await navigator.clipboard.writeText(link); $('get-copy').textContent = t('Copied', 'Kopiert'); } catch {} };
    $('get-copy').textContent = t('Copy as a link', 'Als Link kopieren');
    $('get-box').hidden = false; $('get-go').hidden = true;
    const started = Date.now();
    const timer = setInterval(async () => {
      if (!getting || getting.id !== id) return;
      if (Date.now() - started > 5 * 60 * 1000) { stopGetting(); $('get-msg').textContent = t('The code has run out. Show a new one.', 'Der Code ist abgelaufen. Zeig einen neuen.'); return; }
      let r; try { r = await fetch('hand/' + id, { cache: 'no-store' }); } catch { return; }
      if (r.status !== 200 || !getting || getting.id !== id) return;
      const raw = unb64((await r.text()).trim());
      stopGetting();
      try {
        const key = await sharedKey(pair.privateKey, raw.slice(0, 65), id);
        const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: raw.slice(65, 77) }, key, raw.slice(77));
        const pass = JSON.parse(new TextDecoder().decode(plain));
        if (!isKey(pass.root) || !pass_id(pass.root)) throw new Error('pass');
        setPass(pass.root, pass.name);
      } catch { $('get-msg').textContent = t('What arrived was not a pass. Show a new code and try again.', 'Was ankam, war kein Pass. Zeig einen neuen Code und versuch es noch einmal.'); }
    }, 2000);
    getting = { id, timer };
  } catch { $('get-msg').textContent = t('This browser cannot do that. Type the rescue words instead.', 'Dieser Browser kann das nicht. Tippe stattdessen die Rettungswörter ein.'); }
};
$('get-stop').onclick = stopGetting;

/// The page was opened from another device's code: ask before giving the pass.
async function askToGive() {
  const m = /^#give=([0-9a-f]{32})\.([A-Za-z0-9_-]{87})$/.exec(location.hash);
  if (!m) { draw(); return; }
  history.replaceState(null, '', location.pathname);
  const root = (get(ROOT) || '').toLowerCase();
  $('give').hidden = false;
  $('give-title').textContent = t('Give your pass to another device', 'Deinen Pass an ein anderes Gerät geben');
  $('give-warn').textContent = bothDevices;
  $('give-msg').textContent = '';
  for (const id of ['give-card', 'give-ask', 'give-code', 'give-warn', 'give-go']) $(id).hidden = false;
  $('give-no').textContent = t('Cancel', 'Abbrechen');
  if (!(isKey(root) && pass_id(root))) {
    for (const id of ['give-card', 'give-ask', 'give-code', 'give-warn', 'give-go']) $(id).hidden = true;
    $('give-msg').textContent = t('There is no pass on this device to give. Scan the code with the device that has your pass.', 'Auf diesem Gerät liegt kein Pass, den du geben könntest. Scanne den Code mit dem Gerät, auf dem dein Pass liegt.');
    $('give-no').textContent = t('Close', 'Schließen');
    giving = { id: m[1] }; draw(); return;
  }
  const key = unb64(m[2]);
  giving = { id: m[1], key };
  crest($('give-crest'), root);
  $('give-name').textContent = (get(NAME) || '').trim() ? pass_name(get(NAME)) : t('(no name yet)', '(noch kein Name)');
  $('give-id').textContent = shortId(root);
  $('give-ask').textContent = t('Another device asks for this pass. Does it show this number?', 'Ein anderes Gerät fragt nach diesem Pass. Zeigt es diese Zahl?');
  $('give-code').textContent = await checkCode(key);
  draw();
}

function doneGiving(text) {
  giving = null;
  $('give').hidden = true;
  draw();
  if (text) $('lead').textContent = text;
}
$('give-no').onclick = () => doneGiving('');
$('give-go').onclick = async () => {
  if (giving.to) return giveToPortal(giving);
  const { id, key } = giving;
  $('give-go').disabled = true;
  try {
    const pair = await crypto.subtle.generateKey(curve, false, ['deriveBits']);
    const mine = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
    const secret = await sharedKey(pair.privateKey, key, id);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = new TextEncoder().encode(JSON.stringify({ root: get(ROOT).toLowerCase(), name: (get(NAME) || '').trim() }));
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, secret, plain));
    const all = new Uint8Array(mine.length + iv.length + sealed.length);
    all.set(mine); all.set(iv, mine.length); all.set(sealed, mine.length + iv.length);
    const r = await fetch('hand/' + id, { method: 'PUT', body: b64(all) });
    if (!r.ok) throw new Error(String(r.status));
    doneGiving(t('Given. The other device has your pass in a moment.', 'Gegeben. Das andere Gerät hat deinen Pass gleich.'));
  } catch {
    $('give-msg').textContent = t('That did not work. Show a new code on the other device and scan again.', 'Das hat nicht geklappt. Zeig auf dem anderen Gerät einen neuen Code und scanne noch einmal.');
  }
  $('give-go').disabled = false;
};
// --- The other way round: the device with the pass shows the code -------------------------
// Its code is a link with a random channel id and the SHA-256 of a fresh public key. The new
// device opens it and leaves its own public key; only then does this device send the key the
// hash belongs to. So whoever saw the code (or runs the portal) has to settle on a key before
// knowing what the six digits, made from both keys, depend on, and cannot search for one that
// gives the same digits. The pass goes out only after the player has compared them.

const FIVE_MINUTES = 5 * 60 * 1000;
const TAKE_INFO = 'portal pass hand-over 1 take';
const join = (a, b) => { const all = new Uint8Array(a.length + b.length); all.set(a); all.set(b, a.length); return all; };
const sha = async bytes => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
/// The channels for the answers of the device with the pass, `key` and `pass`.
const channelOf = async (id, what) => hex((await sha(new TextEncoder().encode(id + ' ' + what))).slice(0, 16));

async function leave(id, text) {
  const r = await fetch('hand/' + id, { method: 'PUT', body: text });
  if (!r.ok) throw new Error(String(r.status));
}

/// Waits for the message in a channel; null once `live()` is false, an error after `until`.
async function waitFor(id, live, until) {
  while (live()) {
    if (Date.now() > until) throw new Error('late');
    try {
      const r = await fetch('hand/' + id, { cache: 'no-store' });
      if (r.status === 200) { const text = (await r.text()).trim(); return live() ? text : null; }
    } catch {}
    await new Promise(done => setTimeout(done, 1500));
  }
  return null;
}

let sending = null;   // { id, root, key } while this device offers its pass
let taking = null;    // { id, hash, replaces, started } while this device is asked to take one

function stopSending(text) {
  sending = null;
  $('send-scan').hidden = $('send-check').hidden = true; $('send-go').hidden = false;
  $('send-msg').textContent = text || '';
}

$('send-go').onclick = async () => {
  const mine = { id: hex(crypto.getRandomValues(new Uint8Array(16))), root: get(ROOT).toLowerCase() };
  const live = () => sending === mine;
  sending = mine;
  $('send-msg').textContent = ''; $('send-go').hidden = true;
  try {
    const pair = await crypto.subtle.generateKey(curve, false, ['deriveBits']);
    const own = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
    const link = location.origin + location.pathname + '#take=' + mine.id + '.' + b64(await sha(own));
    if (!live()) return;
    if (!drawQr($('send-qr'), link)) throw new Error('qr');
    $('send-copy').textContent = t('Copy as a link', 'Als Link kopieren');
    $('send-copy').onclick = async () => { try { await navigator.clipboard.writeText(link); $('send-copy').textContent = t('Copied', 'Kopiert'); } catch {} };
    $('send-scan').hidden = false;
    const answer = await waitFor(mine.id, live, Date.now() + FIVE_MINUTES);
    if (answer === null) return;
    const theirs = unb64(answer);
    mine.key = await sharedKey(pair.privateKey, theirs, mine.id, TAKE_INFO);
    const digits = await checkCode(join(own, theirs));
    await leave(await channelOf(mine.id, 'key'), b64(own));
    if (!live()) return;
    $('send-code').textContent = digits;
    $('send-scan').hidden = true; $('send-check').hidden = false;
  } catch (e) {
    if (!live()) return;
    stopSending(e.message === 'late' ? t('The code has run out. Show a new one.', 'Der Code ist abgelaufen. Zeig einen neuen.')
      : t('That did not work. Show a new code and try again.', 'Das hat nicht geklappt. Zeig einen neuen Code und versuch es noch einmal.'));
  }
};
$('send-stop').onclick = () => stopSending();
$('send-yes').onclick = async () => {
  const mine = sending;
  if (!mine || !mine.key) return;
  if (passNow() !== mine.root) { refuse(t('The pass on this device has changed, so nothing was given. Show a new code.', 'Der Pass auf diesem Gerät hat sich geändert, deshalb wurde nichts übergeben. Zeig einen neuen Code.')); return; }
  const name = (get(NAME) || '').trim();
  $('send-yes').disabled = $('send-no').disabled = true;
  try {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = new TextEncoder().encode(JSON.stringify({ root: mine.root, name }));
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, mine.key, plain));
    await leave(await channelOf(mine.id, 'pass'), b64(join(iv, sealed)));
    if (sending === mine) stopSending(t('Sent. The other device should show your pass in a moment. If it does not, show a new code.', 'Gesendet. Das andere Gerät sollte deinen Pass gleich zeigen. Wenn nicht, zeig einen neuen Code.'));
  } catch {
    if (sending === mine) stopSending(t('That did not work. Show a new code and try again.', 'Das hat nicht geklappt. Zeig einen neuen Code und versuch es noch einmal.'));
  }
  $('send-yes').disabled = $('send-no').disabled = false;
};
async function refuse(text) {
  const mine = sending;
  stopSending(text);
  // Tell the other device, so that it does not go on waiting.
  try { await leave(await channelOf(mine.id, 'pass'), 'no'); } catch {}
}
$('send-no').onclick = () => refuse(t('Nothing was given.', 'Es wurde nichts übergeben.'));

function stopTaking() { taking = null; $('take').hidden = true; draw(); }
$('take-no').onclick = stopTaking;
$('take-go').onclick = () => {
  if (passNow() === taking.replaces) { takeFrom(taking); return; }
  askForTaking();
  $('take-msg').textContent = t('The pass on this device has just changed. Please read again.', 'Der Pass auf diesem Gerät hat sich gerade geändert. Bitte lies noch einmal.');
};

/// The page was opened from the code of a device with a pass. Anybody can send such a link,
/// so nothing starts, and nothing is sent, before the player has said yes.
function askToTake(id, hash) {
  taking = { id, hash };
  $('take').hidden = $('take-go').hidden = $('take-warn').hidden = false;
  $('take-code').textContent = '';
  $('take-no').textContent = t('Cancel', 'Abbrechen');
  askForTaking();
  draw();
}

/// The question, for the pass that is on this device now; a yes replaces only that one.
function askForTaking() {
  const root = taking.replaces = passNow();
  $('take-msg').textContent = '';
  $('take-go').textContent = root ? t('Replace my pass', 'Meinen Pass ersetzen') : t('Take this pass', 'Diesen Pass nehmen');
  let text = t('This device becomes the player of the other device, in every game here that knows the pass.', 'Dieses Gerät wird zum Spieler des anderen Geräts, in jedem Spiel hier, das den Pass kennt.');
  if (root) {
    const name = (get(NAME) || '').trim() ? pass_name(get(NAME)) : shortId(root);
    text += ' ' + t(
      'There already is a pass on this device: ' + name + '. The other device\u2019s pass would replace it. Without its rescue words the old one cannot be brought back.',
      'Auf diesem Gerät liegt schon ein Pass: ' + name + '. Der Pass des anderen Geräts würde ihn ersetzen. Ohne seine Rettungswörter lässt sich der alte nicht zurückholen.');
  } else if (others('').length) {
    text += ' ' + t(
      'You have played here before: a game that knows the pass switches to this player the next time it starts. To keep one of your players here instead, cancel and take that one as your pass.',
      'Du hast hier schon gespielt: Ein Spiel, das den Pass kennt, wechselt beim nächsten Start zu diesem Spieler. Willst du lieber einen deiner Spieler hier behalten, brich ab und nimm ihn als Pass.');
  }
  $('take-ask').textContent = text;
}

async function takeFrom(mine) {
  const live = () => taking === mine, until = Date.now() + FIVE_MINUTES;
  mine.started = true;
  $('take-go').hidden = $('take-warn').hidden = true;
  $('take-msg').textContent = '';
  $('take-ask').textContent = t('Connecting to the other device …', 'Verbinde mit dem anderen Gerät …');
  const hint = setTimeout(() => {
    if (live()) $('take-ask').textContent = t('Still connecting … Does the other device still show the code? If not, show a new one there and scan it.', 'Verbinde noch … Zeigt das andere Gerät den Code noch? Wenn nicht, zeig dort einen neuen und scanne ihn.');
  }, 15000);
  try {
    const pair = await crypto.subtle.generateKey(curve, false, ['deriveBits']);
    const own = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
    await leave(mine.id, b64(own));
    const answer = await waitFor(await channelOf(mine.id, 'key'), live, until);
    clearTimeout(hint);
    if (answer === null) return;
    const theirs = unb64(answer);
    if (b64(await sha(theirs)) !== mine.hash) throw new Error('key');
    const key = await sharedKey(pair.privateKey, theirs, mine.id, TAKE_INFO);
    const digits = await checkCode(join(theirs, own));
    if (!live()) return;
    $('take-code').textContent = digits;
    $('take-ask').textContent = t('Does the other device show this number? Then confirm there.', 'Zeigt das andere Gerät diese Zahl? Dann bestätige dort.');
    const sealed = await waitFor(await channelOf(mine.id, 'pass'), live, until);
    if (sealed === null) return;
    if (sealed === 'no') throw new Error('no');
    const raw = unb64(sealed);
    const pass = JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: raw.slice(0, 12) }, key, raw.slice(12))));
    if (!isKey(pass.root) || !pass_id(pass.root) || typeof pass.name !== 'string') throw new Error('pass');
    if (!live()) return;
    // The player agreed to replace the pass of that moment, not one that came since.
    if (passNow() !== mine.replaces) throw new Error('changed');
    setPass(pass.root, pass.name);
    stopTaking();
  } catch (e) {
    clearTimeout(hint);
    if (!live()) return;
    $('take-ask').textContent = $('take-code').textContent = '';
    $('take-no').textContent = t('Close', 'Schließen');
    $('take-msg').textContent = e.message === 'no' ? t('The other device did not give its pass.', 'Das andere Gerät hat seinen Pass nicht gegeben.')
      : e.message === 'changed' ? t('The pass on this device has changed in the meantime, so it was not replaced. If you still want the other device\u2019s pass, show a new code there.', 'Der Pass auf diesem Gerät hat sich inzwischen geändert und wurde deshalb nicht ersetzt. Willst du den Pass des anderen Geräts trotzdem, zeig dort einen neuen Code.')
      : t('That did not work. Show a new code on the other device and scan again.', 'Das hat nicht geklappt. Zeig auf dem anderen Gerät einen neuen Code und scanne noch einmal.');
  }
}

// --- From another portal ----------------------------------------------------------------
// The browser keeps storage per address, so this page cannot see a pass at another portal.
// It sends the player there instead: a link to that portal's pass page with, after the #, a
// random id, a fresh public key and this portal's address. That page asks, encrypts the pass
// for the key and sends the browser back to exactly the address it named in the question.
// The private key waits in this tab's session storage; an answer nobody here asked for is
// dropped. Neither portal's server sees any of it.

const PORTAL_INFO = 'portal pass hand-over 1 portal';
const ASKED = 'pass.asked';
const TEN_MINUTES = 10 * 60 * 1000;

/// The origin of a portal from what the player typed or a link carries; '' if it is none.
/// Only HTTPS, or this very machine: elsewhere browsers do not offer the cryptography.
export function portalOrigin(text) {
  text = text.trim();
  if (!text) return '';
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(text)) text = (/^(localhost|127\.0\.0\.1)(:|\/|$)/i.test(text) ? 'http://' : 'https://') + text;
  let url; try { url = new URL(text); } catch { return ''; }
  if (url.username || url.password) return '';
  const local = url.hostname === 'localhost' || url.hostname === '127.0.0.1';
  return url.protocol === 'https:' || (url.protocol === 'http:' && local) ? url.origin : '';
}

$('portal-go').onclick = async () => {
  const from = portalOrigin($('portal-address').value);
  $('portal-msg').textContent = '';
  if (!from) { $('portal-msg').textContent = t('That is not the address of a portal.', 'Das ist keine Adresse eines Portals.'); $('portal-address').focus(); return; }
  if (from === location.origin) { $('portal-msg').textContent = t('That is this portal. Type the address of the other one.', 'Das ist dieses Portal. Gib die Adresse des anderen ein.'); return; }
  const replaces = passNow();
  if (replaces && !confirm(t(
    'There already is a pass here. The other portal\u2019s pass will replace it. Without its rescue words the old one cannot be brought back. Go on?',
    'Hier liegt schon ein Pass. Der Pass des anderen Portals wird ihn ersetzen. Ohne seine Rettungswörter lässt sich der alte nicht zurückholen. Weiter?'))) return;
  try {
    const pair = await crypto.subtle.generateKey(curve, true, ['deriveBits']);
    const own = await crypto.subtle.exportKey('raw', pair.publicKey);
    const id = hex(crypto.getRandomValues(new Uint8Array(16)));
    sessionStorage.setItem(ASKED, JSON.stringify({ id, replaces, at: Date.now(), key: await crypto.subtle.exportKey('jwk', pair.privateKey) }));
    location.href = from + '/pass/#ask=' + id + '.' + b64(own) + '.' + b64(new TextEncoder().encode(location.origin));
  } catch { $('portal-msg').textContent = t('This browser cannot do that. Type the rescue words instead.', 'Dieser Browser kann das nicht. Tippe stattdessen die Rettungswörter ein.'); }
};

/// The page was opened by another portal that wants the pass: ask before giving it.
function askToGivePortal(id, key, address) {
  let to = '';
  try { const text = new TextDecoder().decode(unb64(address)); if (portalOrigin(text) === text) to = text; } catch {}
  if (!to || to === location.origin) { draw(); return; }
  const root = passNow();
  giving = { id, key: unb64(key), to, root };
  $('give').hidden = false;
  $('give-title').textContent = t('Give your pass to another portal', 'Deinen Pass an ein anderes Portal geben');
  $('give-code').hidden = true;
  for (const part of ['give-card', 'give-ask', 'give-warn', 'give-go']) $(part).hidden = !root;
  $('give-no').textContent = root ? t('Cancel', 'Abbrechen') : t('Close', 'Schließen');
  $('give-msg').textContent = root ? '' : t(
    'There is no pass here to give to ' + to + '. Is this the browser you played in?',
    'Hier liegt kein Pass, den du an ' + to + ' geben könntest. Ist das der Browser, in dem du gespielt hast?');
  if (root) {
    crest($('give-crest'), root);
    $('give-name').textContent = (get(NAME) || '').trim() ? pass_name(get(NAME)) : t('(no name yet)', '(noch kein Name)');
    $('give-id').textContent = shortId(root);
    $('give-ask').textContent = t('Give this pass to ' + to + '?', 'Diesen Pass an ' + to + ' geben?');
    $('give-warn').textContent = t(
      'Only do this if you have just come from there and trust whoever runs that portal. Its pages can use your pass, and whoever has the pass is you in every game.',
      'Mach das nur, wenn du gerade von dort kommst und dem Betreiber dieses Portals vertraust. Seine Seiten können deinen Pass benutzen, und wer den Pass hat, ist du in jedem Spiel.');
  }
  draw();
}

async function giveToPortal(mine) {
  if (passNow() !== mine.root) { doneGiving(t('The pass here has changed, so nothing was given.', 'Der Pass hier hat sich geändert, deshalb wurde nichts übergeben.')); return; }
  const name = (get(NAME) || '').trim();
  $('give-go').disabled = true;
  try {
    const pair = await crypto.subtle.generateKey(curve, false, ['deriveBits']);
    const own = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey));
    const secret = await sharedKey(pair.privateKey, mine.key, mine.id, PORTAL_INFO);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plain = new TextEncoder().encode(JSON.stringify({ root: mine.root, name }));
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, secret, plain));
    if (giving === mine) location.replace(mine.to + '/pass/#got=' + mine.id + '.' + b64(join(join(own, iv), sealed)));
  } catch {
    if (giving === mine) $('give-msg').textContent = t('That did not work. Go back to the other portal and try again.', 'Das hat nicht geklappt. Geh zurück zum anderen Portal und versuch es noch einmal.');
  }
  $('give-go').disabled = false;
}

/// Back from the other portal with its answer. It counts once, and only if this tab asked.
async function takeFromPortal(id, answer) {
  let asked = null;
  try { asked = JSON.parse(sessionStorage.getItem(ASKED) || 'null'); } catch {}
  draw();
  if (!asked || asked.id !== id) { $('portal-msg').textContent = t('A pass arrived that was not asked for here, so it was not taken. To bring yours, start here.', 'Es kam ein Pass an, nach dem hier nicht gefragt wurde; er wurde nicht übernommen. Um deinen zu holen, fang hier an.'); return; }
  sessionStorage.removeItem(ASKED);
  try {
    if (Date.now() - asked.at > TEN_MINUTES) throw new Error('late');
    const raw = unb64(answer);
    const own = await crypto.subtle.importKey('jwk', asked.key, curve, false, ['deriveBits']);
    const key = await sharedKey(own, raw.slice(0, 65), id, PORTAL_INFO);
    const pass = JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: raw.slice(65, 77) }, key, raw.slice(77))));
    if (!isKey(pass.root) || !pass_id(pass.root) || typeof pass.name !== 'string') throw new Error('pass');
    // The player agreed to replace the pass of that moment, not one that came since.
    if (passNow() !== asked.replaces) throw new Error('changed');
    setPass(pass.root, pass.name);
    $('lead').textContent = t('Your pass is here now. You are this player in every game here that knows the pass.', 'Dein Pass ist jetzt hier. Du bist dieser Spieler in jedem Spiel hier, das den Pass kennt.');
  } catch (e) {
    $('portal-msg').textContent = e.message === 'late' ? t('That took too long. Please try again.', 'Das hat zu lange gedauert. Versuch es bitte noch einmal.')
      : e.message === 'changed' ? t('The pass here has changed in the meantime, so it was not replaced.', 'Der Pass hier hat sich inzwischen geändert und wurde deshalb nicht ersetzt.')
      : t('What arrived was not a pass. Please try again.', 'Was ankam, war kein Pass. Versuch es bitte noch einmal.');
  }
}

/// What the link this page was opened with asks for.
async function fromLink() {
  const m = /^#take=([0-9a-f]{32})\.([A-Za-z0-9_-]{43})$/.exec(location.hash);
  const ask = /^#ask=([0-9a-f]{32})\.([A-Za-z0-9_-]{87})\.([A-Za-z0-9_-]{1,400})$/.exec(location.hash);
  const got = /^#got=([0-9a-f]{32})\.([A-Za-z0-9_-]{1,2000})$/.exec(location.hash);
  if (!m && !ask && !got && !location.hash.startsWith('#give=')) return;
  stopSending(); stopGetting(); taking = giving = null;
  $('take').hidden = $('give').hidden = true;
  if (!m && !ask && !got) return askToGive();
  history.replaceState(null, '', location.pathname);
  if (ask) return askToGivePortal(ask[1], ask[2], ask[3]);
  if (got) return takeFromPortal(got[1], got[2]);
  askToTake(m[1], m[2]);
}
addEventListener('hashchange', fromLink);

// Another tab or a game changed the pass.
addEventListener('storage', e => {
  if (e.key && e.key !== ROOT && e.key !== NAME) return;
  if (taking && !taking.started) askForTaking();
  draw();
});

try {
  await init();
  draw();
  await fromLink();
} catch (e) {
  $('broken').hidden = false;
  $('broken').textContent = t('This browser could not load the pass page.', 'Dieser Browser konnte die Pass-Seite nicht laden.');
}
