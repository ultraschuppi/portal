//! The pass page at `/pass/`: one player for every game behind the portal.
//!
//! All games behind the portal live at one address, so their pages share one local storage,
//! and they share one identity scheme (open-world-game's). The pass is that identity, kept
//! once instead of once per game:
//!
//! - `pass.root`: the root key (Ed25519 secret), 64 lower-case hex digits. It is what the
//!   rescue card holds; player id, crest and rescue words follow from it.
//! - `pass.name`: the player's name, as the games clean it (at most 16 characters).
//!   Missing while unknown (a rescue card carries no name): the game then keeps the name it
//!   or its server knows, and writes it here.
//!
//! What a game does with it (in full, with the scheme and a test vector: `docs/pass.md`):
//! - At start, with a valid `pass.root` that is not the root of the game's own stored
//!   identity (or with none stored): take it as if the player had entered that rescue card,
//!   with `pass.name` as name.
//! - A game that makes a brand-new player while there is no `pass.root` writes both entries.
//!   It never writes `pass.root` otherwise: which existing player becomes the pass is the
//!   player's choice on this page.
//! - When the pass is the game's player and the name changes on one side, the other follows
//!   (the game writes `pass.name` on rename and reads it at start).
//! - Without the entries (a game served on its own) nothing changes.
//!
//! The portal only serves the page; the keys never leave the browser. The maths (crest,
//! rescue words) is the `pass` crate, compiled to WebAssembly by `build.sh`.

use crate::send;
use std::io;
use tokio::net::TcpStream;

const PAGE: &str = include_str!("../web/pass.html");
const SCRIPT: &str = include_str!("../web/pass-page.js");
const GLUE: &str = include_str!("../web/pkg/pass.js");
const WASM: &[u8] = include_bytes!("../web/pkg/pass_bg.wasm");

/// Only this page's own files run; the WebAssembly needs `wasm-unsafe-eval`.
const GUARD: &str = "Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; \
connect-src 'self'; img-src 'self' data:; manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n\
X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n";

const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" rx="112" fill="#10161f"/><path d="M256 96l128 40v110c0 86-54 142-128 170-74-28-128-84-128-170V136z" fill="#f58c33"/><circle cx="256" cy="232" r="52" fill="#10161f"/><path d="M176 356c14-44 44-64 80-64s66 20 80 64c-22 26-50 44-80 56-30-12-58-30-80-56z" fill="#10161f"/></svg>"##;

const MANIFEST: &str = r##"{"name":"Pass","short_name":"Pass","start_url":"/pass/","scope":"/pass/","display":"standalone","background_color":"#10161f","theme_color":"#10161f","icons":[{"src":"icon.svg","sizes":"any","type":"image/svg+xml","purpose":"any"}]}"##;

pub async fn handle(c: &mut TcpStream, method: &str, sub: &str) -> io::Result<()> {
    let head_only = method == "HEAD";
    if !matches!(method, "GET" | "HEAD") {
        return send(c, "405 Method Not Allowed", "text/plain", "", b"", false).await;
    }
    let js = "text/javascript; charset=utf-8";
    let (kind, extra, body): (&str, &str, &[u8]) = match sub {
        "/" => ("text/html; charset=utf-8", GUARD, PAGE.as_bytes()),
        "/page.js" => (js, "", SCRIPT.as_bytes()),
        "/pass.js" => (js, "", GLUE.as_bytes()),
        "/pass_bg.wasm" => ("application/wasm", "", WASM),
        "/manifest.webmanifest" => ("application/manifest+json", "", MANIFEST.as_bytes()),
        "/icon.svg" => ("image/svg+xml", "", ICON.as_bytes()),
        _ => return send(c, "404 Not Found", "text/plain", "", b"", head_only).await,
    };
    send(c, "200 OK", kind, extra, body, head_only).await
}
