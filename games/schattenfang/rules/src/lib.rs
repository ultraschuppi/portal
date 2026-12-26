//! What the server and the browser have to agree on: the square, the sun, who stands in the
//! shade and how a body moves. The server decides everything; the browser runs the same code
//! to move its own player without waiting for the answer.
//!
//! Coordinates are metres, x to the right (east), y towards the viewer (south). The sun
//! travels through the north, so shadows fall towards the viewer and stay visible.

use std::f32::consts::PI;

pub const WIDTH: f32 = 56.0;
pub const HEIGHT: f32 = 38.0;
/// Steps per second. An input is one step.
pub const TICK: u32 = 30;
pub const DT: f32 = 1.0 / TICK as f32;
/// Length of a day in seconds.
pub const DAY: f32 = 120.0;
/// The last part of the day, when a catch counts double.
pub const GOLDEN: f32 = 25.0;

pub const RADIUS: f32 = 0.45;
pub const SPEED: f32 = 6.2;
pub const DASH_SPEED: f32 = 15.0;
pub const DASH_TIME: f32 = 0.18;
pub const DASH_COOLDOWN: f32 = 2.6;
/// How long somebody who was caught has no shadow: cannot be caught, cannot catch.
pub const GHOST: f32 = 4.0;
/// Seconds in the shade until the warmth is gone, and in the sun until it is back.
pub const COLD_IN: f32 = 7.0;
pub const WARM_IN: f32 = 3.5;
/// How near to the line of a shadow a foot has to be.
pub const CATCH_REACH: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct V {
    pub x: f32,
    pub y: f32,
}

pub const fn v(x: f32, y: f32) -> V {
    V { x, y }
}

impl std::ops::Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        v(self.x + o.x, self.y + o.y)
    }
}
impl std::ops::Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        v(self.x - o.x, self.y - o.y)
    }
}
impl std::ops::Mul<f32> for V {
    type Output = V;
    fn mul(self, f: f32) -> V {
        v(self.x * f, self.y * f)
    }
}
impl V {
    pub fn dot(self, o: V) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// Length one, or zero if there is no direction.
    pub fn unit(self) -> V {
        let l = self.len();
        if l > 1e-5 { self * (1.0 / l) } else { V::default() }
    }
}

/// Distance from `p` to the segment `a`-`b`.
pub fn seg_dist(p: V, a: V, b: V) -> f32 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 > 0.0 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).len()
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub enum Kind {
    House = 0,
    Wall = 1,
    Tree = 2,
    /// The pointer in the middle of the sundial.
    Gnomon = 3,
}

/// Something that stands on the square and throws a shadow. Houses and walls are boxes with
/// half sizes `hx`, `hy`; trees and the gnomon are round with radius `hx`.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub kind: Kind,
    pub at: V,
    pub hx: f32,
    pub hy: f32,
    /// The part that throws the shadow, from `low` to `high` above the ground.
    pub low: f32,
    pub high: f32,
}

impl Thing {
    pub fn round(&self) -> bool {
        matches!(self.kind, Kind::Tree | Kind::Gnomon)
    }

    /// The radius a body bumps into: the trunk, not the crown.
    pub fn trunk(&self) -> f32 {
        if self.kind == Kind::Tree { 0.35 } else { self.hx }
    }

    /// Whether the line to the sun from `p` passes through this thing.
    fn shades(&self, p: V, fall: V) -> bool {
        let (a, b) = (p - fall * self.low, p - fall * self.high);
        if self.round() {
            return seg_dist(self.at, a, b) < self.hx;
        }
        // Segment against box, slab by slab.
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let d = b - a;
        for (from, dir, mid, half) in [(a.x, d.x, self.at.x, self.hx), (a.y, d.y, self.at.y, self.hy)] {
            let (lo, hi) = (mid - half - from, mid + half - from);
            if dir.abs() < 1e-6 {
                if lo > 0.0 || hi < 0.0 {
                    return false;
                }
            } else {
                let (x, y) = (lo / dir, hi / dir);
                t0 = t0.max(x.min(y));
                t1 = t1.min(x.max(y));
            }
        }
        t0 <= t1
    }

    /// Pushes a round body out of this thing.
    fn push(&self, p: V, r: f32) -> V {
        if self.round() {
            let (d, reach) = (p - self.at, self.trunk() + r);
            let l = d.len();
            return if l >= reach {
                p
            } else if l < 1e-4 {
                self.at + v(reach, 0.0)
            } else {
                self.at + d * (reach / l)
            };
        }
        let d = p - self.at;
        let near = v(d.x.clamp(-self.hx, self.hx), d.y.clamp(-self.hy, self.hy));
        let out = d - near;
        let l = out.len();
        if l >= r {
            p
        } else if l > 1e-4 {
            self.at + near + out * (r / l)
        } else {
            // The middle is inside: the shortest way out.
            let (px, py) = (self.hx - d.x.abs(), self.hy - d.y.abs());
            if px < py {
                v(self.at.x + (self.hx + r) * if d.x < 0.0 { -1.0 } else { 1.0 }, p.y)
            } else {
                v(p.x, self.at.y + (self.hy + r) * if d.y < 0.0 { -1.0 } else { 1.0 })
            }
        }
    }
}

/// Small random numbers, the same on every machine (PCG).
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u32) -> Self {
        let mut r = Rng(u64::from(seed) ^ 0x9e37_79b9_7f4a_7c15);
        r.next();
        r.next();
        r
    }
    pub fn next(&mut self) -> u32 {
        let old = self.0;
        self.0 = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((((old >> 18) ^ old) >> 27) as u32).rotate_right((old >> 59) as u32)
    }
    /// From 0 up to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// A cloud: a drifting ellipse of shade.
#[derive(Clone, Copy, Debug)]
pub struct Cloud {
    from: V,
    wind: V,
    pub rx: f32,
    pub ry: f32,
}

impl Cloud {
    /// Where it is at second `s` of the day. It comes in again on the other side.
    pub fn at(&self, s: f32) -> V {
        let span = WIDTH + 24.0;
        v((self.from.x + self.wind.x * s).rem_euclid(span) - 12.0, self.from.y + self.wind.y * s)
    }
    fn shades(&self, p: V, s: f32) -> bool {
        let d = p - self.at(s);
        let (x, y) = (d.x / self.rx, d.y / self.ry);
        x * x + y * y < 1.0
    }
}

/// The square of one day, made from a number.
#[derive(Clone, Debug)]
pub struct Square {
    pub things: Vec<Thing>,
    pub clouds: Vec<Cloud>,
}

impl Square {
    pub fn new(seed: u32) -> Self {
        let mut r = Rng::new(seed);
        let mid = v(WIDTH / 2.0, HEIGHT / 2.0);
        let mut things = vec![Thing { kind: Kind::Gnomon, at: mid, hx: 0.9, hy: 0.9, low: 0.0, high: 6.0 }];
        for (kind, count) in [(Kind::House, 6), (Kind::Wall, 4), (Kind::Tree, 7)] {
            let (mut placed, mut tries) = (0, 0);
            while placed < count && tries < 400 {
                tries += 1;
                let (hx, hy, low, high) = match kind {
                    Kind::House => (r.range(1.8, 3.4), r.range(1.4, 2.2), 0.0, r.range(1.9, 3.2)),
                    Kind::Wall if r.next() % 2 == 0 => (r.range(2.0, 3.2), 0.35, 0.0, 1.2),
                    Kind::Wall => (0.35, r.range(1.6, 2.6), 0.0, 1.2),
                    _ => {
                        let c = r.range(1.1, 1.6);
                        (c, c, 1.5, 3.1)
                    }
                };
                let edge = 2.4;
                let at = v(r.range(hx + edge, WIDTH - hx - edge), r.range(hy + edge, HEIGHT - hy - edge));
                // Room to walk between any two things, and an open plaza around the gnomon.
                let clear = things.iter().all(|t| {
                    let gap = if t.kind == Kind::Gnomon { 4.5 } else { 2.0 };
                    (at.x - t.at.x).abs() > hx + t.hx + gap || (at.y - t.at.y).abs() > hy + t.hy + gap
                });
                if clear {
                    things.push(Thing { kind, at, hx, hy, low, high });
                    placed += 1;
                }
            }
        }
        let blow = if r.next() % 2 == 0 { 1.0 } else { -1.0 };
        let clouds = (0..2)
            .map(|i| Cloud {
                from: v(r.range(0.0, 30.0) + i as f32 * 40.0, r.range(8.0, HEIGHT - 8.0)),
                wind: v(blow * r.range(0.9, 1.5), r.range(-0.05, 0.05)),
                rx: r.range(3.6, 5.2),
                ry: r.range(2.4, 3.4),
            })
            .collect();
        Self { things, clouds }
    }

    /// Whether `p` lies in the shade at second `s` of the day.
    pub fn shaded(&self, p: V, s: f32) -> bool {
        let fall = shadow_fall(s);
        self.clouds.iter().any(|c| c.shades(p, s)) || self.things.iter().any(|t| t.shades(p, fall))
    }

    /// The nearest place to `p` where a body can stand.
    pub fn settle(&self, mut p: V) -> V {
        for _ in 0..2 {
            for t in &self.things {
                p = t.push(p, RADIUS);
            }
            p = v(p.x.clamp(RADIUS, WIDTH - RADIUS), p.y.clamp(RADIUS, HEIGHT - RADIUS));
        }
        p
    }

    /// Whether a body fits at `p`, with `room` to spare.
    pub fn free(&self, p: V, room: f32) -> bool {
        let r = RADIUS + room;
        p.x > r && p.y > r && p.x < WIDTH - r && p.y < HEIGHT - r && self.things.iter().all(|t| t.push(p, r) == p)
    }
}

/// Where the shadow of something one metre high ends, at second `s` of the day: long and to
/// the west in the morning, short at noon, very long and to the east in the evening.
pub fn shadow_fall(s: f32) -> V {
    let t = 0.12 + 0.82 * (s / DAY).clamp(0.0, 1.0);
    let (sin, cos) = (PI * t).sin_cos();
    let up = (12.0 + 48.0 * sin).to_radians();
    v(-cos, sin) * (1.0 / up.tan())
}

/// How tall somebody is to the sun: whoever carries more light throws a longer shadow.
pub fn tallness(light: u32) -> f32 {
    1.3 * (1.0 + (light as f32 / 60.0).min(1.0))
}

/// What a catch takes from the one caught.
pub fn loot(light: u32) -> u32 {
    light.div_ceil(3)
}

/// What a catch is worth besides the loot.
pub fn bounty(s: f32) -> u32 {
    if s >= DAY - GOLDEN { 6 } else { 3 }
}

/// A moving body: everything a step changes.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Body {
    pub at: V,
    /// Where it looks, and dashes when no direction is held.
    pub face: V,
    pub dash: f32,
    pub cooldown: f32,
    /// 1 warm, 0 frozen through.
    pub warm: f32,
    /// Seconds left without a shadow.
    pub ghost: f32,
}

impl Body {
    pub fn new(at: V) -> Self {
        Self { at, face: v(0.0, 1.0), warm: 1.0, ghost: GHOST, ..Self::default() }
    }

    pub fn frozen(&self) -> bool {
        self.warm <= 0.0
    }

    /// One step of [`DT`]: `want` is the direction held (at most length one), `dash` whether
    /// the dash is pressed. Returns whether a dash began.
    pub fn step(&mut self, square: &Square, s: f32, want: V, dash: bool) -> bool {
        let want = if want.len() > 1.0 { want.unit() } else { want };
        self.dash = (self.dash - DT).max(0.0);
        self.cooldown = (self.cooldown - DT).max(0.0);
        self.ghost = (self.ghost - DT).max(0.0);
        if want.len() > 0.1 && self.dash <= 0.0 {
            self.face = want.unit();
        }
        let begins = dash && self.cooldown <= 0.0 && !self.frozen();
        if begins {
            self.dash = DASH_TIME;
            self.cooldown = DASH_COOLDOWN;
        }
        let go = if self.dash > 0.0 {
            self.face * DASH_SPEED
        } else {
            let pace = match (self.ghost > 0.0, self.frozen()) {
                (true, _) => 1.2,
                (_, true) => 0.6,
                _ => 1.0,
            };
            want * (SPEED * pace)
        };
        self.at = square.settle(self.at + go * DT);
        let change = if square.shaded(self.at, s) { -DT / COLD_IN } else { DT / WARM_IN };
        self.warm = (self.warm + change).clamp(0.0, 1.0);
        begins
    }
}

/// Whether `foot` stands on the shadow of a body at `owner` that is `tall` high. The shadow
/// counts from the owner's edge on, so of two who touch only one can stand on the other's.
pub fn on_shadow(foot: V, owner: V, tall: f32, fall: V) -> bool {
    let near = owner + fall.unit() * CATCH_REACH.min(fall.len() * tall);
    seg_dist(foot, near, owner + fall * tall) < CATCH_REACH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_goes_from_east_to_west() {
        let (morning, noon, evening) = (shadow_fall(0.0), shadow_fall(DAY * 0.46), shadow_fall(DAY));
        assert!(morning.x < -1.0 && evening.x > 2.5);
        assert!(noon.len() < 0.7 && noon.y > 0.0);
        assert!(evening.len() > morning.len());
    }

    #[test]
    fn there_is_always_sun_and_shade() {
        for seed in 0..60 {
            let sq = Square::new(seed);
            assert!(sq.things.len() >= 15, "seed {seed}: {}", sq.things.len());
            for s in [0.0, 30.0, 60.0, 90.0, 105.0, 120.0] {
                let (mut open, mut lit) = (0, 0);
                for x in 0..56 {
                    for y in 0..38 {
                        let p = v(x as f32 + 0.5, y as f32 + 0.5);
                        if sq.free(p, 0.0) {
                            open += 1;
                            lit += usize::from(!sq.shaded(p, s));
                        }
                    }
                }
                let share = lit as f32 / open as f32;
                assert!((0.4..0.99).contains(&share), "seed {seed} second {s}: {share}");
            }
        }
    }

    #[test]
    fn a_house_shades_the_side_away_from_the_sun() {
        let house = Thing { kind: Kind::House, at: v(20.0, 20.0), hx: 2.0, hy: 2.0, low: 0.0, high: 3.0 };
        let sq = Square { things: vec![house], clouds: vec![] };
        assert!(sq.shaded(v(24.0, 20.5), DAY) && !sq.shaded(v(16.0, 20.0), DAY));
        assert!(sq.shaded(v(16.0, 20.5), 0.0) && !sq.shaded(v(24.0, 20.0), 0.0));
    }

    #[test]
    fn bodies_stay_out_of_things_and_on_the_square() {
        for seed in 0..30 {
            let sq = Square::new(seed);
            let mut r = Rng::new(seed);
            let mut b = Body::new(sq.settle(v(5.0, 5.0)));
            let mut want = v(1.0, 0.0);
            for i in 0..3000 {
                if i % 20 == 0 {
                    want = v(r.range(-1.0, 1.0), r.range(-1.0, 1.0));
                }
                b.step(&sq, 10.0, want, i % 7 == 0);
                assert!(sq.free(b.at, -0.02), "seed {seed} {:?}", b.at);
            }
        }
    }

    #[test]
    fn shade_freezes_and_sun_warms() {
        let sq = Square { things: vec![Thing { kind: Kind::Tree, at: v(20.0, 20.0), hx: 9.0, hy: 9.0, low: 1.0, high: 3.0 }], clouds: vec![] };
        let mut b = Body::new(v(22.0, 20.0));
        for _ in 0..(COLD_IN * 31.0) as u32 {
            b.step(&sq, 55.0, V::default(), false);
        }
        assert!(b.frozen() && !b.step(&sq, 55.0, V::default(), true));
        b.at = v(50.0, 5.0);
        for _ in 0..(WARM_IN * 31.0) as u32 {
            b.step(&sq, 55.0, V::default(), false);
        }
        assert_eq!(b.warm, 1.0);
    }

    #[test]
    fn a_shadow_is_caught_only_on_the_side_it_falls() {
        let fall = shadow_fall(DAY);
        let me = v(10.0, 10.0);
        assert!(on_shadow(me + fall, me, 1.5, fall));
        assert!(!on_shadow(me - fall, me, 1.5, fall));
        for s in [0.0, 55.0, DAY] {
            let f = shadow_fall(s);
            let close = me + f.unit() * 0.4;
            assert!(on_shadow(close, me, 1.5, f) && !on_shadow(me, close, 1.5, f));
        }
        assert!(tallness(60) > tallness(0) && tallness(1000) == tallness(60));
        assert_eq!((loot(0), loot(1), loot(10)), (0, 1, 4));
    }
}
