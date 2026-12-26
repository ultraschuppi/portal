//! The list of the best days, in one JSON file.

use crate::room::Result as Day;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io, path::PathBuf};

/// More players than this are not kept; those with the smallest best day go first.
const MAX: usize = 5000;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Entry {
    pub name: String,
    /// Most light at the end of a day.
    pub best: u32,
    pub days: u32,
    /// Days won against other people.
    pub wins: u32,
    pub catches: u32,
}

pub struct Store {
    file: PathBuf,
    players: HashMap<String, Entry>,
}

impl Store {
    pub fn open(folder: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&folder)?;
        let file = folder.join("players.json");
        let players = match std::fs::read(&file) {
            // A broken file is an error, not an empty list that would overwrite it.
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => HashMap::new(),
            Err(e) => return Err(e),
        };
        Ok(Self { file, players })
    }

    /// The name this player used last.
    pub fn name(&self, id: u128) -> Option<String> {
        self.players.get(&format!("{id:032x}")).map(|e| e.name.clone())
    }

    /// Adds the results of a day. Whoever did nothing at all is not written down.
    pub fn add(&mut self, day: Vec<Day>) -> bool {
        let mut changed = false;
        for r in day.into_iter().filter(|r| r.light > 0 || r.catches > 0) {
            let e = self.players.entry(format!("{:032x}", r.id)).or_default();
            e.name = r.name;
            e.best = e.best.max(r.light);
            e.days += 1;
            e.wins += u32::from(r.won);
            e.catches += r.catches;
            changed = true;
        }
        if self.players.len() > MAX {
            let mut order: Vec<(u32, String)> = self.players.iter().map(|(k, e)| (e.best, k.clone())).collect();
            order.sort();
            for (_, k) in order.into_iter().take(self.players.len() - MAX) {
                self.players.remove(&k);
            }
        }
        changed
    }

    pub fn save(&self) -> io::Result<()> {
        let new = self.file.with_extension("new");
        std::fs::write(&new, serde_json::to_vec(&self.players)?)?;
        std::fs::rename(new, &self.file)
    }

    /// The ten best days, with the players' ids for their crests.
    pub fn top(&self) -> String {
        let mut list: Vec<_> = self.players.iter().collect();
        list.sort_by(|a, b| (b.1.best, b.1.wins, b.0).cmp(&(a.1.best, a.1.wins, a.0)));
        let rows: Vec<_> = list
            .into_iter()
            .take(10)
            .map(|(id, e)| serde_json::json!({"id": id, "name": e.name, "best": e.best, "wins": e.wins, "catches": e.catches}))
            .collect();
        serde_json::Value::from(rows).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_add_up_and_survive() {
        let folder = std::env::temp_dir().join(format!("schattenfang-test-{}", std::process::id()));
        let mut s = Store::open(folder.clone()).unwrap();
        let day = |light, won| vec![Day { id: 5, name: "Ada".into(), light, catches: 2, won }, Day { id: 6, name: "Idle".into(), light: 0, catches: 0, won: false }];
        assert!(s.add(day(9, true)) && s.add(day(4, false)));
        s.save().unwrap();
        let s = Store::open(folder.clone()).unwrap();
        assert_eq!((s.name(5).as_deref(), s.name(6)), (Some("Ada"), None));
        assert!(s.top().contains("\"best\":9") && s.top().contains("\"catches\":4") && s.top().contains("\"wins\":1"));
        std::fs::write(folder.join("players.json"), "{broken").unwrap();
        assert!(Store::open(folder.clone()).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
