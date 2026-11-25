//! Cheat: cooldown reduction (Settings > Advanced > Cheats, 1.7.6). A
//! percentage from 0 to 99 for the athlete you control, set for all
//! champions with an optional value per champion; "Everyone in the match"
//! gives it to every champion of the match on screen (URF). It changes the
//! real match, so a glyph shows on the HUD while it is on.
//!
//! The game counts cooldown reduction like ability haste: cooldown x 100 /
//! (100 + value), with positive values from items (+10, +15). A named
//! permanent buff carries the value, so it adds to the items' (0.74.2: +99
//! halved the cooldowns; -100 froze the cooldown timer and the cast).
//!
//! The practice tool keeps the controlled champion at 90 % at least.
use crate::lang::trf;
use crate::{movement::Movement, settings::Values, Logger};
use mod_api_stable::{
    BuffDurationV1, BuffV1, StableClient, StableMatchHook, StableSim, StableSpriteParams,
    TextAlignXV1, TextAlignYV1,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const BUFF: &str = "lt_cooldown_cheat";
/// A one-tick buff with no values: makes the game recompute the stats after
/// the cheat's buff is removed.
const REFRESH: &str = "lt_cooldown_refresh";
/// Settings keys: the all-champion percentage, the URF switch, and the
/// per-champion map (`{"cdr_champions": {"<champion>": percent}}`).
pub const GLOBAL_KEY: &str = "cdr_global";
pub const EVERYONE_KEY: &str = "cdr_everyone";
const CHAMPIONS_KEY: &str = "cdr_champions";
pub const MAX_PERCENT: f64 = 99.;
/// The practice tool's floor for the controlled champion.
const PRACTICE_PERCENT: f64 = 90.;

/// The game's haste-style value that leaves `100 - percent` % of a cooldown.
pub fn haste(percent: f64) -> i32 {
    let p = percent.clamp(0., MAX_PERCENT);
    (100. * p / (100. - p)).round() as i32
}
fn valid(n: f64) -> Option<f64> {
    (n.is_finite() && (0. ..=MAX_PERCENT).contains(&n)).then(|| n.round())
}
/// This champion's own value, if it has one.
pub fn custom(v: &Values, name: &str) -> Option<f64> {
    v.0.get(CHAMPIONS_KEY)?.get(name)?.as_f64().and_then(valid)
}
/// Sets (or with `None` removes) this champion's own value.
pub fn set_custom(v: &mut Values, name: &str, percent: Option<f64>) {
    if !v.0[CHAMPIONS_KEY].is_object() {
        v.0[CHAMPIONS_KEY] = json!({});
    }
    let map = v.0[CHAMPIONS_KEY].as_object_mut().expect("object");
    match percent.and_then(valid) {
        Some(p) => {
            map.insert(name.to_owned(), json!(p));
        }
        None => {
            map.remove(name);
        }
    }
}
/// Removes every per-champion value (the page's Reset).
pub fn clear_custom(v: &mut Values) {
    if let Some(map) = v.0.as_object_mut() {
        map.remove(CHAMPIONS_KEY);
    }
}
/// The percentage this champion gets: its own value, else the global one.
pub fn percent(v: &Values, name: &str) -> f64 {
    custom(v, name).unwrap_or_else(|| v.number(GLOBAL_KEY))
}
pub fn everyone(v: &Values) -> bool {
    v.number(EVERYONE_KEY) == 1.
}

/// What the HUD glyph shows: the controlled champion's percentage and the
/// URF switch, while either changes the match. Written by the match hook.
static SHOWN: Mutex<Option<(f64, bool)>> = Mutex::new(None);
pub fn shown() -> Option<(f64, bool)> {
    *SHOWN.lock().ok()?
}

/// Keeps the buff on the champions the setting names, in the match on
/// screen only (background simulations are never touched), and takes it
/// off when the value or the target changes.
pub struct CooldownHook {
    pub movement: Arc<Movement>,
    pub logger: Arc<Logger>,
    /// (match, champion entity) -> haste value currently applied.
    pub applied: Mutex<HashMap<(crate::native_timing::MatchKey, usize), i32>>,
}
impl StableMatchHook for CooldownHook {
    fn on_match_tick(&self, sim: &mut StableSim<'_>, _rng_seed: u64) {
        // The pings' team strategy windows (Poke, All-in; plan_call.rs).
        crate::plan_call::observe(sim, &self.movement, &self.logger);
        // Research builds: the strategy probe (strategy_probe.rs) uses this
        // hook for its changeable simulation.
        #[cfg(feature = "research")]
        crate::strategy_probe::observe(sim, &self.movement, &self.logger);
        let Some(origin) = sim.sim_origin().filter(|o| o.kind == 2) else {
            return;
        };
        let key = (sim.seed(), origin.match_id, origin.set_index);
        let Some((viewed, controlled)) = self.movement.hud_identity() else {
            return;
        };
        if viewed != key {
            return;
        }
        if crate::practice::active() {
            crate::practice::tick(sim, controlled, key, &self.logger);
        }
        let settings = crate::settings::current_shared();
        let everyone = everyone(&settings);
        // Wanted haste per champion entity of this match.
        let mut wanted = HashMap::new();
        let mut own = 0.;
        for index in 0..sim.player_count() {
            let Some(player) = sim.player_at(index) else {
                continue;
            };
            let is_controlled = player.id() == controlled;
            if !everyone && !is_controlled {
                continue;
            }
            let Some(champion) = player.champion() else {
                continue;
            };
            let name = champion.name().unwrap_or_default();
            let mut p = percent(&settings, &name);
            if is_controlled {
                if crate::practice::active() {
                    p = p.max(PRACTICE_PERCENT);
                }
                own = p;
            }
            if p > 0. {
                wanted.insert(champion.id(), haste(p));
            }
        }
        if let Ok(mut shown) = SHOWN.lock() {
            *shown = (own > 0. || everyone).then_some((own, everyone));
        }
        let Ok(mut applied) = self.applied.lock() else {
            return;
        };
        // Another match on screen: forget the old one's entities.
        applied.retain(|(k, _), _| *k == key);
        let stale: Vec<usize> = applied
            .iter()
            .filter(|((_, e), v)| wanted.get(e) != Some(v))
            .map(|((_, e), _)| *e)
            .collect();
        for entity in stale {
            sim.entity_remove_buff(entity, BUFF);
            applied.remove(&(key, entity));
            // Removing a buff alone leaves the champion's cooldown
            // reduction as it was until the game next recomputes its stats
            // (seen in game 2026-11-25: until its next visit to base);
            // adding one does recompute (guess). So a buff that changes
            // nothing, for one tick.
            let mut nudge = BuffV1 {
                duration_kind: BuffDurationV1::Time.code(),
                duration_tick: 1,
                ..BuffV1::default()
            };
            nudge.set_name(REFRESH);
            sim.entity_stack_buff(entity, &nudge, 1, true);
        }
        for (entity, value) in wanted {
            let mut buff = BuffV1 {
                skill_cooldown_mult: value,
                ult_cooldown_mult: value,
                ..BuffV1::default()
            };
            buff.set_name(BUFF);
            // At most one copy: this re-applies after respawns or removals.
            if sim.entity_stack_buff(entity, &buff, 1, false) > 0
                && applied.insert((key, entity), value) != Some(value)
            {
                self.logger.write(&format!(
                    "CHEAT cooldown buff entity={entity} haste={value} everyone={everyone}"
                ));
            }
        }
    }
}

/// The pointer, for the glyph's tooltip (set each client update).
static CURSOR: Mutex<Option<(f32, f32)>> = Mutex::new(None);
pub fn note_cursor(cursor: Option<(f32, f32)>) {
    if let Ok(mut c) = CURSOR.lock() {
        *c = cursor;
    }
}
/// The HUD glyph: a small yellow clock just right of the R tile, its
/// bottom on the tile's bottom (the author, 2026-11-25), and, on hover, the
/// value above it. Design coordinates of the 1920 x 146 strip (`player_hud`:
/// the R tile is x 1008..1088, y 4..84), scaled to the strip's node.
pub fn draw(ctx: &mut StableClient<'_>, (own, everyone): (f64, bool)) {
    const GLYPH: f32 = 16.;
    let Some((sx, sy, sw, _)) = ctx.ui_node_rect(crate::player_hud::PATH) else {
        return;
    };
    let scale = sw / 1920.;
    let at = (sx + 1092. * scale, sy + 84. * scale - GLYPH);
    if let Some(asset) = crate::drawn_glyphs::asset("ef_clock", 16, 0xfdee00ff) {
        ctx.draw_sprite(
            "UI",
            asset,
            &StableSpriteParams {
                x: at.0,
                y: at.1,
                z: 1001,
                sample_nearest: false,
                ..StableSpriteParams::default()
            },
        );
    }
    // A little margin around the glyph so it is easy to hover.
    let hovered = CURSOR.lock().ok().and_then(|c| *c).is_some_and(|(x, y)| {
        (at.0 - 4.0..at.0 + GLYPH + 4.).contains(&x) && (at.1 - 4.0..at.1 + GLYPH + 4.).contains(&y)
    });
    if !hovered {
        return;
    }
    let value = format!("{own:.0}");
    let text = if everyone {
        trf(
            "Cooldown cheat: {value} %, everyone in the match",
            &[("value", &value)],
        )
    } else {
        trf("Cooldown cheat: {value} %", &[("value", &value)])
    };
    // CJK glyphs render about a third wider than the packaged metrics say.
    let wide = text.chars().filter(|c| *c as u32 >= 0x2e80).count() as f32;
    let w = crate::hud_style::width(&text, 15.) + wide * 5. + 24.;
    let (x, y) = (at.0, at.1 - 38.);
    ctx.draw_rect("UI", x, y, w, 30., 1002, 6., 0x1e1e1df2);
    ctx.draw_text(
        "UI",
        &text,
        "asset/base/font/set/regular",
        (x + 12., y, w - 24., 30.),
        1003,
        15.,
        0xffffffff,
        TextAlignXV1::Left,
        TextAlignYV1::Center,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percent_turns_into_the_games_haste_value() {
        assert_eq!(haste(0.), 0);
        assert_eq!(haste(50.), 100);
        assert_eq!(haste(90.), 900);
        assert_eq!(haste(99.), 9900);
        assert_eq!(haste(150.), 9900);
        assert_eq!(haste(-5.), 0);
    }
    #[test]
    fn a_champion_value_overrides_the_global_one_and_can_be_removed() {
        let mut v = Values::default();
        v.set(GLOBAL_KEY, 30.);
        assert_eq!(percent(&v, "ninja"), 30.);
        set_custom(&mut v, "ninja", Some(75.));
        assert_eq!(percent(&v, "ninja"), 75.);
        assert_eq!(percent(&v, "archer"), 30.);
        set_custom(&mut v, "ninja", Some(0.));
        assert_eq!(percent(&v, "ninja"), 0.);
        set_custom(&mut v, "ninja", None);
        assert_eq!(percent(&v, "ninja"), 30.);
        set_custom(&mut v, "archer", Some(500.));
        assert_eq!(custom(&v, "archer"), None);
        set_custom(&mut v, "archer", Some(20.));
        clear_custom(&mut v);
        assert_eq!(custom(&v, "archer"), None);
    }
}
