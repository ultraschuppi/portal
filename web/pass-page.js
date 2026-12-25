// The pass page: one player for every game behind this portal.
//
// The pass is two entries in this address's local storage, which all the games share:
//   pass.root  the root key, 64 hex digits (what the rescue card holds)
//   pass.name  the player's name (missing while unknown, after taking a rescue card)
// A game that knows the pass uses this player instead of one of its own. Nothing leaves the
// browser: the page only reads and writes that storage.

import init, { pass_id, pass_words, pass_crest, pass_import, pass_name } from './pass.js';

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
$('import-title').textContent = t('Bring your pass from another device', 'Pass von einem anderen Gerät holen');
$('import-note').textContent = t('Type the 24 rescue words, or paste the text of the rescue card\u2019s QR code.', 'Tippe die 24 Rettungswörter ein oder füge den Text aus dem QR-Code der Rettungskarte ein.');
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
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (!key || !key.endsWith('identity.toml')) continue;
      const text = get(key) || '';
      const root = /^\s*root_secret\s*=\s*"([0-9a-fA-F]{64})"/m.exec(text);
      if (root) add('Open World Game', root[1], cardName(text));
    }
  } catch {}
  return list;
}

function crest(canvas, root) {
  const size = canvas.width;
  const px = pass_crest(root, size);
  if (px.length !== size * size * 4) return;
  canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(px), size, size), 0, 0);
}

const shortId = root => (pass_id(root) || '').slice(0, 8).replace(/(.{4})/, '$1 ');

function setPass(root, name) {
  localStorage.setItem(ROOT, root.toLowerCase());
  // A rescue card carries no name: without one the games keep the name they know.
  if ((name || '').trim()) localStorage.setItem(NAME, pass_name(name)); else localStorage.removeItem(NAME);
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
  $('have').hidden = !have; $('none').hidden = !!have; $('forget').hidden = !have;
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
// Another tab or a game changed the pass.
addEventListener('storage', e => { if (!e.key || e.key === ROOT || e.key === NAME) draw(); });

try {
  await init();
  draw();
} catch (e) {
  $('broken').hidden = false;
  $('broken').textContent = t('This browser could not load the pass page.', 'Dieser Browser konnte die Pass-Seite nicht laden.');
}
