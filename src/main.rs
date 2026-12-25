//! portal: one public port, many games.
//!
//! Tailscale Funnel gives a machine three public ports. This program sits behind one of them,
//! shows a front page with every game and hands `/<path>/…` to the game listed under that path
//! (prefix removed, WebSockets included). A new game is one more `[[game]]` in the config file,
//! which is read again whenever it changes.
//!
//! The proxy works on bytes: it reads the request head, picks the game, rewrites the request
//! line and then copies both directions until the game closes. Ordinary requests are sent with
//! `Connection: close`, so every connection carries exactly one request and nothing after the
//! head has to be understood.

mod page;

use serde::Deserialize;
use std::{
    io,
    path::PathBuf,
    sync::{Arc, RwLock},
    time::{Duration, SystemTime},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const MAX_HEAD: usize = 64 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Deserialize, Debug)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default, rename = "game")]
    pub games: Vec<Game>,
}

#[derive(Deserialize, Debug)]
pub struct Game {
    pub name: String,
    /// One line about the game, English and German.
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub de: String,
    /// The game is served below `/<path>/`.
    pub path: Option<String>,
    /// Where the game listens, `host:port`.
    pub backend: Option<String>,
    /// A game that lives at another address: listed on the page, not proxied.
    pub url: Option<String>,
    /// Requests that match no game go here: for a game that insists on addresses below `/`.
    #[serde(default)]
    pub fallback: bool,
    /// Links of the form `/#…` that were handed out before the portal belong to this game.
    #[serde(default)]
    pub hash_links: bool,
    /// Accent colour of its card, `#rrggbb`.
    pub color: Option<String>,
}

fn default_listen() -> String {
    "127.0.0.1:8790".into()
}
fn default_title() -> String {
    "Games".into()
}

impl Config {
    fn load(path: &PathBuf) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let cfg: Config = toml::from_str(&text).map_err(|e| e.to_string())?;
        cfg.check()?;
        Ok(cfg)
    }

    fn check(&self) -> Result<(), String> {
        let mut seen = Vec::new();
        for g in &self.games {
            match (&g.path, &g.backend, &g.url) {
                (Some(p), Some(_), None) => {
                    let ok = !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
                    if !ok {
                        return Err(format!("{}: path may hold a-z, 0-9 and - only", g.name));
                    }
                    if seen.contains(&p) {
                        return Err(format!("path {p} is used twice"));
                    }
                    seen.push(p);
                }
                (None, None, Some(_)) if !g.fallback && !g.hash_links => {}
                _ => return Err(format!("{}: give either path and backend, or url alone", g.name)),
            }
        }
        if self.games.iter().filter(|g| g.fallback).count() > 1 {
            return Err("only one game can be the fallback".into());
        }
        if self.games.iter().filter(|g| g.hash_links).count() > 1 {
            return Err("only one game can own the old /#… links".into());
        }
        Ok(())
    }
}

type Shared = Arc<RwLock<Arc<Config>>>;

#[derive(Debug, PartialEq)]
enum Route<'a> {
    Page,
    /// `/game` has to become `/game/`, or the game's relative addresses point beside it.
    Slash(&'a str),
    /// Backend, the path the game sees, and the prefix that was removed.
    Proxy(&'a str, &'a str, String),
    NotFound,
}

fn route<'a>(cfg: &'a Config, method: &str, path: &'a str) -> Route<'a> {
    if path == "/" && matches!(method, "GET" | "HEAD") {
        return Route::Page;
    }
    let rest = &path[1..];
    let (seg, tail) = match rest.find('/') {
        Some(i) => (&rest[..i], Some(&rest[i..])),
        None => (rest, None),
    };
    for g in &cfg.games {
        if let (Some(p), Some(b)) = (&g.path, &g.backend) {
            if p == seg {
                return match tail {
                    Some(t) => Route::Proxy(b, t, format!("/{p}")),
                    None => Route::Slash(p),
                };
            }
        }
    }
    match cfg.games.iter().find(|g| g.fallback).and_then(|g| g.backend.as_deref()) {
        Some(b) => Route::Proxy(b, path, String::new()),
        None => Route::NotFound,
    }
}

/// The head as the game gets it: new request line, one request per connection unless the
/// client asks to switch protocols (WebSocket), and the removed prefix as a header.
fn rewrite(head: &str, target: &str, prefix: &str) -> Option<String> {
    let mut lines = head.trim_end_matches("\r\n").split("\r\n");
    let mut first = lines.next()?.splitn(3, ' ');
    let (method, _, version) = (first.next()?, first.next()?, first.next()?);
    let headers: Vec<&str> = lines.collect();
    let name = |l: &str| l.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
    let upgrade = headers.iter().any(|l| name(l) == "upgrade");
    let mut out = format!("{method} {target} {version}\r\n");
    for l in headers {
        let n = name(l);
        if n == "x-forwarded-prefix" || (!upgrade && matches!(n.as_str(), "connection" | "keep-alive" | "proxy-connection")) {
            continue;
        }
        out.push_str(l);
        out.push_str("\r\n");
    }
    if !prefix.is_empty() {
        out.push_str(&format!("X-Forwarded-Prefix: {prefix}\r\n"));
    }
    if !upgrade {
        out.push_str("Connection: close\r\n");
    }
    out.push_str("\r\n");
    Some(out)
}

async fn reply(c: &mut TcpStream, status: &str, extra: &str, body: &str, head_only: bool) -> io::Result<()> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    );
    if !head_only {
        out.push_str(body);
    }
    c.write_all(out.as_bytes()).await?;
    c.shutdown().await
}

async fn serve(mut client: TcpStream, shared: Shared) -> io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if buf.len() > MAX_HEAD {
            return reply(&mut client, "431 Request Header Fields Too Large", "", "", false).await;
        }
        match timeout(HEAD_TIMEOUT, client.read_buf(&mut buf)).await {
            Ok(Ok(0)) | Err(_) => return Ok(()),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return Err(e),
        }
    };
    let bad = "400 Bad Request";
    let Ok(head) = std::str::from_utf8(&buf[..head_end]) else {
        return reply(&mut client, bad, "", "", false).await;
    };
    let mut first = head.split("\r\n").next().unwrap_or("").splitn(3, ' ');
    let (Some(method), Some(target), Some(_)) = (first.next(), first.next(), first.next()) else {
        return reply(&mut client, bad, "", "", false).await;
    };
    if !target.starts_with('/') {
        return reply(&mut client, bad, "", "", false).await;
    }
    let (path, query) = match target.find('?') {
        Some(i) => (&target[..i], &target[i..]),
        None => (target, ""),
    };
    let head_only = method == "HEAD";
    let cfg = shared.read().unwrap().clone();

    let (backend, new_head) = match route(&cfg, method, path) {
        Route::Page => {
            let body = page::front(&cfg).await;
            return reply(&mut client, "200 OK", "", &body, head_only).await;
        }
        Route::Slash(p) => {
            let extra = format!("Location: /{p}/{query}\r\n");
            return reply(&mut client, "308 Permanent Redirect", &extra, "", head_only).await;
        }
        Route::NotFound => {
            let body = page::message(&cfg, "There is nothing here.", "Hier gibt es nichts.");
            return reply(&mut client, "404 Not Found", "", &body, head_only).await;
        }
        Route::Proxy(backend, rest, prefix) => match rewrite(head, &format!("{rest}{query}"), &prefix) {
            Some(h) => (backend, h),
            None => return reply(&mut client, bad, "", "", false).await,
        },
    };

    let mut game = match timeout(CONNECT_TIMEOUT, TcpStream::connect(backend)).await {
        Ok(Ok(s)) => s,
        _ => {
            let body = page::message(&cfg, "This game is not running right now.", "Dieses Spiel läuft gerade nicht.");
            return reply(&mut client, "502 Bad Gateway", "", &body, head_only).await;
        }
    };
    let _ = game.set_nodelay(true);
    let _ = client.set_nodelay(true);
    game.write_all(new_head.as_bytes()).await?;
    game.write_all(&buf[head_end..]).await?;

    // The exchange is over when the game has said everything; a client that stops sending
    // only closes the game's reading side.
    let (mut cr, mut cw) = client.split();
    let (mut gr, mut gw) = game.split();
    let up = async {
        let _ = tokio::io::copy(&mut cr, &mut gw).await;
        let _ = gw.shutdown().await;
        std::future::pending::<()>().await
    };
    let down = tokio::io::copy(&mut gr, &mut cw);
    tokio::select! {
        _ = up => {}
        _ = down => {}
    }
    let _ = cw.shutdown().await;
    Ok(())
}

/// Reads the config again when the file changes; a broken file keeps the last good one.
async fn watch(path: PathBuf, shared: Shared) {
    let stamp = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut last = stamp(&path);
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let now = stamp(&path);
        if now == last {
            continue;
        }
        last = now;
        match Config::load(&path) {
            Ok(cfg) => {
                eprintln!("config read again: {} games", cfg.games.len());
                *shared.write().unwrap() = Arc::new(cfg);
            }
            Err(e) => eprintln!("config not taken, keeping the last one: {e}"),
        }
    }
}

#[tokio::main]
async fn main() {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("--help" | "-h")) {
        println!("portal [config file]   (default: $PORTAL_CONFIG or /etc/portal/games.toml)");
        return;
    }
    let path: PathBuf = arg
        .or_else(|| std::env::var("PORTAL_CONFIG").ok())
        .unwrap_or_else(|| "/etc/portal/games.toml".into())
        .into();
    let cfg = match Config::load(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("portal: {e}");
            std::process::exit(2);
        }
    };
    let listener = match TcpListener::bind(&cfg.listen).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("portal: cannot listen on {}: {e}", cfg.listen);
            std::process::exit(1);
        }
    };
    eprintln!("portal listens on {} with {} games ({})", cfg.listen, cfg.games.len(), path.display());
    let shared: Shared = Arc::new(RwLock::new(Arc::new(cfg)));
    tokio::spawn(watch(path, shared.clone()));
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let shared = shared.clone();
                tokio::spawn(async move {
                    let _ = serve(stream, shared).await;
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        toml::from_str(
            r#"
            [[game]]
            name = "World"
            path = "world"
            backend = "127.0.0.1:1"
            fallback = true
            hash_links = true
            [[game]]
            name = "Shooter"
            path = "shooter"
            backend = "127.0.0.1:2"
            [[game]]
            name = "Elsewhere"
            url = "https://example.org:10000/"
            "#,
        )
        .unwrap()
    }

    #[test]
    fn routes() {
        let c = cfg();
        c.check().unwrap();
        assert_eq!(route(&c, "GET", "/"), Route::Page);
        assert_eq!(route(&c, "GET", "/shooter"), Route::Slash("shooter"));
        assert_eq!(route(&c, "GET", "/shooter/"), Route::Proxy("127.0.0.1:2", "/", "/shooter".into()));
        assert_eq!(route(&c, "GET", "/shooter/pkg/a.wasm"), Route::Proxy("127.0.0.1:2", "/pkg/a.wasm", "/shooter".into()));
        // An address the first game builds itself, and anything else nobody claims.
        assert_eq!(route(&c, "GET", "/spiel"), Route::Proxy("127.0.0.1:1", "/spiel", String::new()));
        assert_eq!(route(&c, "POST", "/"), Route::Proxy("127.0.0.1:1", "/", String::new()));
        assert_eq!(route(&c, "GET", "/shooters/x"), Route::Proxy("127.0.0.1:1", "/shooters/x", String::new()));
    }

    #[test]
    fn nothing_claims_it() {
        let mut c = cfg();
        c.games[0].fallback = false;
        assert_eq!(route(&c, "GET", "/spiel"), Route::NotFound);
    }

    #[test]
    fn heads() {
        let h = "GET /shooter/ws?x=1 HTTP/1.1\r\nHost: a\r\nConnection: keep-alive\r\nX-Forwarded-Prefix: /evil\r\n\r\n";
        assert_eq!(
            rewrite(h, "/ws?x=1", "/shooter").unwrap(),
            "GET /ws?x=1 HTTP/1.1\r\nHost: a\r\nX-Forwarded-Prefix: /shooter\r\nConnection: close\r\n\r\n"
        );
        let ws = "GET /spiel HTTP/1.1\r\nHost: a\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
        assert_eq!(rewrite(ws, "/spiel", "").unwrap(), ws);
    }

    #[test]
    fn config_mistakes() {
        let two: Config = toml::from_str("[[game]]\nname='a'\npath='x'\nbackend='h:1'\n[[game]]\nname='b'\npath='x'\nbackend='h:2'").unwrap();
        assert!(two.check().is_err());
        let odd: Config = toml::from_str("[[game]]\nname='a'\npath='X/y'\nbackend='h:1'").unwrap();
        assert!(odd.check().is_err());
        let half: Config = toml::from_str("[[game]]\nname='a'\npath='x'").unwrap();
        assert!(half.check().is_err());
    }
}
