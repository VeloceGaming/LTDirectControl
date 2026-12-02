//! Persisted values and declarative controls. No host UI handles or input edges live here.
use crate::Logger;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
pub static GLOBAL: OnceLock<Arc<Settings>> = OnceLock::new();
#[derive(Clone, Copy)]
pub enum Control {
    Choice(&'static [&'static str]),
    Toggle,
    Slider(f64, f64, f64, &'static str),
    /// A 0xRRGGBB colour typed as "#rrggbb".
    Color,
    /// One of a few colours shown as a row of swatches (1.7.9-dev9): the
    /// value is the index; the names show beside the row.
    Swatches(&'static [(&'static str, u32)]),
    /// A volume from 0 to 100% in steps of 5, drawn with a mute button
    /// beside it (1.7.10). The mute is its own option, named here.
    Volume(&'static str),
    /// A volume row's mute (0 or 1). Drawn by its volume row, not as a row.
    Mute,
}
pub struct OptionDef {
    pub key: &'static str,
    pub page: usize,
    pub section: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub control: Control,
    pub default: f64,
}
/// The Sound page's schema number (the window shows it fifth; 9 holds the
/// shop window's own checkboxes and is never laid out).
pub const PAGE_SOUND: usize = 10;
/// Where the Sound page's sliders start (1.7.10-dev5, the author's choice):
/// Mod sounds at its loudest, each kind at 75%, so one kind alone can go up.
pub const MAIN_VOLUME: f64 = 100.;
pub const KIND_VOLUME: f64 = 75.;
pub struct BindingDef {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub defaults: [Option<Chord>; 2],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub code: u8,
    pub mods: u8,
}
#[derive(Clone, Debug)]
pub struct Values(pub Value);
impl Default for Values {
    fn default() -> Self {
        Self(json!({"version":1}))
    }
}
impl Values {
    pub fn number(&self, key: &str) -> f64 {
        let def = OPTIONS
            .iter()
            .find(|d| d.key == key)
            .expect("declared option");
        let n = self
            .0
            .get(key)
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_bool().map(|b| f64::from(b as u8)))
            })
            .filter(|n| n.is_finite())
            .or_else(|| self.saved_before(key))
            .unwrap_or(def.default);
        match def.control {
            Control::Swatches(v) => {
                if n.fract() == 0. && n >= 0. && n < (v.len() as f64) {
                    n
                } else {
                    def.default
                }
            }
            Control::Choice(v) => {
                if n.fract() == 0. && n >= 0. && n < (v.len() as f64) {
                    n
                } else {
                    def.default
                }
            }
            Control::Toggle | Control::Mute => {
                if n == 0. || n == 1. {
                    n
                } else {
                    def.default
                }
            }
            Control::Slider(lo, hi, step, _) => {
                ((n.clamp(lo, hi) / step).round() * step).clamp(lo, hi)
            }
            Control::Volume(_) => ((n.clamp(0., 100.) / 5.).round() * 5.).clamp(0., 100.),
            Control::Color => {
                if n.fract() == 0. && (0. ..=f64::from(0xff_ffff)).contains(&n) {
                    n
                } else {
                    def.default
                }
            }
        }
    }
    /// A value carried over from a setting an older version saved instead.
    /// Before 1.7.10 the mod's sounds had one slider ("emote_volume", once
    /// an "emote_sound" switch): set to 0% or off, Mod sounds starts muted;
    /// any other level is not carried over (every player starts afresh).
    /// An "Interface sounds" switch left off starts the Interface volume
    /// muted.
    fn saved_before(&self, key: &str) -> Option<f64> {
        let off = |v: &Value| v.as_f64() == Some(0.) || v.as_bool() == Some(false);
        let was_off = |old: &str| self.0.get(old).is_some_and(off);
        match key {
            "mod_sounds_mute" => (was_off("emote_volume") || was_off("emote_sound")).then_some(1.),
            "interface_mute" => was_off("interface_sounds").then_some(1.),
            _ => None,
        }
    }
    /// A volume option's level from 0 to 1: 0 while its mute is on.
    pub fn volume(&self, key: &str) -> f32 {
        let def = OPTIONS
            .iter()
            .find(|d| d.key == key)
            .expect("declared option");
        let Control::Volume(mute) = def.control else {
            panic!("{key} is not a volume");
        };
        if self.number(mute) == 1. {
            0.
        } else {
            self.number(key) as f32 / 100.
        }
    }
    /// How loud one kind of sound plays, 0 to 1: Mod sounds times the
    /// kind's own slider (100% of both is the file's own level; the game
    /// cannot play a file louder than it is).
    pub fn loudness(&self, kind: &str) -> f32 {
        self.volume("mod_volume") * self.volume(kind)
    }
    pub fn set(&mut self, key: &str, n: f64) {
        self.0[key] = json!(n);
        let n = self.number(key);
        self.0[key] = json!(n)
    }
    pub fn reset_page(&mut self, page: usize) {
        if page == 7 {
            crate::emote_library::reset_slots(self);
        }
        if page == 6 {
            self.0
                .as_object_mut()
                .expect("settings object")
                .remove("acquisition");
        }
        if page == 8 {
            crate::cheats::clear_custom(self);
        }
        if page == 1 {
            for d in BINDINGS {
                for i in 0..2 {
                    self.bind(d.key, i, d.defaults[i]);
                }
            }
        } else {
            for d in OPTIONS.iter().filter(|d| d.page == page) {
                self.set(d.key, d.default);
            }
        }
    }
}
pub struct Settings {
    values: Mutex<Values>,
    input: Mutex<Arc<Values>>,
    dirty: Mutex<Option<Instant>>,
    root: Option<PathBuf>,
}
impl Settings {
    pub fn new(root: Option<&Path>) -> Self {
        let value = root
            .and_then(|p| std::fs::read(p.join("controls.json")).ok())
            .filter(|b| b.len() <= 1_048_576)
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"version":1}));
        let mut value = Values(value);
        let before = value.clone();
        crate::acquisition::migrate_defaults(&mut value);
        let migrated = value.0 != before.0;
        let input = Arc::new(input_values(&value));
        Self {
            values: Mutex::new(value),
            input: Mutex::new(input),
            dirty: Mutex::new(migrated.then(Instant::now)),
            root: root.map(Path::to_owned),
        }
    }
    pub fn snapshot(&self) -> Values {
        self.values.lock().map(|v| v.clone()).unwrap_or_default()
    }
    fn input_snapshot(&self) -> Values {
        (*self.input_shared()).clone()
    }
    fn input_shared(&self) -> Arc<Values> {
        self.input
            .lock()
            .map(|v| v.clone())
            .unwrap_or_else(|_| Arc::new(Values::default()))
    }
    pub fn number(&self, key: &str) -> f64 {
        self.values
            .lock()
            .map(|v| v.number(key))
            .unwrap_or_else(|_| Values::default().number(key))
    }
    pub fn size(&self) -> u32 {
        self.number("cursor_size") as u32
    }
    /// A switch only kept in controls.json (no control in the window), such
    /// as the practice tool's `practice_mode`: on for `1`, `1.0` or `true`.
    pub fn hidden_switch(&self, key: &str) -> bool {
        self.values.lock().is_ok_and(|v| {
            v.0.get(key)
                .is_some_and(|v| v.as_f64() == Some(1.) || v.as_bool() == Some(true))
        })
    }
    /// A text value only kept in controls.json (no control in the window),
    /// such as the practice tool's `practice_lineup`.
    pub fn text(&self, key: &str) -> Option<String> {
        self.values
            .lock()
            .ok()?
            .0
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }
    pub fn acquisition_radius(&self, name: &str, current: u64, maximum: Option<u64>) -> u64 {
        self.values.lock().map_or_else(
            |_| crate::acquisition::radius(&Values::default(), name, current, maximum),
            |v| crate::acquisition::radius(&v, name, current, maximum),
        )
    }
    pub fn low_health(&self) -> bool {
        self.number("low_health_effect") == 1.
    }
    #[cfg(test)]
    pub fn set(&self, size: u32) {
        let mut v = self.snapshot();
        v.set("cursor_size", size as f64);
        self.apply(v);
    }
    #[cfg(test)]
    pub fn toggle_low_health(&self) {
        let mut v = self.snapshot();
        v.set("low_health_effect", if self.low_health() { 0. } else { 1. });
        self.apply(v);
    }
    pub fn apply(&self, mut v: Values) {
        crate::acquisition::register_defaults(&mut v, &crate::acquisition::champions());
        for d in OPTIONS {
            v.set(d.key, v.number(d.key));
        }
        for d in BINDINGS {
            let bindings = v.binding(d.key);
            for (i, c) in bindings.into_iter().enumerate() {
                v.bind(d.key, i, c);
            }
        }
        if let Ok(mut saved) = self.values.lock() {
            if let Ok(mut input) = self.input.lock() {
                *input = Arc::new(input_values(&v));
            }
            *saved = v;
            if let Ok(mut at) = self.dirty.lock() {
                *at = Some(Instant::now());
            }
        }
    }
    /// The values a save writes now (taken on the client thread).
    fn save_job(&self) -> std::io::Result<crate::settings_writer::Job> {
        let root = self
            .root
            .as_ref()
            .ok_or_else(|| std::io::Error::other("Settings folder unavailable"))?;
        Ok(crate::settings_writer::Job {
            root: root.clone(),
            values: self.snapshot().0,
            cursor_size: self.size(),
            low_health: self.low_health(),
            generation: crate::settings_writer::next_generation(),
        })
    }
    /// Save now, on this thread (tests).
    #[cfg(test)]
    pub(crate) fn save(&self) -> std::io::Result<()> {
        crate::settings_writer::save_to(&self.save_job()?).map(|_| ())
    }
    /// Once per frame (`force`: now, synchronously; the Settings window's
    /// Apply and shutdown). A change is saved 300 ms after it was made, on
    /// the settings writer thread (1.6.0), so the frame does not wait for
    /// the disk; a failed save is tried again 5 s later.
    pub fn flush(&self, force: bool, log: &Logger) {
        for result in crate::settings_writer::take_results() {
            self.saved(result.map_err(std::io::Error::other), false, log);
        }
        let ready = self
            .dirty
            .lock()
            .is_ok_and(|at| at.is_some_and(|t| force || t.elapsed() >= Duration::from_millis(300)));
        if force {
            // A queued save must not land after this one: wait for it here,
            // and if it runs later anyway, its older save number drops it.
            crate::settings_writer::settle(Duration::from_secs(2));
            for result in crate::settings_writer::take_results() {
                self.saved(result.map_err(std::io::Error::other), false, log);
            }
        }
        if !ready {
            return;
        }
        let job = match self.save_job() {
            Ok(job) => job,
            Err(e) => return self.saved(Err(e), false, log),
        };
        if !force {
            if let Ok(mut at) = self.dirty.lock() {
                *at = None;
            }
            // No writer thread: save here, as before 1.6.0.
            if let Err(job) = crate::settings_writer::queue(job) {
                self.saved(crate::settings_writer::save_to(&job), false, log);
            }
            return;
        }
        self.saved(crate::settings_writer::save_to(&job), true, log);
    }
    /// Log a save's result. `clear`: a synchronous save of the current
    /// values, so nothing is left to save; a background save leaves alone
    /// a change made after its values were taken.
    fn saved(
        &self,
        result: std::io::Result<crate::settings_writer::Saved>,
        clear: bool,
        log: &Logger,
    ) {
        match result {
            Ok(crate::settings_writer::Saved::Stale) => {
                log.write(
                    "SETTINGS an older save skipped: newer values are already in controls.json",
                );
            }
            Ok(crate::settings_writer::Saved::Written) => {
                if clear {
                    if let Ok(mut at) = self.dirty.lock() {
                        *at = None;
                    }
                }
                log.write("SETTINGS saved controls.json");
            }
            Err(e) => {
                log.write(&format!("SETTINGS active but save failed: {e}"));
                if let Ok(mut at) = self.dirty.lock() {
                    *at = Some(Instant::now() + Duration::from_secs(5));
                }
            }
        }
    }
}
fn input_values(v: &Values) -> Values {
    Values(Value::Object(
        v.0.as_object()
            .expect("settings object")
            .iter()
            .filter(|(k, _)| k.as_str() != "acquisition")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    ))
}
/// Immutable applied options/bindings. Constructed on change, shared by hot
/// input/targeting readers without cloning the JSON document every poll.
pub fn current_shared() -> Arc<Values> {
    static DEFAULT: OnceLock<Arc<Values>> = OnceLock::new();
    GLOBAL.get().map_or_else(
        || DEFAULT.get_or_init(|| Arc::new(Values::default())).clone(),
        |s| s.input_shared(),
    )
}
pub fn current() -> Values {
    GLOBAL
        .get()
        .map_or_else(Values::default, |s| s.input_snapshot())
}
/// Change and save one option from outside the settings window.
pub fn set_option(key: &str, n: f64) {
    if let Some(s) = GLOBAL.get() {
        let mut v = s.snapshot();
        v.set(key, n);
        s.apply(v);
    }
}
/// One applied option without cloning the whole settings document.
pub fn option(key: &str) -> f64 {
    GLOBAL
        .get()
        .map_or_else(|| Values::default().number(key), |s| s.number(key))
}

mod bindings;
mod options;
pub(crate) use bindings::{modifiers, BINDINGS};
pub(crate) use options::OPTIONS;

#[cfg(test)]
mod tests;
