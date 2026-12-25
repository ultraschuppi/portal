//! The switch page at `/admin/`: turn the games' services on and off from a phone.
//!
//! It is reachable from the internet, so it has a password (Argon2, set on the server with
//! `portal set-password`) and remembers a signed-in browser by a cookie. The portal itself has
//! no rights: turning a service on or off is `sudo systemctl enable|disable --now <unit>`, and
//! the sudoers file (`portal sudoers`) allows exactly those two commands for the units named
//! in the config.

use crate::{header, send, App, Config};
use argon2::{
    password_hash::{
        rand_core::{OsRng, RngCore},
        PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
    },
    Argon2,
};
use sha2::{Digest, Sha256};
use std::{
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpStream;

pub const MAX_BODY: usize = 1024;
const COOKIE: &str = "portal_admin";
const SESSION_SECS: u64 = 365 * 24 * 3600;
const MIN_PASSWORD: usize = 8;
const JSON: &str = "application/json";
/// Nothing but this page's own inline script and style, and requests back to the portal.
const GUARD: &str = "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
connect-src 'self'; img-src 'self' data:; manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n\
X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n";

/// Wrong passwords slow the next attempt down, for everybody: the portal sees no sender address.
#[derive(Default)]
pub struct Throttle {
    fails: u32,
    until: Option<Instant>,
}

impl Throttle {
    fn wait(&self) -> u64 {
        match self.until {
            Some(t) if t > Instant::now() => (t - Instant::now()).as_secs() + 1,
            _ => 0,
        }
    }

    fn failed(&mut self) {
        self.fails += 1;
        // Two free mistakes, then 2 s, 4 s, 8 s … up to five minutes.
        if self.fails > 2 {
            let secs = 1u64 << (self.fails - 2).min(9);
            self.until = Some(Instant::now() + Duration::from_secs(secs.min(300)));
        }
    }
}

fn hash_file(cfg: &Config) -> PathBuf {
    cfg.data.join("admin.hash")
}
fn sessions_file(cfg: &Config) -> PathBuf {
    cfg.data.join("sessions")
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Sign-ins are kept as the hash of the cookie and the time they end, one a line.
fn sessions(cfg: &Config) -> Vec<(String, u64)> {
    let text = std::fs::read_to_string(sessions_file(cfg)).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (h, t) = l.split_once(' ')?;
            Some((h.to_string(), t.parse().ok()?))
        })
        .filter(|(_, t)| *t > now())
        .collect()
}

fn write_private(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn save_sessions(cfg: &Config, list: &[(String, u64)]) -> io::Result<()> {
    let text: String = list.iter().map(|(h, t)| format!("{h} {t}\n")).collect();
    write_private(&sessions_file(cfg), &text)
}

fn cookie(head: &str) -> Option<&str> {
    header(head, "cookie")?.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

fn signed_in(cfg: &Config, head: &str) -> bool {
    let Some(token) = cookie(head) else { return false };
    let hash = hex(&Sha256::digest(token.as_bytes()));
    sessions(cfg).iter().any(|(h, _)| *h == hash)
}

/// A request that changes something has to come from the portal's own pages.
fn own_origin(head: &str) -> bool {
    match (header(head, "origin"), header(head, "host")) {
        (Some(o), Some(h)) => o.split_once("://").map(|(_, rest)| rest) == Some(h),
        (None, _) => true,
        _ => false,
    }
}

fn systemctl() -> &'static str {
    if Path::new("/bin/systemctl").exists() {
        "/bin/systemctl"
    } else {
        "/usr/bin/systemctl"
    }
}

fn unit(service: &str) -> String {
    if service.contains('.') {
        service.to_string()
    } else {
        format!("{service}.service")
    }
}

/// One answer line per unit; a unit systemd says nothing about is "unknown".
fn ask(what: &str, units: &[String]) -> Vec<String> {
    let out = Command::new(systemctl()).arg(what).args(units).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut lines = text.lines().map(str::trim);
    units.iter().map(|_| lines.next().unwrap_or("unknown").to_string()).collect()
}

fn turn(service: &str, on: bool) -> Result<(), String> {
    let verb = if on { "enable" } else { "disable" };
    let out = Command::new("sudo")
        .args(["-n", systemctl(), verb, "--now", &unit(service)])
        .output()
        .map_err(|e| format!("sudo: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// The sudoers file that lets the portal's user switch the configured services, nothing else.
pub fn sudoers(cfg: &Config) -> String {
    let mut commands = Vec::new();
    for s in cfg.games.iter().filter_map(|g| g.service.as_deref()) {
        for verb in ["enable", "disable"] {
            commands.push(format!("{} {verb} --now {}", systemctl(), unit(s)));
        }
    }
    let mut out = String::from("# Written by portal's install.sh from the games' `service` entries. Do not edit.\n");
    if !commands.is_empty() {
        out.push_str(&format!("portal ALL=(root) NOPASSWD: {}\n", commands.join(", ")));
    }
    out
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '<' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

async fn state(app: &App, cfg: &Config) -> String {
    let games: Vec<_> = cfg.games.iter().filter(|g| g.backend.is_some()).collect();
    let units: Vec<String> = games.iter().filter_map(|g| g.service.as_deref()).map(unit).collect();
    let (active, enabled) = tokio::task::spawn_blocking(move || (ask("is-active", &units), ask("is-enabled", &units)))
        .await
        .unwrap_or_default();
    let mut n = 0;
    let rows: Vec<String> = games
        .iter()
        .map(|g| {
            let switch = match &g.service {
                Some(_) => {
                    n += 1;
                    format!(
                        "\"state\":{},\"enabled\":{}",
                        quote(active.get(n - 1).map(String::as_str).unwrap_or("unknown")),
                        enabled.get(n - 1).map(|e| e == "enabled").unwrap_or(false)
                    )
                }
                None => "\"state\":null,\"enabled\":null".to_string(),
            };
            format!(
                "{{\"path\":{},\"name\":{},{switch},\"players\":{}}}",
                quote(g.path.as_deref().unwrap_or("")),
                quote(&g.name),
                app.players(g.backend.as_deref().unwrap_or(""))
            )
        })
        .collect();
    format!("{{\"title\":{},\"games\":[{}]}}", quote(&cfg.title), rows.join(","))
}

async fn login(app: &App, cfg: &Config, body: &[u8]) -> (&'static str, String, String) {
    let Ok(stored) = std::fs::read_to_string(hash_file(cfg)) else {
        return ("409 Conflict", String::new(), "{\"setup\":true}".into());
    };
    // One attempt at a time, so guessing in parallel gains nothing.
    let mut throttle = app.logins.lock().await;
    let wait = throttle.wait();
    if wait > 0 {
        return ("429 Too Many Requests", format!("Retry-After: {wait}\r\n"), format!("{{\"wait\":{wait}}}"));
    }
    let password = body.to_vec();
    let good = tokio::task::spawn_blocking(move || {
        PasswordHash::new(stored.trim()).map(|h| Argon2::default().verify_password(&password, &h).is_ok()).unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    if !good {
        throttle.failed();
        return ("403 Forbidden", String::new(), format!("{{\"wait\":{}}}", throttle.wait()));
    }
    *throttle = Throttle::default();
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = hex(&raw);
    let mut list = sessions(cfg);
    list.push((hex(&Sha256::digest(token.as_bytes())), now() + SESSION_SECS));
    if save_sessions(cfg, &list).is_err() {
        return ("500 Internal Server Error", String::new(), "{\"error\":\"cannot store the sign-in\"}".into());
    }
    let set = format!("Set-Cookie: {COOKIE}={token}; Path=/admin; Max-Age={SESSION_SECS}; HttpOnly; Secure; SameSite=Strict\r\n");
    ("200 OK", set, "{}".into())
}

pub async fn handle(c: &mut TcpStream, app: &App, cfg: &Config, method: &str, sub: &str, head: &str, body: &[u8]) -> io::Result<()> {
    let head_only = method == "HEAD";
    let json = |status: &'static str, extra: String, body: String| (status, JSON, extra, body);
    let (status, kind, extra, text) = match (method, sub) {
        ("GET" | "HEAD", "/") => ("200 OK", "text/html; charset=utf-8", GUARD.to_string(), PAGE.to_string()),
        ("GET" | "HEAD", "/manifest.webmanifest") => ("200 OK", "application/manifest+json", String::new(), MANIFEST.to_string()),
        ("GET" | "HEAD", "/icon.svg") => ("200 OK", "image/svg+xml", String::new(), ICON.to_string()),
        ("GET", "/state") => {
            if signed_in(cfg, head) {
                json("200 OK", String::new(), state(app, cfg).await)
            } else {
                let setup = !hash_file(cfg).exists();
                json("401 Unauthorized", String::new(), format!("{{\"setup\":{setup}}}"))
            }
        }
        ("POST", _) if !own_origin(head) => json("403 Forbidden", String::new(), "{}".into()),
        ("POST", "/login") => {
            let (status, extra, text) = login(app, cfg, body).await;
            json(status, extra, text)
        }
        ("POST", "/logout") => {
            if let Some(token) = cookie(head) {
                let hash = hex(&Sha256::digest(token.as_bytes()));
                let list: Vec<_> = sessions(cfg).into_iter().filter(|(h, _)| *h != hash).collect();
                let _ = save_sessions(cfg, &list);
            }
            let clear = format!("Set-Cookie: {COOKIE}=; Path=/admin; Max-Age=0; HttpOnly; Secure; SameSite=Strict\r\n");
            json("200 OK", clear, "{}".into())
        }
        ("POST", s) if s.starts_with("/switch/") => {
            let mut parts = s["/switch/".len()..].split('/');
            let (game, on) = (parts.next().unwrap_or(""), parts.next());
            let service = cfg.games.iter().find(|g| g.path.as_deref() == Some(game)).and_then(|g| g.service.clone());
            match (signed_in(cfg, head), service, on) {
                (false, _, _) => json("401 Unauthorized", String::new(), "{\"setup\":false}".into()),
                (true, Some(service), Some(on @ ("on" | "off"))) => {
                    let on = on == "on";
                    eprintln!("switch: {service} {}", if on { "on" } else { "off" });
                    match tokio::task::spawn_blocking(move || turn(&service, on)).await {
                        Ok(Ok(())) => json("200 OK", String::new(), state(app, cfg).await),
                        Ok(Err(e)) => {
                            eprintln!("switch failed: {e}");
                            json("500 Internal Server Error", String::new(), format!("{{\"error\":{}}}", quote(&e)))
                        }
                        Err(_) => json("500 Internal Server Error", String::new(), "{\"error\":\"\"}".into()),
                    }
                }
                _ => json("404 Not Found", String::new(), "{}".into()),
            }
        }
        _ => json("404 Not Found", String::new(), "{}".into()),
    };
    send(c, status, kind, &extra, text.as_bytes(), head_only).await
}

/// `portal set-password`: asks twice, stores the hash, and ends every sign-in.
pub fn set_password(cfg: &Config) -> i32 {
    // At a terminal the password is typed unseen; a script pipes it in, twice, a line each.
    let typed = std::io::stdin().is_terminal();
    let ask = |prompt: &str| {
        if typed {
            return rpassword::prompt_password(prompt).unwrap_or_default();
        }
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    let first = ask("New password for the switch page: ");
    if first.chars().count() < MIN_PASSWORD {
        eprintln!("At least {MIN_PASSWORD} characters, please. Nothing changed.");
        return 1;
    }
    if first != ask("Once more: ") {
        eprintln!("The two do not match. Nothing changed.");
        return 1;
    }
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(first.as_bytes(), &salt) else {
        eprintln!("Could not hash the password.");
        return 1;
    };
    if let Err(e) = write_private(&hash_file(cfg), &format!("{hash}\n")).and_then(|_| save_sessions(cfg, &[])) {
        eprintln!("Cannot write to {}: {e}\nRun it as the portal's user: sudo -u portal portal set-password", cfg.data.display());
        return 1;
    }
    println!("Password set. Every phone has to sign in again.");
    0
}

const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" rx="112" fill="#10161f"/><rect x="96" y="176" width="320" height="160" rx="80" fill="#2f9e6a"/><circle cx="336" cy="256" r="56" fill="#f2f0ea"/></svg>"##;

const MANIFEST: &str = r##"{"name":"Games on/off","short_name":"Games","start_url":"/admin/","scope":"/admin/","display":"standalone","background_color":"#10161f","theme_color":"#10161f","icons":[{"src":"icon.svg","sizes":"any","type":"image/svg+xml","purpose":"any"}]}"##;

const PAGE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex">
<meta name="theme-color" content="#10161f">
<title>Games on/off</title>
<link rel="manifest" href="manifest.webmanifest">
<link rel="icon" href="icon.svg" type="image/svg+xml">
<style>
  :root { color-scheme: dark; }
  html, body { margin: 0; min-height: 100%; background: #10161f; color: #e8e6df;
    font: 17px/1.45 "Segoe UI", system-ui, sans-serif; }
  main { max-width: 30rem; margin: 0 auto; padding: 1.6rem 1.1rem 3rem; }
  h1 { margin: 0 0 1.2rem; font-size: 1.5rem; }
  [hidden] { display: none !important; }
  .row { display: flex; align-items: center; gap: 1rem; padding: .9rem 1rem; margin-bottom: .7rem;
    background: #182230; border: 1px solid #263445; border-radius: .8rem; }
  .row .text { flex: 1; min-width: 0; }
  .row b { display: block; font-size: 1.15rem; }
  .row small { color: #9aa7b6; }
  .row small.on { color: #7fd6a4; }
  .row small.bad { color: #f0b0a8; }
  .switch { position: relative; flex: none; width: 3.6rem; height: 2.1rem; }
  .switch input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: pointer; }
  .switch span { position: absolute; inset: 0; border-radius: 2rem; background: #3a4656; transition: background .15s; pointer-events: none; }
  .switch span::after { content: ""; position: absolute; top: .2rem; left: .2rem; width: 1.7rem; height: 1.7rem;
    border-radius: 50%; background: #f2f0ea; transition: transform .15s; }
  .switch input:checked + span { background: #2f9e6a; }
  .switch input:checked + span::after { transform: translateX(1.5rem); }
  .switch input:disabled + span { opacity: .45; }
  .switch input:focus-visible + span { outline: 3px solid #9cc4ee; outline-offset: 2px; }
  form { display: grid; gap: .8rem; }
  input[type=password] { font: inherit; padding: .7rem .8rem; border-radius: .6rem; border: 1px solid #3a4656;
    background: #0c1118; color: inherit; }
  button { font: inherit; font-weight: 600; padding: .7rem 1rem; border-radius: .6rem; border: 0;
    background: #2f9e6a; color: #06140d; cursor: pointer; }
  button.quiet { background: none; color: #9cc4ee; font-weight: 400; padding: .4rem 0; }
  p.note { color: #9aa7b6; }
  p.bad { color: #f0b0a8; min-height: 1.4em; margin: .2rem 0 0; }
  code { background: #0c1118; padding: .15rem .4rem; border-radius: .3rem; font-size: .9em; word-break: break-all; }
  footer { margin-top: 1.6rem; display: flex; justify-content: space-between; align-items: center; }
  a { color: #9cc4ee; }
</style>
</head>
<body>
<main>
  <h1 id="title"></h1>
  <section id="setup" hidden>
    <p class="note" id="setup-text"></p>
    <p><code>sudo -u portal /opt/portal/portal set-password</code></p>
  </section>
  <form id="login" hidden>
    <input type="text" name="username" value="portal" autocomplete="username" hidden>
    <input type="password" id="password" autocomplete="current-password" required>
    <button id="login-go"></button>
    <p class="bad" id="login-msg"></p>
  </form>
  <section id="games" hidden>
    <div id="rows"></div>
    <p class="bad" id="msg"></p>
    <footer><a href="/" id="front"></a><button class="quiet" id="logout"></button></footer>
  </section>
</main>
<script>
const de = (navigator.language || 'en').toLowerCase().startsWith('de');
const t = (en, d) => de ? d : en;
const $ = id => document.getElementById(id);
document.documentElement.lang = de ? 'de' : 'en';
document.title = t('Games on/off', 'Spiele an/aus');
$('title').textContent = document.title;
$('setup-text').textContent = t('No password has been set yet. Run this on the server:', 'Es ist noch kein Passwort gesetzt. Führe das auf dem Server aus:');
$('password').placeholder = t('Password', 'Passwort');
$('login-go').textContent = t('Sign in', 'Anmelden');
$('front').textContent = t('All games', 'Alle Spiele');
$('logout').textContent = t('Sign out', 'Abmelden');

let busy = null;       // path of the game being switched
let busyOn = false;    // and what it is switched to
function show(which) { for (const id of ['setup', 'login', 'games']) $(id).hidden = id !== which; }

function words(g) {
  if (g.state === null) return [t('no switch: no service named', 'kein Schalter: kein Dienst eingetragen'), ''];
  if (busy === g.path) return [t('switching…', 'schaltet…'), ''];
  const players = g.players === 1 ? t('1 player connected', '1 Spieler verbunden') : t(g.players + ' players connected', g.players + ' Spieler verbunden');
  if (g.state === 'active') return [g.players ? players : t('on, nobody connected', 'an, niemand verbunden'), 'on'];
  if (g.state === 'failed') return [t('stopped with an error', 'mit Fehler beendet'), 'bad'];
  if (g.state === 'activating') return [t('starting…', 'startet…'), ''];
  if (g.state === 'deactivating') return [t('stopping…', 'stoppt…'), ''];
  return [t('off', 'aus'), ''];
}

function draw(data) {
  show('games');
  const rows = $('rows');
  rows.textContent = '';
  for (const g of data.games) {
    const row = document.createElement('div'); row.className = 'row';
    const text = document.createElement('div'); text.className = 'text';
    const name = document.createElement('b'); name.textContent = g.name;
    const info = document.createElement('small'); const [w, cls] = words(g); info.textContent = w; info.className = cls;
    text.append(name, info); row.append(text);
    if (g.state !== null) {
      const label = document.createElement('label'); label.className = 'switch';
      const box = document.createElement('input'); box.type = 'checkbox';
      box.checked = busy === g.path ? busyOn : (g.state === 'active' || g.state === 'activating');
      box.disabled = busy !== null;
      box.setAttribute('aria-label', g.name);
      box.onchange = () => flip(g, box.checked);
      label.append(box, document.createElement('span')); row.append(label);
    }
    rows.append(row);
  }
}

let last = null, seen = '';
async function load() {
  if (busy !== null) return;
  let r;
  try { r = await fetch('state', { cache: 'no-store' }); } catch { return; }
  if (r.status === 401) { const d = await r.json(); show(d.setup ? 'setup' : 'login'); return; }
  if (!r.ok) return;
  const text = await r.text();
  if (text === seen && !$('games').hidden) return;   // nothing new: leave the switches alone
  seen = text; last = JSON.parse(text); draw(last);
}

async function flip(g, on) {
  if (!on && g.players > 0 && !confirm(t('Somebody is playing ' + g.name + '. Switch it off anyway?', 'In ' + g.name + ' spielt gerade jemand. Trotzdem ausschalten?'))) { draw(last); return; }
  busy = g.path; busyOn = on; $('msg').textContent = ''; draw(last);
  try {
    const r = await fetch('switch/' + encodeURIComponent(g.path) + '/' + (on ? 'on' : 'off'), { method: 'POST' });
    const d = await r.json();
    if (r.ok) { last = d; seen = ''; }
    else if (r.status === 401) { busy = null; show('login'); return; }
    else $('msg').textContent = t('That did not work', 'Das hat nicht geklappt') + (d.error ? ': ' + d.error : '.');
  } catch { $('msg').textContent = t('The server did not answer.', 'Der Server hat nicht geantwortet.'); }
  busy = null; draw(last); load();
}

$('login').onsubmit = async e => {
  e.preventDefault();
  $('login-go').disabled = true; $('login-msg').textContent = '';
  let r, d = {};
  try { r = await fetch('login', { method: 'POST', body: $('password').value }); d = await r.json(); } catch {}
  $('login-go').disabled = false;
  if (r && r.ok) { $('password').value = ''; load(); return; }
  if (r && r.status === 409) { show('setup'); return; }
  const wait = d.wait ? t(' Wait ' + d.wait + ' s.', ' Warte ' + d.wait + ' s.') : '';
  $('login-msg').textContent = !r ? t('The server did not answer.', 'Der Server hat nicht geantwortet.')
    : r.status === 429 ? t('Too many attempts.', 'Zu viele Versuche.') + wait
    : t('Wrong password.', 'Falsches Passwort.') + wait;
};
$('logout').onclick = async () => { try { await fetch('logout', { method: 'POST' }); } catch {} load(); };

load();
setInterval(() => { if (!document.hidden) load(); }, 5000);
document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_and_origins() {
        let head = "GET /admin/state HTTP/1.1\r\nHost: pi.example:8443\r\nCookie: a=b; portal_admin=abc123; c=d\r\nOrigin: https://pi.example:8443\r\n\r\n";
        assert_eq!(cookie(head), Some("abc123"));
        assert!(own_origin(head));
        assert!(!own_origin("POST /admin/login HTTP/1.1\r\nHost: pi.example:8443\r\nOrigin: https://evil.example\r\n\r\n"));
        assert_eq!(cookie("GET / HTTP/1.1\r\nCookie: portal_admin_x=1\r\n\r\n"), None);
    }

    #[test]
    fn sudoers_names_only_the_games_units() {
        let cfg: Config = toml::from_str(
            "[[game]]\nname='a'\npath='a'\nbackend='h:1'\nservice='game-a'\n[[game]]\nname='b'\npath='b'\nbackend='h:2'",
        )
        .unwrap();
        let text = sudoers(&cfg);
        assert!(text.contains("enable --now game-a.service, "));
        assert!(text.contains("disable --now game-a.service\n"));
        assert_eq!(text.matches("systemctl").count(), 2);
    }

    #[test]
    fn throttle_grows() {
        let mut t = Throttle::default();
        t.failed();
        t.failed();
        assert_eq!(t.wait(), 0);
        t.failed();
        assert!(t.wait() >= 2);
        for _ in 0..20 {
            t.failed();
        }
        assert!(t.wait() <= 301);
    }

    #[test]
    fn json_strings() {
        assert_eq!(quote("a\"b\\c</script>\n"), "\"a\\\"b\\\\c\\u003c/script>\\u000a\"");
    }
}
