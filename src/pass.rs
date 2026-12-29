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
//! The portal serves the page and never sees a key. The maths (crest, rescue words, QR
//! code) is the `pass` crate, compiled to WebAssembly by `build.sh`.
//!
//! # From one device to another
//!
//! A device without a pass shows a QR code; a device with the pass scans it and gives its
//! pass. The code is a link to this page that carries, after the `#`, a random channel id
//! and a fresh public key of the receiving browser. The giving browser encrypts the pass for
//! that key (ECDH P-256, HKDF, AES-GCM) and leaves the result here under the channel id; the
//! receiving browser fetches it once. The portal sees the id and the ciphertext, never the
//! public key (it stays in the link's fragment) and never the pass.
//!
//! The device with the pass can show the code instead; then the public keys go through here
//! too, and the player compares six digits made from both (`docs/pass.md`).
//!
//! From one portal to another the pass travels in links only; nothing of it comes through here.

use crate::{send, App};
use std::{
    collections::HashMap,
    io,
    time::{Duration, Instant},
};
use tokio::net::TcpStream;

/// How long a hand-over waits to be fetched.
const HAND_TTL: Duration = Duration::from_secs(300);
/// Hand-overs waiting at the same time; more are refused.
const HAND_MAX: usize = 64;

/// Encrypted passes waiting to be fetched, by channel id.
#[derive(Default)]
pub struct Hand(HashMap<String, (Instant, String)>);

impl Hand {
    fn forget_old(&mut self) {
        self.0.retain(|_, (since, _)| since.elapsed() < HAND_TTL);
    }

    /// Leaves a message; `false` if the id is taken or too many are waiting.
    fn put(&mut self, id: &str, message: String) -> bool {
        self.forget_old();
        if self.0.len() >= HAND_MAX || self.0.contains_key(id) {
            return false;
        }
        self.0.insert(id.to_string(), (Instant::now(), message));
        true
    }

    /// The message, once.
    fn take(&mut self, id: &str) -> Option<String> {
        self.forget_old();
        self.0.remove(id).map(|(_, message)| message)
    }
}

/// A channel id is 32 lower-case hex digits; a message is base64url text.
fn channel(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn message(body: &[u8]) -> Option<String> {
    let ok = !body.is_empty() && body.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    ok.then(|| String::from_utf8_lossy(body).into_owned())
}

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

pub async fn handle(c: &mut TcpStream, app: &App, method: &str, sub: &str, body: &[u8]) -> io::Result<()> {
    let head_only = method == "HEAD";
    if let Some(id) = sub.strip_prefix("/hand/") {
        let plain = "text/plain; charset=utf-8";
        if !channel(id) {
            return send(c, "404 Not Found", plain, "", b"", head_only).await;
        }
        let (status, text) = match (method, message(body)) {
            ("PUT", Some(m)) => match app.hand.lock().unwrap().put(id, m) {
                true => ("204 No Content", String::new()),
                false => ("409 Conflict", String::new()),
            },
            ("PUT", None) => ("400 Bad Request", String::new()),
            ("GET", _) => match app.hand.lock().unwrap().take(id) {
                Some(m) => ("200 OK", m),
                None => ("204 No Content", String::new()),
            },
            _ => ("405 Method Not Allowed", String::new()),
        };
        return send(c, status, plain, "", text.as_bytes(), false).await;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_over_is_fetched_once() {
        let mut hand = Hand::default();
        assert!(hand.put("a", "one".into()));
        assert!(!hand.put("a", "two".into()));
        assert_eq!(hand.take("a").as_deref(), Some("one"));
        assert_eq!(hand.take("a"), None);
        for i in 0..HAND_MAX {
            assert!(hand.put(&i.to_string(), String::new()));
        }
        assert!(!hand.put("one more", String::new()));
    }

    #[test]
    fn ids_and_messages() {
        assert!(channel("0123456789abcdef0123456789abcdef"));
        assert!(!channel("0123456789ABCDEF0123456789abcdef"));
        assert!(!channel("../../etc"));
        assert_eq!(message(b"abc-_09").as_deref(), Some("abc-_09"));
        assert_eq!(message(b"a b"), None);
        assert_eq!(message(b""), None);
    }
}
