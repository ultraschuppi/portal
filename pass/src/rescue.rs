//! The rescue card: the root key as 24 words or as the text of a QR code.
//!
//! Format, word list and QR prefix are those of open-world-game, so one rescue card brings
//! the same player (same id, same crest) into both games. The words are German (own CC0 list
//! in `assets/words/rescue-card.txt`): 2048 words of 4 to 8 letters without umlauts, no two
//! with the same first four letters.

use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Words on a rescue card.
pub const RESCUE_WORDS: usize = 24;
/// Words in the list (11 bits per word).
pub const WORD_LIST_LEN: usize = 2048;
/// Start of the text in the rescue card's QR code (the same as in open-world-game).
pub const QR_PREFIX: &str = "OWG-RETTUNG:";

const WORD_FILE: &str = include_str!("../words.txt");

/// The word list of the rescue card (`assets/words/rescue-card.txt`).
pub fn word_list() -> &'static [&'static str] {
    static LIST: OnceLock<Vec<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        WORD_FILE
            .lines()
            .map(|w| w.trim().trim_start_matches('\u{feff}'))
            .filter(|w| !w.is_empty())
            .collect()
    })
}

fn prefix_index() -> &'static HashMap<String, usize> {
    static INDEX: OnceLock<HashMap<String, usize>> = OnceLock::new();
    INDEX.get_or_init(|| {
        word_list()
            .iter()
            .enumerate()
            .map(|(i, w)| (prefix4(w), i))
            .collect()
    })
}

fn prefix4(word: &str) -> String {
    word.chars().take(4).collect()
}

/// Why a rescue card could not be read. `Display` gives the message for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueError {
    /// Not 24 words.
    WordCount(usize),
    /// This word (counted from 1) is wrong.
    Word(usize),
    /// One of these words (counted from 1, two or three) is wrong.
    OneOf(Vec<usize>),
    /// The words do not belong together, but it is unclear which one is wrong.
    Checksum,
    /// The QR text is no rescue card.
    NotACard,
    /// The device could not make random numbers for its new device key.
    Random,
}

impl fmt::Display for RescueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WordCount(n) => {
                write!(f, "There must be {RESCUE_WORDS} words, there are {n}.")
            }
            Self::Word(n) => write!(f, "Word {n} is wrong."),
            Self::OneOf(list) => {
                let (last, rest) = list.split_last().ok_or(fmt::Error)?;
                let rest: Vec<String> = rest.iter().map(ToString::to_string).collect();
                write!(f, "Word {} or {last} is wrong.", rest.join(", "))
            }
            Self::Checksum => f.write_str("The words do not belong together. Check them again."),
            Self::NotACard => f.write_str("This is not a rescue card."),
            Self::Random => f.write_str("This device could not create a new key. Try again."),
        }
    }
}

impl std::error::Error for RescueError {}

fn checksum(secret: &[u8; 32]) -> u8 {
    blake3::hash(secret).as_bytes()[0]
}

/// The 24 words of a root key: 256 key bits plus 8 checksum bits, 11 bits per word.
pub fn rescue_words(secret: &[u8; 32]) -> Vec<&'static str> {
    let mut bits = [0u8; 33];
    bits[..32].copy_from_slice(secret);
    bits[32] = checksum(secret);
    let list = word_list();
    (0..RESCUE_WORDS)
        .map(|w| {
            let mut index = 0usize;
            for b in 0..11 {
                let bit = w * 11 + b;
                let set = bits[bit / 8] >> (7 - bit % 8) & 1;
                index = index << 1 | usize::from(set);
            }
            list[index]
        })
        .collect()
}

fn indices_to_bits(indices: &[usize]) -> [u8; 33] {
    let mut bits = [0u8; 33];
    for (w, index) in indices.iter().enumerate() {
        for b in 0..11 {
            if index >> (10 - b) & 1 == 1 {
                let bit = w * 11 + b;
                bits[bit / 8] |= 1 << (7 - bit % 8);
            }
        }
    }
    bits
}

fn secret_if_valid(indices: &[usize]) -> Option<[u8; 32]> {
    let bits = indices_to_bits(indices);
    let mut secret = [0u8; 32];
    secret.copy_from_slice(&bits[..32]);
    (checksum(&secret) == bits[32]).then_some(secret)
}

/// Normalises a typed word: lower case, umlauts as plain vowels (the list has none).
fn normalise(word: &str) -> String {
    word.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ä' => 'a',
            'ö' => 'o',
            'ü' => 'u',
            other => other,
        })
        .filter(char::is_ascii_lowercase)
        .collect()
}

/// The root key from 24 typed words (separated by spaces, commas or line breaks; numbers
/// are ignored). The first four letters of each word are enough. A word that is not in the
/// list, or a single word that makes the checksum fail, is reported with its number.
pub fn secret_from_words(text: &str) -> Result<[u8; 32], RescueError> {
    let typed: Vec<String> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '.')
        .map(normalise)
        .filter(|w| !w.is_empty())
        .collect();
    if typed.len() != RESCUE_WORDS {
        return Err(RescueError::WordCount(typed.len()));
    }
    let index = prefix_index();
    let mut indices = Vec::with_capacity(RESCUE_WORDS);
    for (n, word) in typed.iter().enumerate() {
        match index.get(&prefix4(word)) {
            Some(&i) if word.len() >= 4 => indices.push(i),
            _ => return Err(RescueError::Word(n + 1)),
        }
    }
    if let Some(secret) = secret_if_valid(&indices) {
        return Ok(secret);
    }
    // Which single word, replaced by a similar list word, makes the checksum fit?
    let list = word_list();
    let mut suspects = Vec::new();
    for position in 0..RESCUE_WORDS {
        let fits = list.iter().enumerate().any(|(candidate, w)| {
            if candidate == indices[position] || !similar(&typed[position], w) {
                return false;
            }
            let mut trial = indices.clone();
            trial[position] = candidate;
            secret_if_valid(&trial).is_some()
        });
        if fits {
            suspects.push(position);
        }
    }
    match suspects.len() {
        1 => Err(RescueError::Word(suspects[0] + 1)),
        2 | 3 => Err(RescueError::OneOf(suspects.iter().map(|p| p + 1).collect())),
        _ => Err(RescueError::Checksum),
    }
}

/// One typo apart: compares the typed word with a list word on as many letters as were
/// typed, allowing one changed, missing, extra or swapped letter.
fn similar(typed: &str, word: &str) -> bool {
    let a: Vec<char> = typed.chars().collect();
    let b: Vec<char> = word.chars().collect();
    let b = &b[..b.len().min(a.len() + 1)];
    let a = &a[..a.len().min(b.len() + 1)];
    edit_distance(a, b) <= 1
}

/// Optimal string alignment distance (Levenshtein plus adjacent swaps).
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

/// The text in the rescue card's QR code: prefix, key and checksum as upper-case hex (QR
/// alphanumeric mode keeps the code small).
pub fn rescue_qr_text(secret: &[u8; 32]) -> String {
    let mut text = String::with_capacity(QR_PREFIX.len() + 66);
    text.push_str(QR_PREFIX);
    for byte in secret.iter().chain(std::iter::once(&checksum(secret))) {
        text.push_str(&format!("{byte:02X}"));
    }
    text
}

/// The root key from the text of a rescue card's QR code.
pub fn secret_from_qr(text: &str) -> Result<[u8; 32], RescueError> {
    let hex = text
        .trim()
        .strip_prefix(QR_PREFIX)
        .ok_or(RescueError::NotACard)?;
    let bytes = crate::hex_bytes(hex).ok_or(RescueError::NotACard)?;
    let bytes: [u8; 33] = bytes.try_into().map_err(|_| RescueError::NotACard)?;
    let mut secret = [0u8; 32];
    secret.copy_from_slice(&bytes[..32]);
    if checksum(&secret) != bytes[32] {
        return Err(RescueError::NotACard);
    }
    Ok(secret)
}

