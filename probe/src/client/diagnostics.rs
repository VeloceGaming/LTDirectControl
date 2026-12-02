//! Debug drawing (collision bodies, selection areas) and the frame
//! diagnostics log.
use super::*;
impl Client {
    /// Once a second: CONTROL DIAGNOSTIC, native traffic, timer, playback and
    /// scene-change lines (most are Verbose; see logging.rs).
    pub(super) fn log_frame_diagnostics(
        &self,
        ctx: &StableClient<'_>,
        dt_micros: u64,
        battlefield: bool,
    ) {
        let Ok(mut observations) = self.observations.lock() else {
            return;
        };
        observations.elapsed_micros = observations.elapsed_micros.saturating_add(dt_micros);
        for event in ctx.input_events() {
            if matches!(
                event.key.as_str(),
                "Q" | "W" | "R" | "A" | "LShift" | "RShift" | "F11" | "F12"
            ) {
                self.logger
                    .write(&format!("KEY {:?} {}", event.kind, event.key));
            }
        }
        if observations
            .elapsed_micros
            .saturating_sub(observations.last_sample_micros)
            < 1_000_000
        {
            return;
        }
        observations.last_sample_micros = observations.elapsed_micros;
        self.logger.verbose(|| {
            format!(
                "CONTROL DIAGNOSTIC {} | {:?} | {:?} | {} | {:?} | attack_aim={}",
                self.timing.describe(),
                self.movement.describe(),
                self.abilities.status(),
                self.camera.describe(),
                self.movement.notice(),
                self.movement.attack_move_armed()
            )
        });
        if self.native_enabled && !native_adapter::sample_status(&self.logger) {
            self.timing
                .cancel("Native CALL bytes changed after installation", &self.logger);
        }
        let timer = [
            "ingame.header.game_time.value",
            "ingame.header.dm_scoreboard.timer",
        ]
        .into_iter()
        .find_map(|path| ctx.ui_text(path));
        if timer != observations.timer {
            self.logger.write(&format!(
                "DISPLAY timer={timer:?} thread={:?}",
                std::thread::current().id()
            ));
            observations.timer = timer;
        }
        let speed_states = [
            "speed05x",
            "speed1x",
            "speed15x",
            "speed2x",
            "speed3x",
            "speed_highlight",
        ]
        .map(|name| {
            (
                name,
                ctx.ui_selectable_selected(&format!("ingame.speed_buttons.{name}")),
            )
        });
        let playback_states = format!("{speed_states:?}");
        if battlefield && observations.playback_states != playback_states {
            self.logger
                .write(&format!("PLAYBACK speed_states={playback_states}"));
            observations.playback_states = playback_states;
        }
        let scene = format!("{:?}/{:?}", ctx.scene_kind(), ctx.client_scene_kind());
        if observations.scene != scene {
            observations.scene = scene.clone();
            self.logger.write(&format!(
                "CLIENT elapsed_us={} scene={scene} thread={:?}",
                observations.elapsed_micros,
                std::thread::current().id()
            ));
            // No full UI-tree dump here: walking it took ~200 ms at match start (0.65 log).
            if self.native_enabled
                && matches!(
                    ctx.client_scene_kind(),
                    Some(
                        mod_api_stable::ClientSceneKindV1::Match
                            | mod_api_stable::ClientSceneKindV1::InGame
                    )
                )
            {
                native_adapter::capture_trace("SDK client scene transition", &self.logger);
            }
        }
    }
    /// Show selection markers: each unit's selection area. Green: the body
    /// measured from its art and placed from the game's draw data; grey:
    /// the fallback envelope.
    /// Testing overlay for the stat rules: around each enemy near the cursor,
    /// the body's collision radius (white) and the radius plus the fixed hit
    /// margin (yellow), as circles on the ground at the unit's position. The
    /// radius is the one the game's hit tests use (the SDK's `radius()`), not
    /// the selection code's measured art.
    pub(super) fn draw_collision_bodies(&self, ctx: &mut StableClient<'_>) {
        const NEAR_PX: f32 = 260.;
        const SEGMENTS: usize = 48;
        let Some(frame) = self.camera.frame().filter(|f| f.valid()) else {
            return;
        };
        let Some(cursor) = cursor_point() else {
            return;
        };
        let margin = athlete_rules::margin_units() as f32;
        for unit in self.movement.hover_units() {
            if unit.friendly {
                continue;
            }
            let (x, y) = (
                unit.position.0 as f32 / 1000.,
                unit.position.1 as f32 / 1000.,
            );
            let centre = frame.project_unclipped(x, y);
            if (centre.0 - cursor.0).hypot(centre.1 - cursor.1) > NEAR_PX {
                continue;
            }
            let body = unit.radius as f32 / 1000.;
            for (radius, width, color) in
                [(body, 1.5, 0xffffffdd), (body + margin, 1.5, 0xfdee00ee)]
            {
                let point = |i: usize| {
                    let theta = i as f32 * std::f32::consts::TAU / SEGMENTS as f32;
                    frame.project_unclipped(x + theta.cos() * radius, y + theta.sin() * radius)
                };
                let mut last = point(0);
                for i in 1..=SEGMENTS {
                    let next = point(i);
                    if [last, next]
                        .into_iter()
                        .all(|p| frame.viewport.contains(p) && !frame.minimap.contains(p))
                    {
                        ctx.draw_line("UI", last.0, last.1, next.0, next.1, width, 989, color);
                    }
                    last = next;
                }
            }
        }
    }
    pub(super) fn draw_selection_areas(&self, ctx: &mut StableClient<'_>) {
        let Some(frame) = self.camera.frame() else {
            return;
        };
        let mut drawing = skill_preview::Drawing::default();
        for unit in self.movement.hover_units() {
            let (x0, y0, x1, y1, _) = combat::screen_area(frame, &unit);
            let color = if combat::body_world_rect(&unit).is_some() {
                0x5cff7aff
            } else {
                0x999999cc
            };
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
            for i in 0..4 {
                drawing.line(corners[i], corners[(i + 1) % 4], 1.5, color, 1005);
            }
        }
        let mut blockers = self.camera.overlay_blockers();
        blockers.push(frame.minimap);
        drawing.render(ctx, frame, &blockers);
    }
}
