//! When the controlled athlete earns gold or buys an item (1.7.10), for the
//! gold and purchase sounds. Read only: it never changes gold, items or the
//! match.
//!
//! The game has no "gold received" event, so the worker compares the HUD's
//! samples of the controlled athlete (every 6 ticks): gold, kills, assists,
//! CS and owned items.
//!
//! - Gold rises with kills, assists or CS: one gold hit per CS, and one
//!   for a kill or assist (a kill and an assist together are one hit).
//! - Gold rises with no counter change: a team reward (towers, Serpent,
//!   Morgard) or passive income. Passive income is the rise that keeps
//!   repeating; it is learned in each match, so a database that changes the
//!   amounts is followed. Until it is learned these rises stay silent (a
//!   missed tower sound is better than a sound every few seconds).
//! - Gold rises while an item leaves (selling): silent.
//! - Gold falls while an item arrives (buying or upgrading): the purchase
//!   sound, once for everything bought in one sample, unless it already
//!   played at the shop click (`ui_sound::bought_at_click`; such a buy goes
//!   through within the next few samples, so the note expires after that).
//!
//! Runs on the worker thread for the controlled athlete only (the caller
//! turns everyone else away) and hands results to `ui_sound` lock-free.
use crate::{native_timing::MatchKey, Logger};
use std::{collections::HashMap, sync::Mutex};

/// A non-counter rise counts as passive income once seen this often.
const LEARNED_AFTER: u32 = 3;
/// A non-counter rise sounds when it is more than this many passive ticks
/// (two passive ticks can fall in one sample).
const PASSIVE_SPAN: usize = 2;
/// The most gold hits one sample asks for (an area spell's wave clear).
const MOST_HITS: u64 = 6;
/// Live samples a purchase heard at the click waits to go through.
const CLICK_WAIT: u8 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub key: MatchKey,
    pub player: usize,
    pub tick: usize,
    pub gold: usize,
    pub kills: usize,
    pub assists: usize,
    pub cs: usize,
    pub items: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Gold { hits: u64, team: bool },
    Purchase,
}

#[derive(Default)]
pub struct Watch {
    last: Option<Sample>,
    /// Non-counter rises seen this match: amount -> times.
    rises: HashMap<usize, u32>,
    learned: Option<usize>,
    /// Purchases heard at the click, and live samples left to see them.
    heard_at_click: u64,
    click_wait: u8,
}
impl Watch {
    /// `n` purchases already heard at the shop click.
    pub fn heard_at_click(&mut self, n: u64) {
        if n > 0 {
            self.heard_at_click += n;
            self.click_wait = CLICK_WAIT;
        }
    }
    /// The next sample. `live`: the match is running under the player's
    /// control; otherwise the baseline is dropped and nothing sounds (the
    /// starting gold and items at load, AI control). A pause sends no
    /// samples, so the baseline holds across it.
    pub fn observe(&mut self, s: Sample, live: bool, log: &mut Vec<String>) -> Vec<Heard> {
        let same = |a: &Sample| a.key == s.key && a.player == s.player;
        if self.last.as_ref().is_some_and(|a| a.key != s.key) {
            self.rises.clear();
            self.learned = None;
        }
        let Some(old) = self
            .last
            .take()
            .filter(|a| live && same(a) && a.tick < s.tick)
        else {
            self.last = live.then_some(s);
            return Vec::new();
        };
        let mut heard = Vec::new();
        let (added, removed) = changes(&old.items, &s.items);
        let waited = self.click_wait;
        self.click_wait = waited.saturating_sub(1);
        if waited == 0 {
            self.heard_at_click = 0;
        }
        let takedown = s.kills > old.kills || s.assists > old.assists;
        let steps = s.cs.saturating_sub(old.cs) as u64 + u64::from(takedown);
        if s.gold < old.gold && added {
            let at_click = self.heard_at_click > 0;
            if at_click {
                self.heard_at_click -= 1;
            } else {
                heard.push(Heard::Purchase);
            }
            log.push(format!(
                "GOLD purchase gold={}->{} items={:?} heard_at_click={at_click} tick={}",
                old.gold, s.gold, s.items, s.tick
            ));
        } else if s.gold > old.gold {
            let rise = s.gold - old.gold;
            let why = if steps > 0 {
                heard.push(Heard::Gold {
                    hits: steps.min(MOST_HITS),
                    team: false,
                });
                "counter"
            } else if removed {
                "sold"
            } else {
                let times = self.rises.entry(rise).or_default();
                *times += 1;
                let learned = self
                    .rises
                    .iter()
                    .filter(|(_, n)| **n >= LEARNED_AFTER)
                    .max_by_key(|(amount, n)| (**n, std::cmp::Reverse(**amount)))
                    .map(|(amount, _)| *amount);
                if learned != self.learned {
                    self.learned = learned;
                    log.push(format!("GOLD passive learned={learned:?} tick={}", s.tick));
                }
                match self.learned {
                    Some(passive) if rise > passive * PASSIVE_SPAN => {
                        heard.push(Heard::Gold {
                            hits: 1,
                            team: true,
                        });
                        "team"
                    }
                    Some(passive) if rise == passive => "passive",
                    Some(_) => "passive-like",
                    None => "learning",
                }
            };
            // Every rise but the plain passive tick, so a test match shows
            // why each one sounded or not.
            if why != "passive" {
                log.push(format!(
                    "GOLD rise +{rise} kills+{} assists+{} cs+{} -> {why} passive={:?} tick={}",
                    s.kills.saturating_sub(old.kills),
                    s.assists.saturating_sub(old.assists),
                    s.cs.saturating_sub(old.cs),
                    self.learned,
                    s.tick
                ));
            }
        }
        self.last = Some(s);
        heard
    }
}
/// Whether any item arrived, and whether any left, between two item lists
/// (each a multiset of item keys).
fn changes(old: &[String], new: &[String]) -> (bool, bool) {
    let mut count: HashMap<&str, i32> = HashMap::new();
    for k in old {
        *count.entry(k).or_default() -= 1;
    }
    for k in new {
        *count.entry(k).or_default() += 1;
    }
    (
        count.values().any(|n| *n > 0),
        count.values().any(|n| *n < 0),
    )
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// Worker side: the controlled athlete's sample; queues the sounds.
pub fn observe(sample: Sample, live: bool, logger: &Logger) {
    let mut lines = Vec::new();
    let heard = match WATCH.lock() {
        Ok(mut w) => {
            let w = w.get_or_insert_with(Watch::default);
            w.heard_at_click(crate::ui_sound::take_played_at_click());
            w.observe(sample, live, &mut lines)
        }
        Err(_) => return,
    };
    for line in lines {
        logger.write(&line);
    }
    for h in heard {
        match h {
            Heard::Gold { hits, .. } => crate::ui_sound::gold(hits),
            Heard::Purchase => crate::ui_sound::purchase(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(tick: usize, gold: usize) -> Sample {
        Sample {
            key: (1, 2, 3),
            player: 4,
            tick,
            gold,
            kills: 0,
            assists: 0,
            cs: 0,
            items: vec!["sword".into()],
        }
    }
    fn run(w: &mut Watch, s: Sample) -> Vec<Heard> {
        w.observe(s, true, &mut Vec::new())
    }
    #[test]
    fn counters_sound_passive_income_stays_silent_and_team_rewards_sound_once_learned() {
        let mut w = Watch::default();
        assert!(
            run(&mut w, at(6, 500)).is_empty(),
            "first sample is the baseline"
        );
        // A tower before passive income is learned: silent.
        assert!(run(&mut w, at(12, 650)).is_empty());
        // Passive ticks of 3 gold: silent while learned.
        let mut gold = 650;
        for k in 0..4 {
            gold += 3;
            assert!(run(&mut w, at(18 + k * 6, gold)).is_empty());
        }
        assert_eq!(w.learned, Some(3));
        // Two passive ticks in one sample: still silent.
        gold += 6;
        assert!(run(&mut w, at(60, gold)).is_empty());
        // Last-hitting two minions at once (with a passive tick): two hits.
        let mut s = at(66, gold + 3 + 40);
        s.cs = 2;
        assert_eq!(
            run(&mut w, s.clone()),
            vec![Heard::Gold {
                hits: 2,
                team: false
            }]
        );
        // A kill and an assist in one sample: one hit.
        let mut k = s.clone();
        k.tick = 69;
        k.gold += 300;
        k.kills = 1;
        k.assists = 1;
        assert_eq!(
            run(&mut w, k),
            vec![Heard::Gold {
                hits: 1,
                team: false
            }]
        );
        // A tower far away: no counter, well above passive.
        let mut t = s.clone();
        t.tick = 72;
        t.gold += 300 + 150;
        (t.kills, t.assists) = (1, 1);
        assert_eq!(
            run(&mut w, t),
            vec![Heard::Gold {
                hits: 1,
                team: true
            }]
        );
    }
    #[test]
    fn buying_sounds_once_selling_is_silent_and_a_new_match_or_athlete_starts_over() {
        let mut w = Watch::default();
        run(&mut w, at(6, 1000));
        // Buying two items in one sample: one purchase sound.
        let mut buy = at(12, 200);
        buy.items = vec!["sword".into(), "boots".into(), "ring".into()];
        assert_eq!(run(&mut w, buy.clone()), vec![Heard::Purchase]);
        // An upgrade replaces an item: still a purchase.
        let mut up = buy.clone();
        up.tick = 18;
        up.gold = 50;
        up.items = vec!["great_sword".into(), "boots".into(), "ring".into()];
        assert_eq!(run(&mut w, up.clone()), vec![Heard::Purchase]);
        // Selling: gold rises, an item leaves.
        let mut sell = up.clone();
        sell.tick = 24;
        sell.gold = 300;
        sell.items.pop();
        assert!(run(&mut w, sell.clone()).is_empty());
        // Another athlete (the spectating deck) or a new match: baseline only.
        let mut other = sell.clone();
        other.tick = 30;
        other.player = 7;
        other.gold = 2000;
        assert!(run(&mut w, other).is_empty());
        // Not live (AI control, loading): nothing, and no baseline kept.
        let mut quiet = sell.clone();
        quiet.tick = 36;
        quiet.cs = 5;
        quiet.gold = 400;
        assert!(w.observe(quiet.clone(), false, &mut Vec::new()).is_empty());
        quiet.tick = 42;
        assert!(
            run(&mut w, quiet).is_empty(),
            "first live sample is the baseline"
        );
    }
    #[test]
    fn a_purchase_heard_at_the_click_stays_silent_once_and_the_note_expires() {
        let mut w = Watch::default();
        run(&mut w, at(6, 1000));
        w.heard_at_click(1);
        let mut buy = at(12, 400);
        buy.items.push("boots".into());
        assert!(run(&mut w, buy.clone()).is_empty(), "heard at the click");
        let mut next = buy.clone();
        next.tick = 18;
        next.gold = 100;
        next.items.push("ring".into());
        assert_eq!(run(&mut w, next.clone()), vec![Heard::Purchase]);
        // A click whose buy never goes through: the note expires.
        w.heard_at_click(1);
        let mut quiet = next.clone();
        for tick in [24, 30, 36] {
            quiet.tick = tick;
            assert!(run(&mut w, quiet.clone()).is_empty());
        }
        let mut later = quiet.clone();
        later.tick = 42;
        later.gold = 50;
        later.items.push("cape".into());
        assert_eq!(run(&mut w, later), vec![Heard::Purchase]);
    }
    #[test]
    fn item_changes_compare_as_multisets() {
        let v = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(changes(&v(&["a", "a"]), &v(&["a"])), (false, true));
        assert_eq!(changes(&v(&["a"]), &v(&["a", "a"])), (true, false));
        assert_eq!(changes(&v(&["a", "b"]), &v(&["b", "a"])), (false, false));
    }
}
