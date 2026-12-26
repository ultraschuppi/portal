//! Schattenfang: shadow tag on a sundial, a browser game that lives behind the portal.
//!
//! `schattenfang [listen address] [data folder]`. One task owns every square and ticks them;
//! each connection is a reader that sends it commands and a writer that sends the answers.
//! Without players nothing ticks.

mod bot;
mod room;
mod store;

use axum::{
    Router,
    extract::{
        State,
        ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{SinkExt, StreamExt};
use room::{Input, KEEP_EMPTY, MAX_HUMANS, Room};
use schattenfang_rules::{TICK, v};
use serde::Deserialize;
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
    time::Duration,
};
use store::Store;
use tokio::{
    sync::{Semaphore, mpsc},
    time::{MissedTickBehavior, interval, timeout},
};

/// Ticks from one snapshot to the next.
const EVERY: u32 = 2;
const MAX_ROOMS: usize = 6;
const MAX_SOCKETS: usize = 120;
const JOIN_TIME: Duration = Duration::from_secs(20);
/// A browser sends inputs all the time while its page is visible.
const SILENCE: Duration = Duration::from_secs(20);

type Out = mpsc::Sender<Utf8Bytes>;

enum Command {
    Join { conn: u64, id: u128, name: String, out: Out },
    Input { conn: u64, input: Input },
    Leave { conn: u64 },
}

struct App {
    hub: mpsc::Sender<Command>,
    store: Arc<Mutex<Store>>,
    sockets: Arc<Semaphore>,
}

#[derive(Deserialize)]
#[serde(tag = "t")]
enum FromBrowser {
    #[serde(rename = "join")]
    Join { key: String, sig: String, #[serde(default)] name: String },
    #[serde(rename = "i")]
    Input { q: u32, d: [f32; 2], #[serde(default)] b: bool },
}

struct Conn {
    conn: u64,
    id: u128,
    room: u32,
    slot: u32,
    out: Out,
}

/// Every square, and who sits where.
struct Hub {
    rooms: Vec<(u32, Room)>,
    conns: Vec<Conn>,
    next: u32,
    store: Arc<Mutex<Store>>,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("the system gives random numbers");
    b
}

impl Hub {
    fn command(&mut self, c: Command) {
        match c {
            Command::Join { conn, id, name, out } => self.join(conn, id, name, out),
            Command::Input { conn, input } => {
                if let Some(c) = self.conns.iter().find(|c| c.conn == conn)
                    && let Some((_, room)) = self.rooms.iter_mut().find(|r| r.0 == c.room)
                {
                    room.input(c.slot, input);
                }
            }
            Command::Leave { conn } => self.leave(|c| c.conn == conn),
        }
    }

    fn leave(&mut self, who: impl Fn(&Conn) -> bool) {
        let rooms = &mut self.rooms;
        self.conns.retain(|c| {
            let goes = who(c);
            if goes && let Some((_, room)) = rooms.iter_mut().find(|r| r.0 == c.room) {
                room.leave(c.slot);
            }
            !goes
        });
    }

    fn join(&mut self, conn: u64, id: u128, name: String, out: Out) {
        // One pass is one player: a second window takes over from the first.
        for c in self.conns.iter().filter(|c| c.id == id) {
            let _ = c.out.try_send("{\"t\":\"elsewhere\"}".into());
        }
        self.leave(|c| c.id == id);
        // Back to today's square if it was here, else where most people are.
        let found = self
            .rooms
            .iter()
            .filter(|(_, r)| r.humans() < MAX_HUMANS)
            .max_by_key(|(_, r)| (r.knows(id), r.humans()))
            .map(|r| r.0);
        let number = match found {
            Some(n) => n,
            None if self.rooms.len() < MAX_ROOMS => {
                self.next += 1;
                #[allow(unused_mut)]
                let mut room = Room::new(u32::from_le_bytes(random()));
                // For looking at the evening without waiting for it; not in a release build.
                #[cfg(debug_assertions)]
                if let Some(s) = std::env::var("SCHATTENFANG_SECOND").ok().and_then(|s| s.parse().ok()) {
                    room.s = s;
                }
                self.rooms.push((self.next, room));
                self.next
            }
            None => {
                let _ = out.try_send("{\"t\":\"full\"}".into());
                return;
            }
        };
        let room = &mut self.rooms.iter_mut().find(|r| r.0 == number).unwrap().1;
        let slot = room.join(id, name.clone());
        let hello = serde_json::json!({"t": "welcome", "you": slot, "name": name}).to_string();
        for m in [hello, room.roster_message(), room.day_message()] {
            let _ = out.try_send(m.into());
        }
        self.conns.push(Conn { conn, id, room: number, slot, out });
    }

    fn tick(&mut self, count: u32) {
        let mut slow = Vec::new();
        for (number, room) in &mut self.rooms {
            if let Some(results) = room.tick() {
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || {
                    let mut store = store.lock().unwrap();
                    if store.add(results)
                        && let Err(e) = store.save()
                    {
                        eprintln!("schattenfang: the list was not saved: {e}");
                    }
                });
            }
            let mut messages: Vec<Utf8Bytes> = Vec::new();
            if std::mem::take(&mut room.roster_changed) {
                messages.push(room.roster_message().into());
            }
            if std::mem::take(&mut room.day_began) {
                messages.push(room.day_message().into());
            }
            let snapshot = (count % EVERY == 0 || (room.night > 0.0 && room.has_events())).then(|| room.snapshot());
            for c in self.conns.iter().filter(|c| c.room == *number) {
                let own = snapshot.as_ref().and_then(|s| {
                    let p = room.players.iter().find(|p| p.slot == c.slot)?;
                    Some(Utf8Bytes::from(format!("{s}{}", Room::own(p))))
                });
                if messages.iter().cloned().chain(own).any(|m| c.out.try_send(m).is_err()) {
                    slow.push(c.conn);
                }
            }
        }
        if !slow.is_empty() {
            self.leave(|c| slow.contains(&c.conn));
        }
        self.rooms.retain(|(_, r)| r.empty < KEEP_EMPTY);
    }

    async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut clock = interval(Duration::from_secs(1) / TICK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut count = 0u32;
        loop {
            if self.rooms.is_empty() {
                // Nobody here: sleep until somebody comes.
                let Some(c) = commands.recv().await else { return };
                self.command(c);
                clock.reset();
                continue;
            }
            tokio::select! {
                c = commands.recv() => match c {
                    Some(c) => self.command(c),
                    None => return,
                },
                _ = clock.tick() => {
                    count = count.wrapping_add(1);
                    self.tick(count);
                }
            }
        }
    }
}

/// The player behind a join, if the signature shows that it holds the key.
fn prove(nonce: &str, key: &str, sig: &str) -> Option<u128> {
    let key: [u8; 32] = pass::hex_bytes(key)?.try_into().ok()?;
    let sig: [u8; 64] = pass::hex_bytes(sig)?.try_into().ok()?;
    let public = VerifyingKey::from_bytes(&key).ok()?;
    public.verify_strict(format!("schattenfang join 1 {nonce}").as_bytes(), &Signature::from_bytes(&sig)).ok()?;
    Some(pass::public_id(&key))
}

async fn talk(socket: WebSocket, app: Arc<App>) {
    let Ok(_seat) = app.sockets.clone().try_acquire_owned() else { return };
    let (mut tx, mut rx) = socket.split();
    let nonce: String = random::<16>().iter().map(|b| format!("{b:02x}")).collect();
    if tx.send(Message::Text(format!("{{\"t\":\"hello\",\"nonce\":\"{nonce}\"}}").into())).await.is_err() {
        return;
    }
    let Ok(Some(Ok(Message::Text(first)))) = timeout(JOIN_TIME, rx.next()).await else { return };
    let Ok(FromBrowser::Join { key, sig, name }) = serde_json::from_str(&first) else { return };
    let Some(id) = prove(&nonce, &key, &sig) else {
        let _ = tx.send(Message::Text("{\"t\":\"refused\"}".into())).await;
        return;
    };
    // A pass from a rescue card has no name: then the one used here before.
    let known = || app.store.lock().unwrap().name(id);
    let name = if name.trim().is_empty() { known().unwrap_or_default() } else { name };
    let name = pass::pass_name(&name);

    let conn = u64::from_le_bytes(random());
    let (out, mut messages) = mpsc::channel::<Utf8Bytes>(90);
    if app.hub.send(Command::Join { conn, id, name, out }).await.is_err() {
        return;
    }
    let write = async {
        while let Some(m) = messages.recv().await {
            if timeout(Duration::from_secs(10), tx.send(Message::Text(m))).await.map_or(true, |r| r.is_err()) {
                break;
            }
        }
        let _ = timeout(Duration::from_secs(1), tx.close()).await;
    };
    let read = async {
        while let Ok(Some(Ok(m))) = timeout(SILENCE, rx.next()).await {
            let Message::Text(m) = m else { continue };
            let Ok(FromBrowser::Input { q, d, b }) = serde_json::from_str(&m) else { continue };
            let want = v(d[0].clamp(-1.0, 1.0), d[1].clamp(-1.0, 1.0));
            if !want.len().is_finite() {
                continue;
            }
            if app.hub.send(Command::Input { conn, input: Input { seq: q, want, dash: b } }).await.is_err() {
                break;
            }
        }
    };
    tokio::select! { _ = write => {}, _ = read => {} }
    let _ = app.hub.send(Command::Leave { conn }).await;
}

async fn socket(ws: WebSocketUpgrade, State(app): State<Arc<App>>) -> Response {
    ws.max_message_size(2048).max_frame_size(2048).on_upgrade(|s| talk(s, app))
}

fn file(ask: &HeaderMap, kind: &'static str, body: &'static [u8]) -> Response {
    let mut h = DefaultHasher::new();
    body.hash(&mut h);
    let tag = format!("\"{:x}\"", h.finish());
    if ask.get(header::IF_NONE_MATCH).and_then(|t| t.to_str().ok()) == Some(&tag) {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response();
    }
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (header::ETAG, tag),
        (header::CACHE_CONTROL, "no-cache".to_owned()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        // The page can read the player's key: it runs no code but its own.
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self' ws: wss:; frame-ancestors 'self'".to_owned(),
        ),
    ];
    (headers, body).into_response()
}

macro_rules! page {
    ($kind:literal, $path:literal) => {
        get(|h: HeaderMap| async move { file(&h, $kind, include_bytes!(concat!("../../web/", $path))) })
    };
}

async fn top(State(app): State<Arc<App>>) -> impl IntoResponse {
    let list = app.store.lock().unwrap().top();
    ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], list)
}

fn router(store: Store) -> Router {
    let (hub, commands) = mpsc::channel(1024);
    let store = Arc::new(Mutex::new(store));
    tokio::spawn(Hub { rooms: vec![], conns: vec![], next: 0, store: store.clone() }.run(commands));
    let app = Arc::new(App { hub, store, sockets: Arc::new(Semaphore::new(MAX_SOCKETS)) });
    Router::new()
        .route("/", page!("text/html; charset=utf-8", "index.html"))
        .route("/game.js", page!("text/javascript", "game.js"))
        .route("/draw.js", page!("text/javascript", "draw.js"))
        .route("/sound.js", page!("text/javascript", "sound.js"))
        .route("/icon.svg", page!("image/svg+xml", "icon.svg"))
        .route("/pkg/client.js", page!("text/javascript", "pkg/client.js"))
        .route("/pkg/client_bg.wasm", page!("application/wasm", "pkg/client_bg.wasm"))
        .route("/top.json", get(top))
        .route("/ws", get(socket))
        .with_state(app)
}

#[tokio::main(worker_threads = 2)]
async fn main() {
    let mut args = std::env::args().skip(1);
    let listen = args.next().unwrap_or_else(|| "127.0.0.1:8795".into());
    if listen.starts_with('-') {
        println!("schattenfang [listen address, 127.0.0.1:8795] [data folder, ./data]");
        return;
    }
    let fail = |what: String| -> ! {
        eprintln!("schattenfang: {what}");
        std::process::exit(1)
    };
    let folder = args.next().unwrap_or_else(|| "data".into());
    let store = Store::open(folder.clone().into()).unwrap_or_else(|e| fail(format!("cannot use {folder}: {e}")));
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| fail(format!("cannot listen on {listen}: {e}")));
    eprintln!("schattenfang listens on {listen}");
    let served = axum::serve(axum::serve::ListenerExt::tap_io(listener, |s| {
        let _ = s.set_nodelay(true);
    }), router(store));
    if let Err(e) = served.await {
        fail(e.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::Value;
    use tokio_tungstenite::{connect_async, tungstenite::Message as Msg};

    #[test]
    fn only_the_key_proves_the_player() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let public = hex(key.verifying_key().as_bytes());
        let sig = hex(&key.sign(b"schattenfang join 1 abc").to_bytes());
        // The test vector of docs/pass.md.
        assert_eq!(prove("abc", &public, &sig), Some(0x0871f3aabc26e4582c508af5c03884e6));
        assert_eq!(prove("abd", &public, &sig), None);
        assert_eq!(prove("abc", &hex(SigningKey::from_bytes(&[8; 32]).verifying_key().as_bytes()), &sig), None);
        assert_eq!(prove("abc", "zz", ""), None);
    }

    type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

    async fn next(ws: &mut Ws, kind: &str) -> Value {
        loop {
            let m = timeout(Duration::from_secs(5), ws.next()).await.expect("in time").expect("open").unwrap();
            if let Msg::Text(m) = m {
                let v: Value = serde_json::from_str(&m).unwrap();
                if v["t"] == kind {
                    return v;
                }
            }
        }
    }

    async fn enter(addr: &str, seed: u8, name: &str) -> (Ws, u64) {
        let (mut ws, _) = connect_async(format!("ws://{addr}/ws")).await.unwrap();
        let nonce = next(&mut ws, "hello").await["nonce"].as_str().unwrap().to_owned();
        let key = SigningKey::from_bytes(&[seed; 32]);
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let sig = hex(&key.sign(format!("schattenfang join 1 {nonce}").as_bytes()).to_bytes());
        let join = serde_json::json!({"t": "join", "key": hex(key.verifying_key().as_bytes()), "sig": sig, "name": name});
        ws.send(Msg::Text(join.to_string().into())).await.unwrap();
        let you = next(&mut ws, "welcome").await["you"].as_u64().unwrap();
        (ws, you)
    }

    #[tokio::test]
    async fn two_players_meet_and_move() {
        let folder = std::env::temp_dir().join(format!("schattenfang-net-{}", std::process::id()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let app = router(Store::open(folder.clone()).unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });

        let (mut a, _) = enter(&addr, 1, "Ada").await;
        let (mut b, me) = enter(&addr, 2, "  Bo\u{7}b ").await;
        let who = next(&mut b, "who").await;
        let names: Vec<&str> = who["p"].as_array().unwrap().iter().map(|p| p[1].as_str().unwrap()).collect();
        assert!(names.contains(&"Ada") && names.contains(&"Bob") && names.len() == 6, "{names:?}");

        // Odd inputs are ignored, good ones answered.
        for text in ["nonsense", "{\"t\":\"i\",\"q\":1,\"d\":[1e300,0]}", "{\"t\":\"i\",\"q\":2,\"d\":[0,0],\"b\":true}"] {
            b.send(Msg::Text(text.into())).await.unwrap();
        }
        let s = loop {
            let s = next(&mut b, "s").await;
            if s["a"] == 2 {
                break s;
            }
        };
        assert!(s["p"].as_array().unwrap().iter().any(|p| p[0] == me) && s["me"].as_array().unwrap().iter().all(|n| n.is_number()));

        // The same pass in a second window takes over.
        let (_b2, _) = enter(&addr, 2, "").await;
        next(&mut b, "elsewhere").await;
        next(&mut a, "who").await;
        let _ = std::fs::remove_dir_all(folder);
    }
}
