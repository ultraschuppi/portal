//! What the portal's pass page computes in the browser.
//!
//! The games behind the portal share one identity scheme (open-world-game's): the root key
//! (Ed25519) is the player, the player id is the first 128 bits of the BLAKE3 hash of its
//! public half, the crest is computed from the id, and the rescue card is the root key as 24
//! words. The pass page shows and takes exactly these, so it needs the same maths.
//!
//! `crest.rs`, `rescue.rs` and `words.txt` are copies from floe-rumble's `identity` crate
//! (without their tests). They were compared against Breachline's copy of open-world-game's
//! code: same words, QR text, id and crest for the same key. Do not change them here; take a
//! new copy when the games change theirs.

pub mod crest;
pub mod rescue;

use ed25519_dalek::SigningKey;
use rescue::RescueError;
use wasm_bindgen::prelude::*;

/// Longest player name, as in the games.
pub const MAX_NAME_CHARS: usize = 16;

/// Bytes from hex digits (either case); `None` if malformed.
pub fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn secret(root_hex: &str) -> Option<[u8; 32]> {
    hex_bytes(root_hex.trim())?.try_into().ok()
}

/// The player id of a root key.
pub fn player_id(root: &[u8; 32]) -> u128 {
    public_id(&SigningKey::from_bytes(root).verifying_key().to_bytes())
}

/// The player id that belongs to a public key: what a game's server computes, which never
/// sees the root key.
pub fn public_id(public: &[u8; 32]) -> u128 {
    let hash = blake3::hash(public);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash.as_bytes()[..16]);
    u128::from_be_bytes(bytes)
}

/// The player id (32 hex digits) of the root key, or nothing if that is no key.
#[wasm_bindgen]
pub fn pass_id(root_hex: &str) -> Option<String> {
    Some(format!("{:032x}", player_id(&secret(root_hex)?)))
}

/// The 24 rescue words of the root key, separated by spaces.
#[wasm_bindgen]
pub fn pass_words(root_hex: &str) -> Option<String> {
    Some(rescue::rescue_words(&secret(root_hex)?).join(" "))
}

/// The crest of the root key as `size`×`size` RGBA pixels; empty if that is no key.
#[wasm_bindgen]
pub fn pass_crest(root_hex: &str, size: u32) -> Vec<u8> {
    match secret(root_hex) {
        Some(s) => crest::crest_pixels(crest::Crest::of(player_id(&s)), size.clamp(8, 512)),
        None => Vec::new(),
    }
}

/// The root key (hex) from what a player typed or pasted: the 24 words, or the text of the
/// rescue card's QR code. On a mistake, `!` and what is wrong: `!count 23`, `!word 5`,
/// `!oneof 4,9`, `!checksum`, `!card`.
#[wasm_bindgen]
pub fn pass_import(text: &str) -> String {
    let text = text.trim();
    let result = if text.starts_with(rescue::QR_PREFIX) { rescue::secret_from_qr(text) } else { rescue::secret_from_words(text) };
    match result {
        Ok(s) => to_hex(&s),
        Err(RescueError::WordCount(n)) => format!("!count {n}"),
        Err(RescueError::Word(n)) => format!("!word {n}"),
        Err(RescueError::OneOf(list)) => format!("!oneof {}", list.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")),
        Err(RescueError::Checksum) => "!checksum".into(),
        Err(RescueError::NotACard | RescueError::Random) => "!card".into(),
    }
}

/// A QR code of `text`: one byte per module (1 dark, 0 light), row by row; the code is as
/// wide as the square root of the length. Empty if the text does not fit.
#[wasm_bindgen]
pub fn pass_qr(text: &str) -> Vec<u8> {
    match qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M) {
        Ok(code) => code.to_colors().into_iter().map(|c| u8::from(c == qrcode::Color::Dark)).collect(),
        Err(_) => Vec::new(),
    }
}

/// A player name as the games show it: trimmed, no control characters, runs of whitespace
/// collapsed, at most [`MAX_NAME_CHARS`] characters; an empty name becomes "Player".
#[wasm_bindgen]
pub fn pass_name(name: &str) -> String {
    let words: Vec<String> = name
        .split_whitespace()
        .map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect();
    let cut: String = words.join(" ").chars().take(MAX_NAME_CHARS).collect();
    let cut = cut.trim_end();
    if cut.is_empty() { "Player".to_owned() } else { cut.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    /// Pinned against the games' own code (PINNED below was printed by floe-rumble's and
    /// Breachline's identity crates for this key): a copy that drifts fails here.
    #[test]
    fn same_player_as_in_the_games() {
        assert_eq!(pass_id(ROOT).unwrap(), PINNED_ID);
        assert_eq!(pass_words(ROOT).unwrap(), PINNED_WORDS);
    }

    #[test]
    fn the_public_key_gives_the_same_id() {
        let root = secret(ROOT).unwrap();
        let public = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        assert_eq!(format!("{:032x}", public_id(&public)), PINNED_ID);
        // The root key is no public key: mixing them up gives somebody else.
        assert_ne!(public_id(&root), player_id(&root));
    }

    #[test]
    fn words_and_qr_come_back() {
        let words = pass_words(ROOT).unwrap();
        assert_eq!(pass_import(&words), ROOT);
        assert_eq!(pass_import(&format!("  {}  ", words.to_uppercase())), ROOT);
        assert_eq!(pass_import(&rescue::rescue_qr_text(&secret(ROOT).unwrap())), ROOT);
        assert_eq!(pass_import("eins zwei drei"), "!count 3");
        assert!(pass_import(&words.replacen(words.split(' ').next().unwrap(), "qqqq", 1)).starts_with('!'));
    }

    #[test]
    fn qr_is_a_square() {
        let modules = pass_qr("https://pi.example.ts.net:8443/pass/#give=0123456789abcdef0123456789abcdef.BExampleKey");
        let width = (modules.len() as f64).sqrt() as usize;
        assert!(width >= 21 && width * width == modules.len());
        assert!(modules.iter().all(|m| *m <= 1) && modules.contains(&1) && modules.contains(&0));
    }

    #[test]
    fn crest_and_names() {
        assert_eq!(pass_crest(ROOT, 32).len(), 32 * 32 * 4);
        assert!(pass_crest("nope", 32).is_empty());
        assert_eq!(pass_id("07"), None);
        assert_eq!(pass_name("  Ada \t Lovelace the Very First  "), "Ada Lovelace the");
        assert_eq!(pass_name(" \u{7} "), "Player");
    }

    const PINNED_ID: &str = "0871f3aabc26e4582c508af5c03884e6";
    const PINNED_WORDS: &str = "anker fabrik samba backen klauen lerche brett trio anker fabrik samba backen klauen lerche brett trio anker fabrik samba backen klauen lerche brett zitrone";
}
