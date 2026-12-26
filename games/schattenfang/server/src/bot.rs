//! Players for a square that has too few. They see what a player sees: a shadow only where it
//! falls into the sun, and they look again only a few times a second.

use crate::room::{Player, Spark};
use schattenfang_rules::{HEIGHT, RADIUS, Rng, Square, V, WIDTH, seg_dist, tallness, v};

pub struct Bot {
    rng: Rng,
    /// Ticks until it looks again.
    wait: u32,
    heading: V,
    dash: bool,
    /// How eager it is to hunt rather than gather, 0 to 1.
    temper: f32,
    was: V,
    stuck: u32,
    detour: u32,
    /// Catches so far, and looks to go on gathering after the last one.
    had: u32,
    rest: u32,
}

impl Bot {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let temper = rng.range(0.25, 1.0);
        Self { rng, wait: 0, heading: v(0.0, 1.0), dash: false, temper, was: V::default(), stuck: 0, detour: 0, had: 0, rest: 12 }
    }

    pub fn decide(&mut self, me: usize, all: &[Player], sparks: &[Spark], square: &Square, s: f32, fall: V) -> (V, bool) {
        if self.wait > 0 {
            self.wait -= 1;
            return (self.heading, std::mem::take(&mut self.dash));
        }
        self.wait = 5 + self.rng.next() % 5;
        let my = &all[me];
        let at = my.body.at;
        self.stuck = if (at - self.was).len() < 0.4 { self.stuck + 1 } else { 0 };
        self.was = at;
        if self.stuck >= 3 {
            (self.stuck, self.detour) = (0, 4);
            self.heading = v(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0)).unit();
        }
        if self.detour > 0 {
            self.detour -= 1;
            self.heading = self.way(square, at, self.heading);
            return (self.heading, false);
        }

        // After a catch it leaves the others alone for a while.
        self.rest = if my.catches != self.had { 12 + self.rng.next() % 16 } else { self.rest.saturating_sub(1) };
        self.had = my.catches;

        let tip = fall * tallness(my.light);
        let hunter = all
            .iter()
            .enumerate()
            .filter(|(i, o)| *i != me && !o.shaded && o.body.ghost <= 0.0)
            .map(|(_, o)| (seg_dist(o.body.at, at, at + tip), o.body.at))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let cold = my.body.warm < 0.3;
        let visible = !my.shaded && my.body.ghost <= 0.0;

        let mut goal = None;
        if visible
            && let Some((near, from)) = hunter
            && near < 2.6
        {
            // Turn the shadow away: run past the hunter's side, towards where the shadow falls,
            // or into the shade when it is close.
            let shade = if cold { None } else { self.shade(square, at, s) };
            let side = v(-fall.y, fall.x).unit();
            let side = if side.dot(from - at) > 0.0 { side * -1.0 } else { side };
            goal = Some(shade.unwrap_or(at + (side + fall.unit() * 0.6) * 5.0));
            self.dash = near < 1.4 && self.rng.unit() < 0.35;
        }
        if goal.is_none() && self.rest == 0 && !cold && my.body.ghost <= 0.0 {
            // The nearest shadow that can be stepped on.
            let prey = all
                .iter()
                .enumerate()
                .filter(|(i, o)| *i != me && !o.shaded && o.body.ghost <= 0.0)
                .map(|(_, o)| {
                    let spot = o.body.at + fall * (tallness(o.light) * 0.6);
                    (spot, (spot - at).len() - o.light as f32 * 0.1)
                })
                .filter(|(spot, _)| !square.shaded(*spot, s))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((spot, far)) = prey
                && far < 3.0 + 7.0 * self.temper
            {
                goal = Some(spot);
                self.dash = far < 3.0 && self.rng.unit() < 0.2;
            }
        }
        let goal = goal.unwrap_or_else(|| {
            sparks
                .iter()
                .filter(|k| !my.shaded || !cold || !square.shaded(k.at, s))
                .map(|k| (k.at, (k.at - at).len()))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(v(WIDTH / 2.0, HEIGHT / 2.0 + 4.0), |k| k.0)
        });
        self.heading = self.way(square, at, (goal - at).unit());
        (self.heading, std::mem::take(&mut self.dash))
    }

    /// The nearest shade within a few steps.
    fn shade(&self, square: &Square, at: V, s: f32) -> Option<V> {
        for r in [1.5, 3.0, 4.5] {
            for i in 0..12 {
                let p = at + turn(v(r, 0.0), i as f32 * std::f32::consts::TAU / 12.0);
                if square.shaded(p, s) && square.free(p, 0.0) {
                    return Some(p);
                }
            }
        }
        None
    }

    /// The direction nearest to `want` that does not run into something.
    fn way(&self, square: &Square, at: V, want: V) -> V {
        let mut best = (f32::MIN, want);
        for i in 0..16 {
            let d = turn(want, i as f32 * std::f32::consts::TAU / 16.0);
            let clear = [0.5, 1.1, 1.8].iter().take_while(|l| square.free(at + d * **l, -RADIUS * 0.1)).count();
            // A little loyalty to the last direction keeps it from trembling at a corner.
            let score = d.dot(want) + 0.35 * d.dot(self.heading) - (3 - clear) as f32 * 0.8;
            if score > best.0 {
                best = (score, d);
            }
        }
        best.1
    }
}

fn turn(d: V, a: f32) -> V {
    let (sin, cos) = a.sin_cos();
    v(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
}
