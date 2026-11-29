//! The mod's short sounds: clicks and switches in its windows, the denied
//! cast sound, the skill ready chime, and (1.7.10) the gold and purchase
//! sounds. All play on the client thread through the SDK's `play_sound`,
//! once at the end of each frame (`Sounds::flush`). Windows and the HUD ask
//! with `click()`, `switch()`, `denied()` and `ready()`; worker threads only
//! call `cast_denied()`, `gold()` and `purchase()`, which bump atomic
//! counters and never lock or call the game.
//!
//! Loudness: the Sound page's Mod sounds times the sound's kind (Sound
//! effects or Interface; see `Values::loudness`), under the game's own
//! sound effects volume.
//! The game accepts 0 to 1, so a file's own level is its loudest: the
//! files are saved at -1 dB peak, like the game's own (1.7.10-dev2).
use crate::Logger;
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU16, AtomicU64, Ordering},
    time::{Duration, Instant},
};

const SFX: &str = "asset/lt_direct_control/sound/sfx/";
/// The author's pick from ElevenLabs takes (1.7.10), `probe/sound/sfx/click.wav`:
/// a key press, for keys (the button row and anything drawn as a key).
const CLICK: &str = "asset/lt_direct_control/sound/sfx/click";
/// A light tick for the flat buttons of the shop and settings windows
/// (1.7.10-dev6, the author's pick), `probe/sound/sfx/window_click.wav`.
const WINDOW_CLICK: &str = "asset/lt_direct_control/sound/sfx/window_click";
const SWITCH_ON: &str = "asset/lt_direct_control/sound/sfx/switch_on";
const SWITCH_OFF: &str = "asset/lt_direct_control/sound/sfx/switch_off";
/// Kenney's "confirmation_001" (CC0), `probe/sound/sfx/skill_ready.wav`.
const READY: &str = "asset/lt_direct_control/sound/sfx/skill_ready";
/// Kenney's "error_008" (CC0), `probe/sound/sfx/cast_denied.wav`, chosen by
/// ear by the author (the game's click did not read as "cast failed").
const DENIED: &str = "asset/lt_direct_control/sound/sfx/cast_denied";
/// A coin sack set down with a coin strike on top (1.7.10).
const PURCHASE: &str = "asset/lt_direct_control/sound/sfx/purchase";
/// The gold coin (the author's own edit of an ElevenLabs take, 1.7.10-dev3)
/// at five pitches: -2, -1, 0, +1 and +2 semitones (dev7). The SDK has no
/// pitch setting, so each is its own file: `gold_0` to `gold_4`.
const GOLD_NOTES: usize = 5;
const DENIED_VOLUME: f32 = 0.4;
/// The chime file is used as shipped; its level is set here (0.6 since
/// 1.3.7: the author found 0.4 "a little quiet").
const READY_VOLUME: f32 = 0.6;
/// Mashing a key gives a steady tick, not a buzz.
const DENIED_GAP: Duration = Duration::from_millis(150);
/// A click and the pause or resume it causes a frame later sound once.
const CLICK_GAP: Duration = Duration::from_millis(100);
/// Gold hits from one moment (an area spell's kills) play this far apart.
const GOLD_GAP: Duration = Duration::from_millis(40);
/// The most gold hits waiting to play; more in one moment are dropped.
const GOLD_QUEUE: u64 = 6;
/// Each gold hit is 2.5 dB quieter per hit in the 150 ms before it, at
/// most 6 dB (the author's pick on sheet 13: volume only).
const DUCK_WINDOW: Duration = Duration::from_millis(150);

const R_CLICK: u16 = 1;
const R_DENIED: u16 = 2;
const R_READY: u16 = 4;
const R_SWITCH_ON: u16 = 8;
const R_SWITCH_OFF: u16 = 16;
const R_WINDOW_CLICK: u16 = 32;
const R_BOUGHT: u16 = 64;
static REQUESTS: AtomicU16 = AtomicU16::new(0);
/// Purchases whose sound already played at the shop click, for
/// `gold_watch` to leave silent when they go through.
static PLAYED_AT_CLICK: AtomicU64 = AtomicU64::new(0);
static CAST_DENIED: AtomicU64 = AtomicU64::new(0);
static GOLD: AtomicU64 = AtomicU64::new(0);
static PURCHASED: AtomicU64 = AtomicU64::new(0);

/// Worker side: a cast press the mod or the game turned away (not an
/// unlearned skill). Lock-free; the client frame decides whether it sounds.
pub fn cast_denied() {
    CAST_DENIED.fetch_add(1, Ordering::Relaxed);
}
/// Worker side: the controlled athlete earned gold, `hits` sounds' worth.
pub fn gold(hits: u64) {
    GOLD.fetch_add(hits, Ordering::Relaxed);
}
/// Worker side: the controlled athlete bought or upgraded an item.
pub fn purchase() {
    PURCHASED.fetch_add(1, Ordering::Relaxed);
}
pub fn click() {
    REQUESTS.fetch_or(R_CLICK, Ordering::Relaxed);
    #[cfg(test)]
    CLICK_CALLS.with(|n| n.set(n.get() + 1));
}
/// A flat button in the shop or settings window.
pub fn window_click() {
    REQUESTS.fetch_or(R_WINDOW_CLICK, Ordering::Relaxed);
}
/// The shop took a buy at base with the gold for it: the purchase sound
/// plays now, in place of the click, not when the next game tick buys it
/// (later still while the shop pauses the match).
pub fn bought_at_click() {
    REQUESTS.fetch_or(R_BOUGHT, Ordering::Relaxed);
    PLAYED_AT_CLICK.fetch_add(1, Ordering::Relaxed);
}
/// Worker side: purchases already heard at the click since the last call.
pub fn take_played_at_click() -> u64 {
    PLAYED_AT_CLICK.swap(0, Ordering::Relaxed)
}
/// An on/off switch flipped in a window; replaces the click this frame.
pub fn switch(on: bool) {
    REQUESTS.fetch_or(
        if on { R_SWITCH_ON } else { R_SWITCH_OFF },
        Ordering::Relaxed,
    );
}
/// A refused action in a window (a purchase the shop turned away).
pub fn denied() {
    REQUESTS.fetch_or(R_DENIED, Ordering::Relaxed);
}
pub fn ready() {
    REQUESTS.fetch_or(R_READY, Ordering::Relaxed);
    #[cfg(test)]
    READY_CALLS.with(|n| n.set(n.get() + 1));
}
#[cfg(test)]
thread_local! {
    /// Chime requests made on this thread (window identity tests).
    pub static READY_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Click sound requests made on this thread (window tests).
    pub static CLICK_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy)]
pub struct Config {
    /// How loud each kind plays, 0 to 1 (`Values::loudness`: Mod sounds
    /// times the kind's slider; 0 while muted).
    pub effects: f32,
    pub interface: f32,
    pub ready: bool,
    pub denied: bool,
    pub gold: bool,
    pub purchase: bool,
}
impl Config {
    pub fn from_values(values: &crate::settings::Values) -> Self {
        Self {
            effects: values.loudness("effects_level"),
            interface: values.loudness("interface_level"),
            ready: values.number("skill_ready_sound") == 1.,
            denied: values.number("denied_cast_sound") == 1.,
            gold: values.number("gold_sound") == 1.,
            purchase: values.number("purchase_sound") == 1.,
        }
    }
}

/// What one frame plays.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Play {
    Click,
    WindowClick,
    Switch(bool),
    /// A refused window action (Interface) or cast (Sound effects).
    Denied {
        window: bool,
    },
    Ready,
    Purchase,
    /// A gold note (0 to 4) and its ducking gain.
    Gold(usize, f32),
}
impl Play {
    fn path(self) -> String {
        match self {
            Play::Click => CLICK.into(),
            Play::WindowClick => WINDOW_CLICK.into(),
            Play::Switch(true) => SWITCH_ON.into(),
            Play::Switch(false) => SWITCH_OFF.into(),
            Play::Denied { .. } => DENIED.into(),
            Play::Ready => READY.into(),
            Play::Purchase => PURCHASE.into(),
            Play::Gold(note, _) => format!("{SFX}gold_{note}"),
        }
    }
    /// How many copies play at once. Hits (a key press, a coin, a sack
    /// landing) are spiky: at the file's full level they still sound
    /// quieter than the game's dense effects, and squeezing them broke them
    /// (heard on sheet 19). Two copies worked in game (dev5, the author:
    /// "the volume sounds normal now", but only at 100%); three (dev6) aim
    /// at the 75% start. The chime and the switch ticks play once.
    fn copies(self) -> usize {
        match self {
            Play::Click | Play::WindowClick | Play::Purchase | Play::Gold(..) => 3,
            _ => 1,
        }
    }
    /// Loudness from 0 to 1 under `config`.
    fn volume(self, config: Config) -> f32 {
        let (category, own) = match self {
            Play::Click | Play::WindowClick | Play::Switch(_) => (config.interface, 1.),
            Play::Denied { window: true } => (config.interface, DENIED_VOLUME),
            Play::Denied { window: false } => (config.effects, DENIED_VOLUME),
            Play::Ready => (config.effects, READY_VOLUME),
            Play::Purchase => (config.effects, 1.),
            Play::Gold(_, gain) => (config.effects, gain),
        };
        (category * own).clamp(0., 1.)
    }
}

#[derive(Default)]
pub struct Sounds {
    seen_cast_denied: u64,
    seen_gold: u64,
    seen_purchases: u64,
    last_denied: Option<Instant>,
    last_click: Option<Instant>,
    /// Gold hits still to play, and when each recent one played.
    gold_waiting: u64,
    gold_played: VecDeque<Instant>,
    last_note: Option<usize>,
    /// A small generator for the note choice (no sound decides gameplay).
    seed: u64,
    /// Clips the game refused, each logged once.
    refused: Vec<String>,
}
impl Sounds {
    /// End of the client frame: play what this frame asked for.
    /// `alive`: the controlled athlete is alive (no denied cast sound while dead).
    pub fn flush(
        &mut self,
        ctx: &mut mod_api_stable::StableClient<'_>,
        config: Config,
        alive: bool,
        log: &Logger,
    ) {
        let requests = REQUESTS.swap(0, Ordering::Relaxed);
        let fresh = |seen: &mut u64, counter: &AtomicU64| {
            let now = counter.load(Ordering::Relaxed);
            now.wrapping_sub(std::mem::replace(seen, now))
        };
        let cast = fresh(&mut self.seen_cast_denied, &CAST_DENIED) != 0 && alive;
        let gold = fresh(&mut self.seen_gold, &GOLD);
        let bought = fresh(&mut self.seen_purchases, &PURCHASED) != 0;
        let events = Events {
            requests,
            cast,
            gold,
            bought,
        };
        for play in self.choose(events, config, crate::clock::now()) {
            let path = play.path();
            let volume = play.volume(config);
            // A hit plays as two copies at once (1.7.10-dev5): about 6 dB
            // louder than its file allows, sound unchanged. Whether the
            // game adds them up cleanly is to be heard in game.
            for _ in 1..play.copies() {
                ctx.play_sound(&path, volume);
            }
            let played = ctx.play_sound(&path, volume);
            if !played && !self.refused.contains(&path) {
                log.write(&format!(
                    "SOUND play request refused path={path}; logged once"
                ));
                self.refused.push(path);
            }
        }
    }
    fn choose(&mut self, e: Events, config: Config, now: Instant) -> Vec<Play> {
        let mut plays = Vec::new();
        let effects = config.effects > 0.;
        let interface = config.interface > 0.;
        // Waiting gold hits only make sense while the gold sound can play.
        self.gold_waiting = if effects && config.gold {
            (self.gold_waiting + e.gold).min(GOLD_QUEUE)
        } else {
            0
        };
        let since = |at: Option<Instant>, gap| at.is_none_or(|t| now.duration_since(t) >= gap);
        let window_denied = e.requests & R_DENIED != 0 && interface;
        let cast_denied = e.cast && config.denied && effects;
        if (window_denied || cast_denied) && since(self.last_denied, DENIED_GAP) {
            self.last_denied = Some(now);
            plays.push(Play::Denied {
                window: window_denied,
            });
        }
        // A switch or a refused purchase replaces the click of the button
        // that asked.
        let switch = [(R_SWITCH_ON, true), (R_SWITCH_OFF, false)]
            .into_iter()
            .find(|(bit, _)| e.requests & bit != 0);
        let purchase = config.purchase && effects;
        // A buy taken at the shop click sounds as the purchase instead.
        let bought_now = e.requests & R_BOUGHT != 0 && purchase;
        let click = e.requests & (R_CLICK | R_WINDOW_CLICK) != 0;
        if interface && !window_denied && !bought_now {
            if let Some((_, on)) = switch {
                plays.push(Play::Switch(on));
                self.last_click = Some(now);
            } else if click {
                if since(self.last_click, CLICK_GAP) {
                    plays.push(if e.requests & R_WINDOW_CLICK != 0 {
                        Play::WindowClick
                    } else {
                        Play::Click
                    });
                }
                self.last_click = Some(now);
            }
        }
        if e.requests & R_READY != 0 && config.ready && effects {
            plays.push(Play::Ready);
        }
        if (e.bought || bought_now) && purchase {
            plays.push(Play::Purchase);
        }
        while self
            .gold_played
            .front()
            .is_some_and(|t| now.duration_since(*t) > DUCK_WINDOW)
        {
            self.gold_played.pop_front();
        }
        if self.gold_waiting > 0 && since(self.gold_played.back().copied(), GOLD_GAP) {
            self.gold_waiting -= 1;
            let recent = self.gold_played.len() as f32;
            let gain = 10f32.powf((-2.5 * recent).max(-6.) / 20.);
            let note = self.next_note();
            self.gold_played.push_back(now);
            plays.push(Play::Gold(note, gain));
        }
        plays
    }
    /// One of the five pitches, never the one before.
    fn next_note(&mut self) -> usize {
        // xorshift64; the seed starts from the system time on first use.
        if self.seed == 0 {
            self.seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x9e37_79b9, |d| d.as_nanos() as u64)
                | 1;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let pick = (self.seed % (GOLD_NOTES as u64 - u64::from(self.last_note.is_some()))) as usize;
        let note = match self.last_note {
            Some(last) if pick >= last => pick + 1,
            _ => pick,
        };
        self.last_note = Some(note);
        note
    }
}
/// What happened since the last frame.
#[derive(Clone, Copy, Default)]
struct Events {
    requests: u16,
    cast: bool,
    gold: u64,
    bought: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> Config {
        Config {
            effects: 0.7,
            interface: 0.7,
            ready: false,
            denied: true,
            gold: true,
            purchase: true,
        }
    }
    fn asked(requests: u16) -> Events {
        Events {
            requests,
            ..Events::default()
        }
    }
    fn cast() -> Events {
        Events {
            cast: true,
            ..Events::default()
        }
    }
    #[test]
    fn denied_sounds_at_most_every_150_ms_and_respects_its_setting() {
        let mut s = Sounds::default();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let cast_denied = Play::Denied { window: false };
        assert_eq!(s.choose(cast(), config(), t), vec![cast_denied]);
        assert!(s.choose(cast(), config(), ms(100)).is_empty());
        assert_eq!(s.choose(cast(), config(), ms(150)), vec![cast_denied]);
        let off = Config {
            denied: false,
            ..config()
        };
        assert!(s.choose(cast(), off, ms(400)).is_empty());
        // A refused purchase follows the Interface volume, not "Denied cast sound".
        assert_eq!(
            s.choose(asked(R_DENIED), off, ms(600)),
            vec![Play::Denied { window: true }]
        );
    }
    #[test]
    fn a_refused_purchase_or_a_switch_replaces_the_click_and_clicks_close_together_sound_once() {
        let mut s = Sounds::default();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        assert_eq!(
            s.choose(asked(R_CLICK | R_DENIED), config(), t),
            vec![Play::Denied { window: true }]
        );
        assert_eq!(
            s.choose(asked(R_CLICK), config(), ms(200)),
            vec![Play::Click]
        );
        assert!(s.choose(asked(R_CLICK), config(), ms(250)).is_empty());
        assert_eq!(
            s.choose(asked(R_CLICK | R_SWITCH_OFF), config(), ms(400)),
            vec![Play::Switch(false)]
        );
        assert_eq!(
            s.choose(asked(R_CLICK | R_SWITCH_ON), config(), ms(600)),
            vec![Play::Switch(true)]
        );
    }
    #[test]
    fn each_category_follows_its_volume_and_the_main_one() {
        let mut s = Sounds::default();
        let t = Instant::now();
        let quiet = Config {
            interface: 0.,
            ready: true,
            ..config()
        };
        assert_eq!(
            s.choose(asked(R_CLICK | R_READY), quiet, t),
            vec![Play::Ready]
        );
        assert!((Play::Ready.volume(quiet) - 0.7 * READY_VOLUME).abs() < 1e-6);
        let half = Config {
            interface: 0.5,
            ..config()
        };
        assert!((Play::Click.volume(half) - 0.5).abs() < 1e-6);
        let muted = Config {
            effects: 0.,
            ..quiet
        };
        let bought = Events {
            requests: R_READY | R_CLICK,
            cast: true,
            gold: 3,
            bought: true,
        };
        assert!(s.choose(bought, muted, t).is_empty());
        // Gold waiting while muted does not play later.
        assert!(s.choose(Events::default(), config(), t).is_empty());
    }
    #[test]
    fn a_window_click_or_a_buy_at_the_click_replaces_the_key_click() {
        let mut s = Sounds::default();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        assert_eq!(
            s.choose(asked(R_CLICK | R_WINDOW_CLICK), config(), t),
            vec![Play::WindowClick]
        );
        // Bought at the click: the sack instead of the click, once.
        assert_eq!(
            s.choose(asked(R_WINDOW_CLICK | R_BOUGHT), config(), ms(300)),
            vec![Play::Purchase]
        );
        // Purchase sound off: the click as usual.
        let off = Config {
            purchase: false,
            ..config()
        };
        assert_eq!(
            s.choose(asked(R_WINDOW_CLICK | R_BOUGHT), off, ms(600)),
            vec![Play::WindowClick]
        );
    }
    #[test]
    fn only_hits_play_as_three_copies() {
        assert_eq!(Play::Click.copies(), 3);
        assert_eq!(Play::WindowClick.copies(), 3);
        assert_eq!(Play::Purchase.copies(), 3);
        assert_eq!(Play::Gold(0, 1.).copies(), 3);
        for single in [
            Play::Switch(true),
            Play::Ready,
            Play::Denied { window: false },
        ] {
            assert_eq!(single.copies(), 1);
        }
    }
    #[test]
    fn gold_hits_from_one_moment_spread_out_duck_and_change_note() {
        let mut s = Sounds::default();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let gold = |hits| Events {
            gold: hits,
            ..Events::default()
        };
        let notes = |plays: Vec<Play>| -> Vec<(usize, f32)> {
            plays
                .into_iter()
                .filter_map(|p| match p {
                    Play::Gold(n, g) => Some((n, g)),
                    _ => None,
                })
                .collect()
        };
        // Three kills at once play one every 40 ms, each quieter.
        let first = notes(s.choose(gold(3), config(), t));
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].1, 1.);
        assert!(notes(s.choose(gold(0), config(), ms(20))).is_empty());
        let second = notes(s.choose(gold(0), config(), ms(40)));
        let third = notes(s.choose(gold(0), config(), ms(80)));
        assert!((second[0].1 - 10f32.powf(-2.5 / 20.)).abs() < 1e-6);
        assert!((third[0].1 - 10f32.powf(-5. / 20.)).abs() < 1e-6);
        assert_ne!(first[0].0, second[0].0);
        assert_ne!(second[0].0, third[0].0);
        assert!(notes(s.choose(gold(0), config(), ms(120))).is_empty());
        // After a pause, full loudness again; at most 6 dB quieter in a crowd.
        assert_eq!(notes(s.choose(gold(9), config(), ms(1000)))[0].1, 1.);
        let mut gains = Vec::new();
        for k in 1..=5 {
            gains.extend(notes(s.choose(gold(0), config(), ms(1000 + 40 * k))));
        }
        assert_eq!(gains.len(), 5, "queue holds six hits");
        assert!(gains
            .iter()
            .all(|(n, g)| *n < GOLD_NOTES && *g >= 10f32.powf(-6. / 20.) - 1e-6));
        // Gold sound off: nothing, and nothing kept for later.
        let off = Config {
            gold: false,
            ..config()
        };
        assert!(notes(s.choose(gold(2), off, ms(3000))).is_empty());
        assert!(notes(s.choose(gold(0), config(), ms(3100))).is_empty());
    }
}
