//! What movement draws on the battlefield and the minimap: target markers,
//! hover, the attack range, the acquisition debug ring, click markers and the
//! path.
use super::*;
/// Whether Unit highlight (`hover_outline`: 0 Off, 1 Outline, 2 Ground
/// ring) draws ground rings: chosen, or standing in for an outline that is
/// not installed because another mod holds the unit renderer.
pub fn ground_rings(choice: f64, outline_installed: bool) -> bool {
    choice == 2. || (choice == 1. && !outline_installed)
}
/// A ground marker under `unit`: an ellipse at its feet, `extra` px
/// outside the highlight radii (corner brackets for towers), drawn outside
/// the HUD and the minimap.
pub(super) fn draw_marker(
    ctx: &mut StableClient<'_>,
    camera: &crate::camera::CameraControl,
    frame: crate::camera::CameraFrame,
    unit: Unit,
    color: u32,
    extra: f32,
    width: f32,
) {
    let Some(center) = frame.project(unit.position) else {
        return;
    };
    let mut line = |a: (f32, f32), b: (f32, f32)| {
        if [a, b]
            .into_iter()
            .all(|p| !camera.blocked(p) && frame.viewport.contains(p) && !frame.minimap.contains(p))
        {
            ctx.draw_line("UI", a.0, a.1, b.0, b.1, width, 990, color);
        }
    };
    if unit.is_tower {
        let (half, height, bottom, margin) = crate::combat::selection_envelope(frame, &unit);
        let pad = margin + extra * 0.3;
        let left = center.0 - half - pad;
        let right = center.0 + half + pad;
        let top = center.1 - height - pad;
        let bottom = center.1 + bottom + pad;
        let length = ((right - left) * 0.25).clamp(6., 18.);
        for (x, y, dx, dy) in [
            (left, top, 1., 1.),
            (right, top, -1., 1.),
            (left, bottom, 1., -1.),
            (right, bottom, -1., -1.),
        ] {
            for end in [(x + dx * length, y), (x, y + dy * length)] {
                line((x, y), end);
            }
        }
        return;
    }
    let (rx, ry) = crate::combat::highlight_radii(frame, &unit);
    let (rx, ry) = (rx + extra, ry + extra * 0.55);
    let point = |j: usize| {
        let theta = j as f32 * std::f32::consts::TAU / 48.;
        (center.0 + theta.cos() * rx, center.1 + theta.sin() * ry)
    };
    for i in 0..48 {
        line(point(i), point(i + 1));
    }
}

impl Movement {
    pub fn draw_minimap_path(
        &self,
        ctx: &mut StableClient<'_>,
        camera: &crate::camera::CameraControl,
    ) {
        let Some(frame) = camera.frame() else { return };
        let Ok(s) = self.state.lock() else { return };
        let Some(mut from) = s.champion_position else {
            return;
        };
        let Some(Order::Move(goal)) = s.target else {
            return;
        };
        for to in s.route.iter().copied() {
            let a = frame.project_minimap(from);
            let b = frame.project_minimap(to);
            ctx.draw_line("UI", a.0, a.1, b.0, b.1, 2., 1100, 0xffd700ff);
            from = to;
        }
        let p = frame.project_minimap(goal);
        ctx.draw_circle("UI", p.0, p.1, 3., 1101, 0xffd700ff);
    }
    /// Capture the exact AA/acquisition pair used by the selected player's
    /// targeting callback. Never accept another player's/background match data.
    pub fn observe_acquisition_debug(
        &self,
        key: MatchKey,
        player: usize,
        sample: Option<((u64, u64), u64, u64)>,
    ) {
        if let Ok(mut s) = self.state.lock() {
            if s.selection.match_key != Some(key)
                || s.selection.selected().map(|p| p.player) != Some(player)
            {
                return;
            }
            s.acquisition_debug = sample.map(|(position, aa, radius)| AcquisitionDebug {
                position,
                aa,
                radius,
                at: Instant::now(),
            });
        }
    }
    pub(super) fn acquisition_debug_snapshot(&self, paused: bool) -> Option<AcquisitionDebug> {
        let sample = self.state.lock().ok()?.acquisition_debug?;
        (paused || sample.at.elapsed() <= Duration::from_millis(250)).then_some(sample)
    }
    pub fn draw_acquisition_debug(
        &self,
        ctx: &mut StableClient<'_>,
        camera: &crate::camera::CameraControl,
        paused: bool,
    ) {
        let Some(sample) = self.acquisition_debug_snapshot(paused) else {
            return;
        };
        let Some(frame) = camera.frame().filter(|f| f.valid()) else {
            return;
        };
        for (radius, width, color) in [(sample.radius, 2., 0xfdee00ee), (sample.aa, 1., 0xffffffcc)]
        {
            let point = |i: usize| {
                let theta = i as f32 * std::f32::consts::TAU / 128.;
                frame.project_unclipped(
                    sample.position.0 as f32 / 1000. + theta.cos() * radius as f32 / 1000.,
                    sample.position.1 as f32 / 1000. + theta.sin() * radius as f32 / 1000.,
                )
            };
            for i in 0..128 {
                let (a, b) = (point(i), point(i + 1));
                if [a, b]
                    .into_iter()
                    .all(|p| frame.viewport.contains(p) && !frame.minimap.contains(p))
                {
                    ctx.draw_line("UI", a.0, a.1, b.0, b.1, width, 990, color);
                }
            }
        }
        if let Some((x, y)) = frame.project(sample.position) {
            let text = format!(
                "Acquisition: {:.1}   AA: {:.1}",
                sample.radius as f64 / 1000.,
                sample.aa as f64 / 1000.
            );
            let width = (crate::hud_style::width(&text, 16.) + 20.).min(frame.viewport.w);
            let x = (x - width / 2.).clamp(
                frame.viewport.x,
                frame.viewport.x + frame.viewport.w - width,
            );
            let y = (y - 84.).clamp(frame.viewport.y, frame.viewport.y + frame.viewport.h - 28.);
            if ![(x, y), (x + width, y + 28.)]
                .into_iter()
                .any(|p| frame.minimap.contains(p))
            {
                ctx.draw_rect("UI", x, y, width, 28., 991, 2., crate::ui_theme::rgba(0xee));
                ctx.draw_text(
                    "UI",
                    &text,
                    "asset/lt_direct_control/font/medium",
                    (x + 10., y, width - 20., 28.),
                    992,
                    16.,
                    0xfdee00ff,
                    mod_api_stable::TextAlignXV1::Left,
                    mod_api_stable::TextAlignYV1::Center,
                );
            }
        }
    }
    pub(super) fn range_preview(&self) -> Option<((u64, u64), u64)> {
        let s = self.state.lock().ok()?;
        if !s.attack_move_armed || !s.mouse_focused {
            return None;
        }
        let (range, at) = s.attack_range?;
        (at.elapsed() <= Duration::from_millis(250)).then_some((s.champion_position?, range))
    }
    pub fn draw_attack_range(
        &self,
        ctx: &mut StableClient<'_>,
        camera: &crate::camera::CameraControl,
    ) {
        let Some((position, range)) = self.range_preview() else {
            return;
        };
        let Some(frame) = camera.frame() else { return };
        // The ring (1.7.9-dev9, attack_ring.rs): the view is top-down, so a
        // circle on the ground is a circle on screen.
        let (x, y) = (position.0 as f32 / 1000., position.1 as f32 / 1000.);
        let center = frame.project_unclipped(x, y);
        let edge = frame.project_unclipped(x + range as f32 / 1000., y);
        crate::attack_ring::draw(ctx, frame, center, edge.0 - center.0);
    }
    pub(super) fn target_markers(
        &self,
        camera: &crate::camera::CameraControl,
    ) -> (Option<Unit>, Option<Unit>) {
        let Some(frame) = camera.frame() else {
            return (None, None);
        };
        let Ok(s) = self.state.lock() else {
            return (None, None);
        };
        let Some(keys) = s.hover_keys.filter(|k| k.focused) else {
            return (None, None);
        };
        let Some(position) = s.champion_position else {
            return (None, None);
        };
        let enemies_fresh = s
            .units_updated
            .is_some_and(|t| t.elapsed() <= Duration::from_millis(250));
        // A present but empty/expired all-unit snapshot is authoritative. Never
        // replace it with enemy-only data, or let enemy freshness hide allies.
        let hover_units = match s.hover_updated {
            Some(t) if t.elapsed() <= Duration::from_millis(250) => &s.hover_units[..],
            None if enemies_fresh => &s.units[..],
            _ => &[],
        };
        // The previously hovered unit keeps the hover within its tier, so
        // stacked units do not flicker between frames.
        let previous = LAST_HOVER.load(std::sync::atomic::Ordering::Relaxed);
        let hover = keys
            .cursor
            .filter(|p| !camera.command_blocked(*p))
            .and_then(|p| {
                crate::combat::picked(
                    frame,
                    p,
                    hover_units,
                    keys.champion_only,
                    (previous != usize::MAX).then_some(previous),
                )
                .into_iter()
                .find(|id| Some(*id) != s.hover_actor)
            })
            .and_then(|id| hover_units.iter().find(|u| u.id == id))
            .copied();
        LAST_HOVER.store(
            hover.map_or(usize::MAX, |u| u.id),
            std::sync::atomic::Ordering::Relaxed,
        );
        let attack = s
            .target
            .filter(|_| enemies_fresh)
            .map(|order| {
                order
                    .resolve_filtered(position, &s.units, s.champion_only, s.order_range)
                    .0
            })
            .filter(|input| input.kind == mod_api_stable::InputKindV1::Attack.code())
            // The all-unit snapshot is authoritative for visibility/death,
            // including the interval before combat_input refreshes enemies.
            .and_then(|input| {
                hover_units
                    .iter()
                    .find(|u| u.id == input.target.target_id && !u.friendly)
            })
            .copied();
        (hover, attack)
    }
    /// Capture once after input and UI masks. Native drawing, ground feedback
    /// and cursor state consume this same frame's winner, even if the worker
    /// publishes a newer unit snapshot before post_render.
    pub fn refresh_hover(
        &self,
        camera: &crate::camera::CameraControl,
        active: bool,
        skill_target: Option<Option<Unit>>,
    ) -> (Option<Unit>, Option<Unit>) {
        let mut markers = if active {
            self.target_markers(camera)
        } else {
            (None, None)
        };
        if active {
            if let Some(target) = skill_target {
                markers.0 = target.filter(|u| {
                    self.state.lock().is_ok_and(|s| {
                        s.champion_position.is_some()
                            && Some(u.id) != s.hover_actor
                            && s.hover_keys
                                .filter(|k| k.focused)
                                .and_then(|k| k.cursor)
                                .is_some_and(|p| !camera.command_blocked(p))
                    })
                });
            }
        }
        if let Ok(mut s) = self.state.lock() {
            s.frame_markers = markers;
            // Keep the original click time: simulation ticks and held buttons
            // must not restart the pulse. Death, fog, replacement orders and
            // inactive frames discard it rather than replaying it later.
            s.attack_click = s.attack_click.filter(|(id, at)| {
                markers.1.is_some_and(|u| u.id == *id) && at.elapsed() < ATTACK_CLICK_DURATION
            });
            s.frame_click = s.attack_click;
        }
        markers
    }
    pub fn attack_click_feedback(&self) -> Option<(usize, Instant)> {
        self.state.lock().ok().and_then(|s| s.frame_click)
    }
    pub fn draw_targets(
        &self,
        ctx: &mut StableClient<'_>,
        camera: &crate::camera::CameraControl,
        selection_debug: bool,
    ) {
        if !selection_debug {
            return;
        }
        let Some(frame) = camera.frame() else { return };
        let Ok(s) = self.state.lock() else { return };
        let (hover, attack) = s.frame_markers;
        drop(s);
        // Both hovered and selected attack-target markers are debug feedback.
        // Picking and the actual attack order remain independent of drawing.
        if let Some(unit) = hover {
            draw_marker(
                ctx,
                camera,
                frame,
                unit,
                crate::combat::hover_color(unit),
                3.,
                2.,
            );
        }
        if let Some(unit) = attack {
            draw_marker(ctx, camera, frame, unit, 0xff7858ff, 7., 2.);
        }
    }
    /// What Ground ring draws this frame (crate::ground_ring): the hovered
    /// unit, the attack target and the latest attack-click, from the same
    /// markers as the outline.
    pub fn ring_inputs(&self) -> (Option<Unit>, Option<Unit>, Option<(usize, Instant)>) {
        self.state.lock().map_or((None, None, None), |s| {
            (s.frame_markers.0, s.frame_markers.1, s.frame_click)
        })
    }
}
