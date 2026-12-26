//! The browser's half: the shared rules for drawing and for moving the own player ahead of
//! the server's answer, and the proof that the player holds the pass. The functions of the
//! `pass` crate (id, crest, rescue words, name) come along in the same module.

use ed25519_dalek::{Signer, SigningKey};
use schattenfang_rules::{self as rules, Body, Square, v};
use wasm_bindgen::prelude::*;

// Keeps the pass crate, and with it its exports, in the module.
pub use pass::*;

fn key(root_hex: &str) -> Option<SigningKey> {
    let bytes: [u8; 32] = pass::hex_bytes(root_hex)?.try_into().ok()?;
    Some(SigningKey::from_bytes(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The public half of the root key.
#[wasm_bindgen]
pub fn public_key(root_hex: &str) -> Option<String> {
    Some(hex(key(root_hex)?.verifying_key().as_bytes()))
}

/// The answer to the server's challenge.
#[wasm_bindgen]
pub fn sign_join(root_hex: &str, nonce: &str) -> Option<String> {
    Some(hex(&key(root_hex)?.sign(format!("schattenfang join 1 {nonce}").as_bytes()).to_bytes()))
}

/// Field and symbol colour of a player id's crest, as `#rrggbb #rrggbb`.
#[wasm_bindgen]
pub fn crest_colors(id: &str) -> String {
    let c = pass::crest::Crest::of(u128::from_str_radix(id, 16).unwrap_or(0));
    let (a, b) = pass::crest::colors(c.colors);
    format!("#{} #{}", hex(&a), hex(&b))
}

/// The crest of a player id as `size`×`size` RGBA pixels.
#[wasm_bindgen]
pub fn crest_of(id: &str, size: u32) -> Vec<u8> {
    let id = u128::from_str_radix(id, 16).unwrap_or(0);
    pass::crest::crest_pixels(pass::crest::Crest::of(id), size.clamp(8, 256))
}

/// `[width, height, day, golden, tick, ghost, dash cooldown]`
#[wasm_bindgen]
pub fn constants() -> Vec<f32> {
    vec![rules::WIDTH, rules::HEIGHT, rules::DAY, rules::GOLDEN, rules::TICK as f32, rules::GHOST, rules::DASH_COOLDOWN]
}

/// Where the shadow of one metre ends at second `s`: `[x, y]`.
#[wasm_bindgen]
pub fn shadow_fall(s: f32) -> Vec<f32> {
    let f = rules::shadow_fall(s);
    vec![f.x, f.y]
}

#[wasm_bindgen]
pub fn tallness(light: u32) -> f32 {
    rules::tallness(light)
}

#[wasm_bindgen]
pub struct Day(Square);

#[wasm_bindgen]
impl Day {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32) -> Day {
        Day(Square::new(seed))
    }

    /// Seven numbers per thing: kind, x, y, half width, half depth, low, high.
    pub fn things(&self) -> Vec<f32> {
        self.0.things.iter().flat_map(|t| [t.kind as u8 as f32, t.at.x, t.at.y, t.hx, t.hy, t.low, t.high]).collect()
    }

    /// Four numbers per cloud at second `s`: x, y, half width, half depth.
    pub fn clouds(&self, s: f32) -> Vec<f32> {
        self.0.clouds.iter().flat_map(|c| [c.at(s).x, c.at(s).y, c.rx, c.ry]).collect()
    }

    pub fn shaded(&self, x: f32, y: f32, s: f32) -> bool {
        self.0.shaded(v(x, y), s)
    }

    /// One step of a body `[x, y, face x, face y, dash, cooldown, warm, ghost]`.
    pub fn step(&self, body: &[f32], s: f32, dx: f32, dy: f32, dash: bool) -> Vec<f32> {
        let &[x, y, fx, fy, d, cooldown, warm, ghost] = body else { return body.to_vec() };
        let mut b = Body { at: v(x, y), face: v(fx, fy), dash: d, cooldown, warm, ghost };
        b.step(&self.0, s, v(dx, dy), dash);
        vec![b.at.x, b.at.y, b.face.x, b.face.y, b.dash, b.cooldown, b.warm, b.ghost]
    }
}
