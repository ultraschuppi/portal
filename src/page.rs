//! The front page and the small message pages, in English and German (the browser decides).

use crate::{Config, Game};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};

/// Where the portal's source lives; the front page links to it.
const SOURCE: &str = "https://github.com/ultraschuppi/portal";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// A string as a JavaScript literal inside an inline script.
fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}') => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn color(g: &Game) -> &str {
    match g.color.as_deref() {
        Some(c) if c.starts_with('#') && matches!(c.len(), 4 | 7) && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) => c,
        _ => "#7aa2c8",
    }
}

/// Both languages are in the page; the script in `SHELL` shows the browser's.
fn both(en: &str, de: &str) -> String {
    let de = if de.is_empty() { en } else { de };
    let en = if en.is_empty() { de } else { en };
    format!("<span lang=\"en\">{}</span><span lang=\"de\">{}</span>", esc(en), esc(de))
}

async fn runs(backend: &str) -> bool {
    matches!(timeout(Duration::from_millis(400), TcpStream::connect(backend)).await, Ok(Ok(_)))
}

fn shell(cfg: &Config, head: &str, body: &str) -> String {
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>{title}</title>
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Crect width='16' height='16' rx='4' fill='%23182230'/%3E%3Cpath d='M4 6h8v5H4z' fill='%23f58c33'/%3E%3C/svg%3E">
<script>
{head}document.documentElement.lang = (navigator.language || 'en').toLowerCase().startsWith('de') ? 'de' : 'en';
if (document.documentElement.lang === 'de') document.title = {title_de};
</script>
<style>
  :root {{ color-scheme: dark; }}
  html, body {{ margin: 0; min-height: 100%; background: #10161f; color: #e8e6df;
    font: 17px/1.45 "Segoe UI", system-ui, sans-serif; }}
  html[lang=en] span[lang=de], html[lang=de] span[lang=en] {{ display: none; }}
  main {{ max-width: 46rem; margin: 0 auto; padding: 2.5rem 1.2rem 3rem; }}
  h1 {{ margin: 0 0 .2rem; font-size: 2rem; letter-spacing: .01em; }}
  p.sub {{ margin: 0 0 1.8rem; color: #9aa7b6; }}
  ul {{ list-style: none; margin: 0; padding: 0; display: grid; gap: .9rem;
    grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr)); }}
  a.card {{ display: block; height: 100%; box-sizing: border-box; padding: 1.1rem 1.2rem 1.2rem;
    background: #182230; border: 1px solid #263445; border-left: 6px solid var(--c);
    border-radius: .8rem; color: inherit; text-decoration: none;
    transition: transform .12s, border-color .12s, background .12s; }}
  a.card:hover, a.card:focus-visible {{ transform: translateY(-2px); background: #1d2a3b;
    border-color: var(--c); outline: none; }}
  a.card h2 {{ margin: 0 0 .25rem; font-size: 1.25rem; }}
  a.card p {{ margin: 0; color: #b4bfcc; font-size: .95rem; }}
  .off {{ display: inline-block; margin-top: .6rem; padding: .05rem .55rem; border-radius: 1rem;
    background: #3a2a2a; color: #f0b0a8; font-size: .8rem; }}
  a.back {{ color: #9cc4ee; }}
  a.pass {{ float: right; margin-top: .5rem; padding: .3rem .8rem; border: 1px solid #263445; border-radius: 2rem;
    color: #9cc4ee; text-decoration: none; font-size: .95rem; }}
  a.pass:hover, a.pass:focus-visible {{ border-color: #9cc4ee; outline: none; }}
  footer {{ margin-top: 2.5rem; color: #6f7d8d; font-size: .85rem; }}
  footer a {{ color: #9aa7b6; }}
</style>
</head>
<body>
<main>
{body}
</main>
</body>
</html>
"##,
        title = esc(&cfg.title),
        title_de = js_string(cfg.title_de.as_deref().unwrap_or(&cfg.title)),
    )
}

pub async fn front(cfg: &Config) -> String {
    // A link from before the portal carries only its key, after the #: it goes to its game.
    let head = match cfg.games.iter().find(|g| g.hash_links).and_then(|g| g.path.as_deref()) {
        Some(p) => format!("if (location.hash.length > 1) location.replace('/{p}/' + location.hash);\n"),
        None => String::new(),
    };
    let mut cards = String::new();
    for g in &cfg.games {
        let (href, up) = match (&g.path, &g.backend, &g.url) {
            (Some(p), Some(b), _) => (format!("/{p}/"), runs(b).await),
            (_, _, Some(u)) => (u.clone(), true),
            _ => continue,
        };
        let off = if up { String::new() } else { format!("<span class=\"off\">{}</span>", both("not running right now", "läuft gerade nicht")) };
        cards.push_str(&format!(
            "<li><a class=\"card\" style=\"--c:{}\" href=\"{}\"><h2>{}</h2><p>{}</p>{off}</a></li>\n",
            color(g),
            esc(&href),
            esc(&g.name),
            both(&g.en, &g.de),
        ));
    }
    // The pass link names the player when this browser has a pass (see pass.rs).
    let body = format!(
        "<a class=\"pass\" id=\"pass\" href=\"/pass/\">{}</a>\n<h1>{}</h1>\n<p class=\"sub\">{}</p>\n<ul>\n{cards}</ul>\n\
         <footer>{} <a href=\"{SOURCE}\" rel=\"noopener\">portal</a></footer>\n\
         <script>try {{ const n = localStorage.getItem('pass.name'); if (localStorage.getItem('pass.root') && n) \
         document.getElementById('pass').textContent = n; }} catch {{}}</script>",
        both("Your pass", "Dein Pass"),
        both(&cfg.title, cfg.title_de.as_deref().unwrap_or("")),
        both("Pick a game.", "Such dir ein Spiel aus."),
        both("Open source, made with", "Open Source, läuft mit"),
    );
    shell(cfg, &head, &body)
}

pub fn message(cfg: &Config, en: &str, de: &str) -> String {
    let body = format!(
        "<h1>{}</h1>\n<p class=\"sub\">{}</p>\n<p><a class=\"back\" href=\"/\">{}</a></p>",
        both(&cfg.title, cfg.title_de.as_deref().unwrap_or("")),
        both(en, de),
        both("All games", "Alle Spiele"),
    );
    shell(cfg, "", &body)
}
