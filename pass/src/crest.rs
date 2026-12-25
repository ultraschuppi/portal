//! The crest of a player: a picture computed from the player id (outline, two colours,
//! symbol). It stands next to the name and cannot be chosen.
//!
//! Drawing: outline in the field colour with an ink border, the symbol in the light colour.
//! Pure pixel maths, no assets. The maths is the one of open-world-game, so a player has the
//! same crest in both games.

use std::f32::consts::{PI, TAU};
use std::ops::{Div, Mul, Sub};

/// Number of crest outlines.
pub const CREST_SHAPES: u8 = 16;
/// Number of colour pairs (field and symbol).
pub const CREST_COLOR_PAIRS: u8 = 32;
/// Number of symbols.
pub const CREST_SYMBOLS: u8 = 32;

/// The crest of a player: outline, colour pair and symbol, computed from the player id.
/// It cannot be chosen; the full id is the real check, the crest is for recognising friends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Crest {
    /// Outline, `0..CREST_SHAPES`.
    pub shape: u8,
    /// Colour pair, `0..CREST_COLOR_PAIRS`.
    pub colors: u8,
    /// Symbol, `0..CREST_SYMBOLS`.
    pub symbol: u8,
}

impl Crest {
    /// The crest of a player id.
    pub fn of(id: u128) -> Self {
        let b = id.to_be_bytes();
        Self {
            shape: b[0] % CREST_SHAPES,
            colors: b[1] % CREST_COLOR_PAIRS,
            symbol: b[2] % CREST_SYMBOLS,
        }
    }
}

/// A point of the crest (coordinates -1..1, y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    /// To the right.
    pub x: f32,
    /// Down.
    pub y: f32,
}

impl Vec2 {
    const ZERO: Self = Self { x: 0.0, y: 0.0 };

    /// The point `(x, y)`.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    fn max(self, other: Self) -> Self {
        Self::new(self.x.max(other.x), self.y.max(other.y))
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }
}

impl Div<f32> for Vec2 {
    type Output = Self;
    fn div(self, divisor: f32) -> Self {
        Self::new(self.x / divisor, self.y / divisor)
    }
}

/// Field colours (dark).
const DARK: [[u8; 3]; 8] = [
    [179, 38, 30],  // red
    [31, 78, 156],  // blue
    [46, 125, 50],  // green
    [106, 27, 154], // purple
    [38, 50, 56],   // black
    [109, 76, 65],  // brown
    [0, 121, 107],  // teal
    [216, 84, 10],  // orange
];
/// Symbol colours (light).
const LIGHT: [[u8; 3]; 4] = [
    [242, 194, 48],  // gold
    [240, 242, 244], // silver
    [143, 211, 244], // sky
    [247, 168, 184], // rose
];
/// Border colour (the game's ink).
const INK: [u8; 3] = [56, 38, 23];

/// Field and symbol colour of a colour pair.
pub fn colors(pair: u8) -> ([u8; 3], [u8; 3]) {
    let pair = usize::from(pair) % 32;
    (DARK[pair / 4], LIGHT[pair % 4])
}

/// Point in polygon (even-odd rule).
fn in_polygon(p: Vec2, points: &[Vec2]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Regular polygon or star: `n` points, alternating radii if `inner` is given; the first
/// point straight up.
fn star(n: usize, outer: f32, inner: Option<f32>, rotate: f32) -> Vec<Vec2> {
    let count = if inner.is_some() { n * 2 } else { n };
    (0..count)
        .map(|i| {
            let a = -PI / 2.0 + rotate + i as f32 * TAU / count as f32;
            let r = match inner {
                Some(r) if i % 2 == 1 => r,
                _ => outer,
            };
            Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

fn poly(points: &[(f32, f32)]) -> Vec<Vec2> {
    points.iter().map(|(x, y)| Vec2::new(*x, *y)).collect()
}

/// Inside the outline `shape` (coordinates -1..1, y down).
pub fn in_shape(shape: u8, p: Vec2) -> bool {
    let (x, y) = (p.x, p.y);
    match shape % 16 {
        // Heater shield: straight top and sides, round to a point.
        0 => {
            if y < -0.85 || x.abs() > 0.82 {
                false
            } else if y <= 0.05 {
                true
            } else {
                let t = (y - 0.05) / 0.9;
                t <= 1.0 && x.abs() <= 0.82 * (1.0 - t * t).sqrt() * (1.0 - t * 0.3)
            }
        }
        // Round-bottomed shield.
        1 => {
            ((-0.85..=0.1).contains(&y) && x.abs() <= 0.8)
                || (y > 0.1 && (x / 0.8).powi(2) + ((y - 0.1) / 0.8).powi(2) <= 1.0)
        }
        2 => p.length() <= 0.9,
        3 => x.abs() <= 0.8 && y.abs() <= 0.8,
        4 => x.abs() + y.abs() <= 0.95,
        5 => in_polygon(p, &star(6, 0.92, None, 0.0)),
        6 => in_polygon(p, &star(8, 0.92, None, PI / 8.0)),
        7 => (x / 0.68).powi(2) + (y / 0.92).powi(2) <= 1.0,
        // House: walls and a roof.
        8 => in_polygon(
            p,
            &poly(&[
                (0.0, -0.92),
                (0.82, -0.25),
                (0.82, 0.88),
                (-0.82, 0.88),
                (-0.82, -0.25),
            ]),
        ),
        // Triangle pointing down.
        9 => in_polygon(p, &poly(&[(-0.92, -0.75), (0.92, -0.75), (0.0, 0.95)])),
        // Banner with a swallowtail.
        10 => in_polygon(
            p,
            &poly(&[
                (-0.75, -0.9),
                (0.75, -0.9),
                (0.75, 0.92),
                (0.0, 0.5),
                (-0.75, 0.92),
            ]),
        ),
        // Rounded square.
        11 => {
            let q = Vec2::new(x.abs() - 0.5, y.abs() - 0.5).max(Vec2::ZERO);
            q.length() <= 0.35
        }
        // Eight-pointed badge.
        12 => in_polygon(p, &star(8, 0.95, Some(0.74), 0.0)),
        // Tower with battlements.
        13 => {
            let body = x.abs() <= 0.72 && (-0.6..=0.9).contains(&y);
            let merlon = (-0.9..-0.6).contains(&y) && ((x + 0.72) / 0.36).floor() as i32 % 2 == 0;
            body || (merlon && x.abs() <= 0.72)
        }
        // Drop: round bottom, point on top.
        14 => {
            let round = Vec2::new(x, y - 0.25).length() <= 0.65;
            round || in_polygon(p, &poly(&[(0.0, -0.95), (0.6, 0.0), (-0.6, 0.0)]))
        }
        // Scalloped disc.
        _ => {
            let a = y.atan2(x);
            p.length() <= 0.82 + 0.09 * (8.0 * a).cos()
        }
    }
}

/// Inside the symbol (coordinates -1..1 of the crest, symbol centred, about 0.5 across).
pub fn in_symbol(symbol: u8, p: Vec2) -> bool {
    // Symbols sit a bit above the middle of most outlines.
    let p = (p - Vec2::new(0.0, -0.02)) / 0.48;
    let (x, y) = (p.x, p.y);
    match symbol % 32 {
        0 => in_polygon(p, &star(5, 1.0, Some(0.42), 0.0)),
        1 => in_polygon(p, &star(6, 1.0, Some(0.55), 0.0)),
        2 => in_polygon(p, &star(8, 1.0, Some(0.35), 0.0)),
        3 => p.length() <= 0.6,
        4 => (0.55..=0.9).contains(&p.length()),
        5 => (x.abs() <= 0.25 && y.abs() <= 0.9) || (y.abs() <= 0.25 && x.abs() <= 0.9),
        6 => {
            let r = Vec2::new(x + y, x - y) / 2f32.sqrt();
            (r.x.abs() <= 0.22 && r.y.abs() <= 0.95) || (r.y.abs() <= 0.22 && r.x.abs() <= 0.95)
        }
        7 => x.abs() / 0.7 + y.abs() <= 0.95,
        8 => in_polygon(p, &poly(&[(0.0, -0.9), (0.9, 0.7), (-0.9, 0.7)])),
        9 => in_polygon(p, &poly(&[(-0.9, -0.7), (0.9, -0.7), (0.0, 0.9)])),
        // Crescent.
        10 => p.length() <= 0.9 && Vec2::new(x - 0.38, y + 0.1).length() > 0.72,
        // Heart.
        11 => heart(p),
        // Sun: disc and rays.
        12 => p.length() <= 0.5 || in_polygon(p, &star(12, 1.0, Some(0.55), 0.0)),
        // Chevron.
        13 => {
            let outer = in_polygon(p, &poly(&[(-0.95, 0.6), (0.0, -0.5), (0.95, 0.6)]));
            let inner = in_polygon(p, &poly(&[(-0.6, 0.6), (0.0, -0.05), (0.6, 0.6)]));
            outer && !inner
        }
        // Two bars.
        14 => x.abs() <= 0.9 && ((y + 0.4).abs() <= 0.2 || (y - 0.4).abs() <= 0.2),
        // Three dots.
        15 => [(-0.55, 0.4), (0.55, 0.4), (0.0, -0.5)]
            .iter()
            .any(|(cx, cy)| Vec2::new(x - cx, y - cy).length() <= 0.33),
        16 => x.abs() <= 0.65 && y.abs() <= 0.65,
        17 => in_polygon(p, &star(6, 0.85, None, PI / 6.0)),
        // Water drop.
        18 => {
            Vec2::new(x, y - 0.3).length() <= 0.55
                || in_polygon(p, &poly(&[(0.0, -0.95), (0.5, 0.15), (-0.5, 0.15)]))
        }
        // Lightning bolt.
        19 => in_polygon(
            p,
            &poly(&[
                (0.15, -0.95),
                (-0.55, 0.1),
                (-0.05, 0.1),
                (-0.25, 0.95),
                (0.55, -0.15),
                (0.05, -0.15),
            ]),
        ),
        // Two waves.
        20 => {
            let w = (x * PI * 1.5).sin() * 0.2;
            x.abs() <= 0.95 && ((y + 0.35 - w).abs() <= 0.16 || (y - 0.35 - w).abs() <= 0.16)
        }
        // Fir tree.
        21 => {
            in_polygon(p, &poly(&[(0.0, -0.95), (0.75, 0.55), (-0.75, 0.55)]))
                || (x.abs() <= 0.15 && (0.5..=0.95).contains(&y))
        }
        // Mountains.
        22 => in_polygon(
            p,
            &poly(&[
                (-0.95, 0.75),
                (-0.3, -0.6),
                (0.05, 0.0),
                (0.4, -0.85),
                (0.95, 0.75),
            ]),
        ),
        // Crown.
        23 => in_polygon(
            p,
            &poly(&[
                (-0.85, 0.65),
                (-0.85, -0.6),
                (-0.42, -0.05),
                (0.0, -0.8),
                (0.42, -0.05),
                (0.85, -0.6),
                (0.85, 0.65),
            ]),
        ),
        // Flower: five petals and a gap in the middle.
        24 => {
            let a = y.atan2(x);
            let r = 0.45 + 0.5 * (2.5 * (a + PI / 2.0)).cos().abs();
            p.length() <= r && p.length() >= 0.18
        }
        // Leaf (pointed oval, tilted).
        25 => {
            let r = Vec2::new(x - y, x + y) / 2f32.sqrt();
            Vec2::new(r.x, r.y - 0.55).length() <= 0.95
                && Vec2::new(r.x, r.y + 0.55).length() <= 0.95
        }
        // Arrow up.
        26 => {
            in_polygon(p, &poly(&[(0.0, -0.95), (0.75, -0.15), (-0.75, -0.15)]))
                || (x.abs() <= 0.22 && (-0.2..=0.95).contains(&y))
        }
        // Key.
        27 => {
            let ring = (0.2..=0.45).contains(&Vec2::new(x, y + 0.45).length());
            let shaft = x.abs() <= 0.12 && (-0.05..=0.95).contains(&y);
            let bit = (0.1..=0.45).contains(&x)
                && ((0.55..=0.7).contains(&y) || (0.8..=0.95).contains(&y));
            ring || shaft || bit
        }
        // Four dots.
        28 => [(-0.45, -0.45), (0.45, -0.45), (-0.45, 0.45), (0.45, 0.45)]
            .iter()
            .any(|(cx, cy)| Vec2::new(x - cx, y - cy).length() <= 0.3),
        // Castle gate: a block with an arch cut out.
        29 => {
            let block = (x.abs() <= 0.8 && (-0.55..=0.85).contains(&y))
                || ((-0.9..-0.55).contains(&y)
                    && x.abs() <= 0.8
                    && ((x + 0.8) / 0.32).floor() as i32 % 2 == 0);
            let gate = (x.abs() <= 0.3 && (0.2..=0.85).contains(&y))
                || Vec2::new(x, y - 0.2).length() <= 0.3;
            block && !gate
        }
        // Fish.
        30 => {
            let body = (x / 0.65).powi(2) + (y / 0.42).powi(2) <= 1.0 && x > -0.65;
            let tail = in_polygon(p, &poly(&[(-0.5, 0.0), (-0.95, -0.45), (-0.95, 0.45)]));
            let eye = Vec2::new(x - 0.3, y + 0.08).length() <= 0.09;
            (body || tail) && !eye
        }
        // Eye.
        _ => {
            let lid =
                Vec2::new(x, y - 0.75).length() <= 1.15 && Vec2::new(x, y + 0.75).length() <= 1.15;
            let iris = p.length() <= 0.32;
            let pupil = p.length() <= 0.14;
            (lid && !iris) || (iris && !pupil)
        }
    }
}

fn heart(p: Vec2) -> bool {
    let (x, y) = (p.x, p.y);
    let left = Vec2::new(x + 0.45, y + 0.3).length() <= 0.5;
    let right = Vec2::new(x - 0.45, y + 0.3).length() <= 0.5;
    let point = in_polygon(p, &poly(&[(-0.92, -0.15), (0.92, -0.15), (0.0, 0.9)]));
    left || right || point
}

/// RGBA pixels (`size` × `size`) of a crest, with 3×3 supersampling.
pub fn crest_pixels(crest: Crest, size: u32) -> Vec<u8> {
    let (field, sign) = colors(crest.colors);
    let border = 3.5 / size as f32 * 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut sum = [0f32; 4];
            for sy in 0..3 {
                for sx in 0..3 {
                    let p = Vec2::new(
                        ((px as f32 + (sx as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0,
                        ((py as f32 + (sy as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0,
                    );
                    let color = if !in_shape(crest.shape, p) {
                        None
                    } else if !in_shape(crest.shape, p * (1.0 + border)) {
                        Some(INK)
                    } else if in_symbol(crest.symbol, p) {
                        Some(sign)
                    } else {
                        Some(field)
                    };
                    if let Some(c) = color {
                        for i in 0..3 {
                            sum[i] += f32::from(c[i]);
                        }
                        sum[3] += 255.0;
                    }
                }
            }
            let alpha = sum[3] / 9.0;
            for c in sum.iter().take(3) {
                // Straight (not premultiplied) colour.
                out.push(if alpha > 0.0 {
                    (c / (sum[3] / 255.0)).round() as u8
                } else {
                    0
                });
            }
            out.push(alpha.round() as u8);
        }
    }
    out
}

/// RGBA pixels (`size` × `size`) of the small red heart next to a friend's name.
pub fn heart_pixels(size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut hits = 0u32;
            let mut edge = 0u32;
            for sy in 0..3 {
                for sx in 0..3 {
                    let p = Vec2::new(
                        ((px as f32 + (sx as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0,
                        ((py as f32 + (sy as f32 + 0.5) / 3.0) / size as f32) * 2.0 - 1.0,
                    ) / 0.9;
                    if heart(p) {
                        hits += 1;
                        if !heart(p * 1.18) {
                            edge += 1;
                        }
                    }
                }
            }
            let fill = hits - edge;
            let (r, g, b) = if hits == 0 {
                (0, 0, 0)
            } else {
                let w = fill as f32 / hits as f32;
                let mix = |a: u8, b: u8| (f32::from(a) * w + f32::from(b) * (1.0 - w)) as u8;
                (mix(226, INK[0]), mix(52, INK[1]), mix(60, INK[2]))
            };
            out.extend_from_slice(&[r, g, b, (hits * 255 / 9) as u8]);
        }
    }
    out
}

