//! One square with its players: the day, the catches, the light. Knows nothing of sockets;
//! what the players have to be told collects in `events` and in the messages the hub asks for.

use crate::bot::Bot;
use schattenfang_rules::{
    Body, DAY, DT, GHOST, HEIGHT, Rng, Square, TICK, V, WIDTH, bounty, loot, on_shadow, shadow_fall, tallness, v,
};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

pub const MAX_HUMANS: usize = 12;
/// Bots fill the square up to this many players.
const FILL: usize = 6;
/// Seconds between two days.
const NIGHT: f32 = 12.0;
const PICK_UP: f32 = 0.95;
/// Inputs that may wait; more are thrown away.
const QUEUE: usize = 8;
/// Steps without an input until the player counts as standing still.
const STARVED: u32 = 8;

const BOT_NAMES: [&str; 8] = ["Funzel", "Irrlicht", "Motte", "Glimm", "Zwielicht", "Docht", "Laterna", "Dämmer"];

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub seq: u32,
    pub want: V,
    pub dash: bool,
}

pub struct Player {
    pub slot: u32,
    /// The pass's player id; bots have none.
    pub id: Option<u128>,
    pub name: String,
    pub body: Body,
    pub light: u32,
    pub catches: u32,
    pub shaded: bool,
    queue: VecDeque<Input>,
    pub ack: u32,
    /// Steps the player may still take: one more every tick, so nobody runs faster by sending more.
    budget: u32,
    starved: u32,
    chill: f32,
    bot: Option<Bot>,
}

pub struct Spark {
    id: u32,
    pub at: V,
}

/// One player's result of a day.
pub struct Result {
    pub id: u128,
    pub name: String,
    pub light: u32,
    pub catches: u32,
    pub won: bool,
}

pub struct Room {
    seed: u32,
    pub square: Square,
    /// Second of the day.
    pub s: f32,
    /// Seconds of night left; 0 while it is day.
    pub night: f32,
    pub players: Vec<Player>,
    pub sparks: Vec<Spark>,
    /// What players had when they left, in case they come back the same day.
    left: HashMap<u128, (u32, u32)>,
    events: Vec<Value>,
    rng: Rng,
    next: u32,
    spark_wait: f32,
    /// Ticks without a human.
    pub empty: u32,
    pub roster_changed: bool,
    pub day_began: bool,
}

fn round(x: f32) -> f64 {
    (f64::from(x) * 100.0).round() / 100.0
}

impl Room {
    pub fn new(seed: u32) -> Self {
        let mut room = Self {
            seed,
            square: Square::new(seed),
            s: 0.0,
            night: 0.0,
            players: Vec::new(),
            sparks: Vec::new(),
            left: HashMap::new(),
            events: Vec::new(),
            rng: Rng::new(seed ^ 0x5eed),
            next: 1,
            spark_wait: 0.0,
            empty: 0,
            roster_changed: false,
            day_began: false,
        };
        room.first_sparks();
        room.fill();
        room
    }

    pub fn humans(&self) -> usize {
        self.players.iter().filter(|p| p.id.is_some()).count()
    }

    /// Whether this player was here earlier today.
    pub fn knows(&self, id: u128) -> bool {
        self.left.contains_key(&id)
    }

    fn slot(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// A free place, in the sun if one turns up soon, and not next to somebody.
    fn place(&mut self, apart: f32) -> V {
        let mut last = v(WIDTH / 2.0, 3.0);
        for i in 0..60 {
            let p = v(self.rng.range(1.5, WIDTH - 1.5), self.rng.range(1.5, HEIGHT - 1.5));
            if !self.square.free(p, 0.3) {
                continue;
            }
            last = p;
            let sunny = !self.square.shaded(p, self.s);
            let alone = self.players.iter().all(|o| (o.body.at - p).len() > apart);
            if i > 45 || (sunny && alone) {
                return p;
            }
        }
        self.square.settle(last)
    }

    fn add(&mut self, id: Option<u128>, name: String, bot: Option<Bot>) -> u32 {
        let slot = self.slot();
        let body = Body::new(self.place(6.0));
        self.players.push(Player {
            slot,
            id,
            name,
            body,
            light: 0,
            catches: 0,
            shaded: false,
            queue: VecDeque::new(),
            ack: 0,
            budget: 0,
            starved: 0,
            chill: 0.0,
            bot,
        });
        self.roster_changed = true;
        slot
    }

    pub fn join(&mut self, id: u128, name: String) -> u32 {
        let slot = self.add(Some(id), name, None);
        if let Some((light, catches)) = self.left.remove(&id) {
            let p = self.players.last_mut().unwrap();
            (p.light, p.catches) = (light, catches);
        }
        self.empty = 0;
        self.fill();
        slot
    }

    pub fn leave(&mut self, slot: u32) {
        if let Some(i) = self.players.iter().position(|p| p.slot == slot) {
            let p = self.players.remove(i);
            if let Some(id) = p.id
                && self.night <= 0.0
            {
                self.left.insert(id, (p.light, p.catches));
            }
            self.roster_changed = true;
            self.fill();
        }
    }

    /// Bots come and go so that there is always somebody to chase.
    fn fill(&mut self) {
        while self.players.len() < FILL {
            let taken: Vec<&str> = self.players.iter().filter(|p| p.id.is_none()).map(|p| p.name.as_str()).collect();
            let from = self.rng.next() as usize;
            let name = (0..BOT_NAMES.len()).map(|i| BOT_NAMES[(from + i) % BOT_NAMES.len()]).find(|n| !taken.contains(n));
            let bot = Bot::new(self.rng.next());
            self.add(None, name.unwrap_or("Docht").to_owned(), Some(bot));
        }
        while self.players.len() > FILL {
            // The bot with the least light goes.
            let Some(i) = (0..self.players.len()).filter(|i| self.players[*i].id.is_none()).min_by_key(|i| self.players[*i].light) else { break };
            self.players.remove(i);
            self.roster_changed = true;
        }
    }

    pub fn input(&mut self, slot: u32, input: Input) {
        if let Some(p) = self.players.iter_mut().find(|p| p.slot == slot)
            && p.queue.len() < QUEUE
            && input.seq > p.queue.back().map_or(p.ack, |i| i.seq)
        {
            p.queue.push_back(input);
        }
    }

    fn first_sparks(&mut self) {
        self.sparks.clear();
        while self.sparks.len() < 14 {
            self.new_spark();
        }
    }

    fn new_spark(&mut self) {
        let spark = Spark { at: self.place(2.0), id: self.slot() };
        self.events.push(json!(["spark", spark.id, round(spark.at.x), round(spark.at.y)]));
        self.sparks.push(spark);
    }

    /// One tick. At sunset it returns the day's results.
    pub fn tick(&mut self) -> Option<Vec<Result>> {
        self.empty = if self.humans() == 0 { self.empty + 1 } else { 0 };
        if self.night > 0.0 {
            self.night -= DT;
            for p in &mut self.players {
                // Nobody moves at night, but the browsers' inputs are used up.
                if let Some(last) = p.queue.drain(..).next_back() {
                    p.ack = last.seq;
                }
            }
            if self.night <= 0.0 {
                self.new_day();
            }
            return None;
        }
        self.s += DT;
        if self.s >= DAY {
            self.s = DAY;
            self.night = NIGHT;
            return Some(self.sunset());
        }
        self.think();
        self.walk();
        self.catch();
        self.gather();
        None
    }

    fn new_day(&mut self) {
        self.night = 0.0;
        self.s = 0.0;
        self.seed = self.rng.next();
        self.square = Square::new(self.seed);
        self.left.clear();
        for i in 0..self.players.len() {
            let body = Body::new(self.place(6.0));
            let p = &mut self.players[i];
            p.body = body;
            (p.light, p.catches, p.chill, p.shaded) = (0, 0, 0.0, false);
        }
        self.first_sparks();
        self.events.clear();
        self.day_began = true;
    }

    /// Players from the most light to the least.
    fn ranking(&self) -> Vec<&Player> {
        let mut list: Vec<&Player> = self.players.iter().collect();
        list.sort_by_key(|p| std::cmp::Reverse((p.light, p.catches)));
        list
    }

    fn sunset(&mut self) -> Vec<Result> {
        let ranking = self.ranking();
        let rows: Vec<Value> = ranking.iter().map(|p| json!([p.slot, p.light, p.catches])).collect();
        // A day against bots alone is no win for the list.
        let contest = self.humans() > 1;
        let results = ranking
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                Some(Result { id: p.id?, name: p.name.clone(), light: p.light, catches: p.catches, won: contest && i == 0 && p.light > 0 })
            })
            .collect();
        self.events.push(json!(["end", rows]));
        results
    }

    fn think(&mut self) {
        let fall = shadow_fall(self.s);
        for i in 0..self.players.len() {
            let Some(mut bot) = self.players[i].bot.take() else { continue };
            let (want, dash) = bot.decide(i, &self.players, &self.sparks, &self.square, self.s, fall);
            let p = &mut self.players[i];
            p.bot = Some(bot);
            p.queue.clear();
            p.queue.push_back(Input { seq: p.ack.wrapping_add(1), want, dash });
        }
    }

    fn walk(&mut self) {
        for p in &mut self.players {
            p.budget = (p.budget + 1).min(6);
            // Normally one input per tick; two while catching up after a stall.
            let steps = if p.queue.len() > 2 { 2 } else { 1 };
            for _ in 0..steps {
                if p.budget == 0 {
                    break;
                }
                let input = match p.queue.pop_front() {
                    Some(i) => {
                        p.starved = 0;
                        p.ack = i.seq;
                        i
                    }
                    None => {
                        p.starved += 1;
                        if p.starved < STARVED {
                            break;
                        }
                        Input::default()
                    }
                };
                p.budget -= 1;
                if p.body.step(&self.square, self.s, input.want, input.dash) {
                    self.events.push(json!(["dash", p.slot]));
                }
            }
            p.shaded = self.square.shaded(p.body.at, self.s);
            // Frozen through: the light goes out, one by one.
            p.chill = if p.body.frozen() { p.chill + DT } else { 0.0 };
            if p.chill >= 1.0 {
                p.chill -= 1.0;
                p.light = p.light.saturating_sub(1);
            }
        }
    }

    /// In the sun and with a shadow: only those catch and are caught.
    fn catch(&mut self) {
        let fall = shadow_fall(self.s);
        for a in 0..self.players.len() {
            let open = |p: &Player| !p.shaded && p.body.ghost <= 0.0;
            if !open(&self.players[a]) {
                continue;
            }
            let foot = self.players[a].body.at;
            let Some(b) = (0..self.players.len()).find(|&b| {
                let o = &self.players[b];
                a != b && open(o) && on_shadow(foot, o.body.at, tallness(o.light), fall)
            }) else {
                continue;
            };
            let victim = &mut self.players[b];
            let taken = loot(victim.light);
            victim.light -= taken;
            victim.body.ghost = GHOST;
            victim.body.cooldown = 0.0;
            let of = victim.slot;
            let gain = taken + bounty(self.s);
            let hunter = &mut self.players[a];
            hunter.light += gain;
            hunter.catches += 1;
            let by = hunter.slot;
            self.events.push(json!(["catch", by, of, gain, taken]));
        }
    }

    fn gather(&mut self) {
        for p in &mut self.players {
            let (light, events) = (&mut p.light, &mut self.events);
            self.sparks.retain(|k| {
                let hit = (k.at - p.body.at).len() < PICK_UP;
                if hit {
                    *light += 1;
                    events.push(json!(["take", k.id, p.slot]));
                }
                !hit
            });
        }
        self.spark_wait -= DT;
        if self.spark_wait <= 0.0 && self.sparks.len() < 8 + 2 * self.players.len() {
            self.spark_wait = 0.45;
            self.new_spark();
        }
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// The part of a snapshot that is the same for everybody, without the closing brace. The
    /// events in it are handed out once.
    pub fn snapshot(&mut self) -> String {
        let players: Vec<Value> = self
            .players
            .iter()
            .map(|p| {
                let b = &p.body;
                let flags = u32::from(p.shaded) | u32::from(b.ghost > 0.0) << 1 | u32::from(b.dash > 0.0) << 2 | u32::from(b.frozen()) << 3;
                json!([p.slot, round(b.at.x), round(b.at.y), round(b.face.x), round(b.face.y), p.light, flags, p.catches])
            })
            .collect();
        let text = json!({"t": "s", "s": round(self.s), "n": round(self.night), "p": players, "e": std::mem::take(&mut self.events)}).to_string();
        text[..text.len() - 1].to_owned()
    }

    /// What only this player gets: the last input used and the exact body, to go on from.
    pub fn own(p: &Player) -> String {
        let b = &p.body;
        format!(",\"a\":{},\"me\":{}}}", p.ack, json!([b.at.x, b.at.y, b.face.x, b.face.y, b.dash, b.cooldown, b.warm, b.ghost]))
    }

    pub fn day_message(&self) -> String {
        let sparks: Vec<Value> = self.sparks.iter().map(|k| json!([k.id, round(k.at.x), round(k.at.y)])).collect();
        json!({"t": "day", "seed": self.seed, "s": round(self.s), "k": sparks}).to_string()
    }

    pub fn roster_message(&self) -> String {
        let who: Vec<Value> = self.players.iter().map(|p| json!([p.slot, p.name, p.id.map(|i| format!("{i:032x}"))])).collect();
        json!({"t": "who", "p": who}).to_string()
    }
}

/// Ticks a square without humans is kept, for somebody who only reloads the page.
pub const KEEP_EMPTY: u32 = 20 * TICK;

#[cfg(test)]
mod tests {
    use super::*;

    fn bare() -> Room {
        let mut r = Room::new(1);
        r.square = Square { things: vec![], clouds: vec![] };
        r.players.clear();
        r.sparks.clear();
        r.spark_wait = 1e9;
        r
    }

    fn put(r: &mut Room, id: u128, at: V, light: u32) -> u32 {
        let slot = r.add(Some(id), format!("p{id}"), None);
        let p = r.players.last_mut().unwrap();
        p.body.at = at;
        p.body.ghost = 0.0;
        p.light = light;
        slot
    }

    #[test]
    fn stepping_on_a_shadow_takes_a_third() {
        let mut r = bare();
        r.s = 90.0;
        let fall = shadow_fall(90.0);
        let me = v(20.0, 20.0);
        put(&mut r, 1, me, 10);
        put(&mut r, 2, me + fall * 1.2, 2);
        r.tick();
        assert_eq!((r.players[0].light, r.players[1].light, r.players[1].catches), (6, 9, 1));
        assert!(r.players[0].body.ghost > 0.0);
        // Without a shadow nobody is caught again.
        r.tick();
        assert_eq!(r.players[0].light, 6);
    }

    #[test]
    fn in_the_shade_nobody_catches_or_is_caught() {
        use schattenfang_rules::{Kind, Thing};
        for shaded in [0, 1] {
            let mut r = bare();
            r.s = 100.0;
            let fall = shadow_fall(100.0);
            let me = v(20.0, 20.0);
            let at = [me, me + fall * 1.3];
            put(&mut r, 1, at[0], 10);
            put(&mut r, 2, at[1], 0);
            // A crown that shades exactly one of the two.
            r.square.things.push(Thing { kind: Kind::Tree, at: at[shaded] - fall * 3.0, hx: 0.9, hy: 0.9, low: 2.9, high: 3.1 });
            r.tick();
            assert!(r.players[shaded].shaded && !r.players[1 - shaded].shaded);
            assert_eq!(r.players[0].light, 10);
        }
    }

    #[test]
    fn sending_more_inputs_does_not_make_faster() {
        let mut r = bare();
        put(&mut r, 1, v(2.0, 30.0), 0);
        let mut seq = 0;
        for _ in 0..60 {
            for _ in 0..5 {
                seq += 1;
                r.input(r.players[0].slot, Input { seq, want: v(1.0, 0.0), dash: false });
            }
            r.tick();
        }
        assert!(r.players[0].body.at.x < 2.0 + 6.2 * 2.0 + 0.3, "{}", r.players[0].body.at.x);
    }

    #[test]
    fn silence_does_not_keep_warm() {
        let mut r = bare();
        put(&mut r, 1, v(20.0, 20.0), 5);
        r.square.things.push(schattenfang_rules::Thing {
            kind: schattenfang_rules::Kind::Tree, at: v(20.0, 20.0), hx: 15.0, hy: 15.0, low: 0.5, high: 3.0,
        });
        for _ in 0..12 * TICK {
            r.tick();
        }
        assert!(r.players[0].body.frozen() && r.players[0].light < 5);
    }

    #[test]
    fn coming_back_the_same_day_keeps_the_light() {
        let mut r = Room::new(3);
        assert_eq!((r.players.len(), r.humans()), (6, 0));
        let slot = r.join(7, "Ada".into());
        assert_eq!((r.players.len(), r.humans()), (6, 1));
        r.players.last_mut().unwrap().light = 9;
        r.leave(slot);
        assert!(r.knows(7));
        let slot = r.join(7, "Ada".into());
        assert_eq!(r.players.iter().find(|p| p.slot == slot).unwrap().light, 9);
    }

    /// Whole days of bots: they catch each other, nobody gets stuck in things, days follow.
    #[test]
    fn bots_play() {
        let (mut catches, mut light, mut still, mut moments) = (0, 0, 0, 0);
        let mut quarters = [0u32; 4];
        for seed in 0..12 {
            let mut r = Room::new(seed);
            let mut last: Vec<V> = r.players.iter().map(|p| p.body.at).collect();
            for t in 0.. {
                let had: u32 = r.players.iter().map(|p| p.catches).sum();
                let done = r.tick().is_some();
                quarters[((r.s / DAY * 4.0) as usize).min(3)] += r.players.iter().map(|p| p.catches).sum::<u32>() - had;
                if done {
                    catches += r.players.iter().map(|p| p.catches).sum::<u32>();
                    light += r.players.iter().map(|p| p.light).sum::<u32>();
                    break;
                }
                if t % (2 * TICK) == 0 {
                    for (p, l) in r.players.iter().zip(&mut last) {
                        moments += 1;
                        still += u32::from((p.body.at - *l).len() < 0.5);
                        *l = p.body.at;
                    }
                }
            }
            assert!(r.snapshot().contains("\"end\""));
            for _ in 0..(NIGHT * 31.0) as u32 {
                r.tick();
            }
            assert!(r.s < 2.0 && r.night <= 0.0 && r.day_began);
        }
        eprintln!("per day: {} catches ({:?} by quarter), {} light; standing still {still} of {moments}", catches / 12, quarters.map(|q| q / 12), light / 12);
        assert!((12 * 15..12 * 80).contains(&catches) && still * 5 < moments);
    }
}
