//! The state plate (S1): paused, dead or the AI driving, under the game's
//! clock. A feature, shown with "HUD motion" Off too. It takes no clicks
//! and is not in the camera's blocked rectangles. (Moved out of
//! player_hud.rs in 1.6.0; its writes are typed, see `ui_writes.rs`.)
use crate::ui_writes::{NodeId, PropCache};
use crate::{native_timing::Phase, player_hud::Snapshot, Logger};
use mod_api_stable::StableClient;
use std::time::{Duration, Instant};

/// What the state plate under the game's clock shows (design note "HUD
/// motion, second pass", S1). No words: a glyph, then a key cap or a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plate {
    /// The match is paused: the pause glyph in signal yellow, then F11.
    Paused,
    /// Your athlete is dead: the skull, then whole seconds to respawn
    /// (simulation ticks, rounded up); None while unknown (the skull alone).
    Dead(Option<usize>),
}
/// The plate for this frame: paused over dead; nothing while the AI plays
/// (the spectating deck stands in, 1.7.9-dev5) or outside a
/// match you play or watch. The count comes from simulation ticks only, as
/// the strip's `respawn` label does (no wall-clock extrapolation).
pub fn plate_state(
    phase: Option<Phase>,
    alive: Option<bool>,
    respawn_ticks: usize,
) -> Option<Plate> {
    match phase? {
        Phase::Paused => Some(Plate::Paused),
        Phase::Running if alive == Some(false) => Some(Plate::Dead(
            (respawn_ticks > 0).then(|| respawn_ticks.div_ceil(60)),
        )),
        // While the AI plays, the spectating deck stands in (1.7.9-dev5).
        _ => None,
    }
}

/// The state plate's own root: it shows while the AI drives your athlete,
/// when the HUD strip is hidden, so it cannot live under the strip's root.
pub const PLATE_PATH: &str = "ingame.lt_state_plate";
fn plate_template() -> String {
    // Everything is drawn (`plate_draw.rs`); the root keeps the plate's
    // place and visibility (the origin check, `ui_root`).
    let y = crate::plate_draw::PLATE_Y;
    let h = crate::plate_draw::PLATE_H;
    format!("lt_state_plate:empty {{ x: 905px; y: {y}px; width: 110px; height: {h}px; z: 1120; visible: false; ignore_event: true; }}\n")
}
#[cfg(test)]
pub(crate) fn plate_template_for_test() -> String {
    plate_template()
}
#[derive(Default)]
pub struct StatePlate {
    cache: PropCache,
    root: Option<NodeId>,
    spawn_attempted: Option<Instant>,
    /// When the plate appeared (its 4 px slide down).
    shown_at: Option<Instant>,
    /// The count shown and when it changed (its 2 px drop).
    count_at: Option<(usize, Instant)>,
    /// This frame's commands (`plate_draw.rs`), sent in `post_render`.
    pub(crate) list: crate::draw_list::DrawList,
    /// `draw_list::check_origin`'s state.
    origin_checked: u8,
    /// The key the cap names: the start binding as bound now (1.6.0-dev4).
    key: Option<crate::key_cap::KeyText>,
    /// The first respawn count seen for this death: the wait's length, so
    /// the chamber can fill as respawn nears (1.7.7-dev3).
    death_total: Option<usize>,
}
/// The slide as the plate appears: 4 px, then 2, then in place (~120 ms).
fn slide(since: Duration) -> f32 {
    match since.as_millis() {
        0..40 => 4.,
        40..80 => 2.,
        _ => 0.,
    }
}
/// The count's drop as it changes: 2 px for 60 ms.
fn tick(since: Duration) -> f32 {
    if since.as_millis() < 60 {
        2.
    } else {
        0.
    }
}
impl StatePlate {
    /// Spawn the plate (hidden, as its template is) if it is missing; false
    /// while it does not exist. One try a second.
    pub fn ensure_spawned(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        if ctx.ui_exists(PLATE_PATH) {
            return true;
        }
        if self
            .spawn_attempted
            .is_some_and(|t| crate::clock::since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.spawn_attempted = Some(crate::clock::now());
        self.spawn(ctx, log)
    }
    fn spawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        self.cache.clear();
        self.root = None;
        let spawned = ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&plate_template()));
        log.write(&format!(
            "STATE PLATE spawn={spawned} exists={}",
            ctx.ui_exists(PLATE_PATH)
        ));
        spawned && ctx.ui_exists(PLATE_PATH)
    }
    /// Per client frame. `phase`: the session phase while you play or
    /// watch (None otherwise); `snapshot`: your athlete, fresh or None.
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        phase: Option<Phase>,
        snapshot: Option<&Snapshot>,
        log: &Logger,
    ) {
        self.list.clear();
        let state = plate_state(
            phase,
            snapshot.map(|s| s.alive),
            snapshot.map_or(0, |s| s.respawn),
        );
        match state {
            Some(Plate::Dead(Some(seconds))) => {
                let total = self.death_total.get_or_insert(seconds);
                *total = (*total).max(seconds);
            }
            Some(Plate::Dead(None)) => {}
            _ => self.death_total = None,
        }
        // Gone at once when the state ends (the author, 2026-11-27).
        let Some(plate) = state.filter(|_| !crate::ui_root::hidden()) else {
            self.shown_at = None;
            self.count_at = None;
            // Write only on a change (this runs every frame).
            crate::ui_root::hide(ctx, PLATE_PATH);
            return;
        };
        if !self.ensure_spawned(ctx, log) {
            return;
        }
        crate::ui_root::show(ctx, PLATE_PATH);
        let shown_at = *self.shown_at.get_or_insert_with(crate::clock::now);
        // The cap names the start key as bound now; none while unbound.
        let key_text = self
            .key
            .get_or_insert_with(|| crate::key_cap::KeyText::new("start"));
        key_text.follow(&crate::settings::current_shared(), "start");
        let key = key_text.text().to_owned();
        use crate::plate_draw::{cap_width, width, Kind};
        let (kind, count) = match plate {
            Plate::Paused => (Kind::Paused, None),
            Plate::Dead(seconds) => (Kind::Dead, seconds),
        };
        let cap = cap_width(&key);
        let w = width(kind, cap, count.is_some());
        let x = (960. - w / 2.).round();
        let x = x - x % 2.;
        if count != self.count_at.map(|(c, _)| c) {
            self.count_at = count.map(|c| (c, crate::clock::now()));
        }
        let fill = match (count, self.death_total) {
            (Some(left), Some(total)) if total > 0 => {
                Some(1. - left.min(total) as f32 / total as f32)
            }
            _ => None,
        };
        let view = crate::plate_draw::PlateView {
            x,
            width: w,
            kind,
            slide: slide(crate::clock::since(shown_at)),
            fill,
            cap,
            count,
            tick: self
                .count_at
                .map_or(0., |(_, at)| tick(crate::clock::since(at))),
        };
        let root = *self.root.get_or_insert_with(|| self.cache.node(PLATE_PATH));
        self.cache.props_keyed(ctx, root, 0, (x, w), |(x, w)| {
            format!("x: {x}px; width: {w}px;")
        });
        let origin = ctx.ui_node_rect("ingame").map_or((0., 0.), |r| (r.0, r.1));
        crate::plate_draw::build(&view, &key, origin, &mut self.list);
        let drawn = (origin.0 + view.x, origin.1 + crate::plate_draw::PLATE_Y);
        let root = ctx.ui_node_rect(PLATE_PATH);
        crate::draw_list::check_origin("state plate", drawn, root, &mut self.origin_checked, log);
    }
}

impl crate::prewarm::Prespawn for StatePlate {
    fn built(&self, ctx: &StableClient<'_>) -> bool {
        ctx.ui_exists(PLATE_PATH)
    }
    /// The template's root is hidden.
    fn prespawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        self.spawn(ctx, log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_plate_slides_in_four_pixels_and_the_count_drops_two() {
        assert_eq!(slide(Duration::ZERO), 4.);
        assert_eq!(slide(Duration::from_millis(50)), 2.);
        assert_eq!(slide(Duration::from_millis(200)), 0.);
        assert_eq!(tick(Duration::ZERO), 2.);
        assert_eq!(tick(Duration::from_millis(100)), 0.);
        assert!(plate_template().contains("y: 96px"));
    }
}
