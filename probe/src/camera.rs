//! Current-build camera geometry and control policy. No simulation writes.
use crate::{platform_input::Keys, Logger};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn contains(self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
    pub fn valid(self) -> bool {
        [self.x, self.y, self.w, self.h]
            .into_iter()
            .all(f32::is_finite)
            && self.w > 0.0
            && self.h > 0.0
            && self.w <= 4096.0
            && self.h <= 4096.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFrame {
    pub viewport: Rect,
    pub center: (f32, f32),
    pub extent: (f32, f32),
    /// Native camera zoom (0.5..=3.0), independent of cropped UI dimensions.
    pub zoom: f32,
    pub minimap: Rect,
}
impl CameraFrame {
    pub fn unproject_minimap(self, point: (f32, f32)) -> Option<(u64, u64)> {
        if !self.valid() || !self.minimap.contains(point) {
            return None;
        }
        let edge = crate::map_edge::world() as f32;
        Some((
            ((point.0 - self.minimap.x) / self.minimap.w * edge).round() as u64,
            ((point.1 - self.minimap.y) / self.minimap.h * edge).round() as u64,
        ))
    }
    pub fn project_minimap(self, point: (u64, u64)) -> (f32, f32) {
        let edge = crate::map_edge::world();
        (
            self.minimap.x + point.0.min(edge) as f32 / edge as f32 * self.minimap.w,
            self.minimap.y + point.1.min(edge) as f32 / edge as f32 * self.minimap.h,
        )
    }
    pub fn valid(self) -> bool {
        self.viewport.valid()
            && self.minimap.valid()
            && [self.center.0, self.center.1, self.extent.0, self.extent.1]
                .into_iter()
                .all(f32::is_finite)
            && self.extent.0 > 0.0
            && self.extent.1 > 0.0
            && self.extent.0 <= 8192.0
            && self.extent.1 <= 8192.0
    }
    /// Native Game texture is 2048 square, cropped at its center into UI.
    /// Its camera extent is NOT the extent of the visible cropped viewport.
    pub fn unproject(self, point: (f32, f32)) -> Option<(u64, u64)> {
        if !self.valid() || !self.viewport.contains(point) || self.minimap.contains(point) {
            return None;
        }
        let x = self.center.0
            + (point.0 - self.viewport.x - self.viewport.w / 2.0) * self.extent.0 / 2048.0;
        let y = self.center.1
            + (point.1 - self.viewport.y - self.viewport.h / 2.0) * self.extent.1 / 2048.0;
        let edge = crate::map_edge::units();
        if !(0.0..=edge).contains(&x) || !(0.0..=edge).contains(&y) {
            return None;
        }
        Some(((x * 1000.0).round() as u64, (y * 1000.0).round() as u64))
    }
    /// The world point under `point` (world units, x 1000 = map units),
    /// on the map or past its border; None over the HUD, the minimap or
    /// outside the viewport.
    pub fn unproject_free(self, point: (f32, f32)) -> Option<(f32, f32)> {
        if !self.valid() || !self.viewport.contains(point) || self.minimap.contains(point) {
            return None;
        }
        Some((
            self.center.0
                + (point.0 - self.viewport.x - self.viewport.w / 2.0) * self.extent.0 / 2048.0,
            self.center.1
                + (point.1 - self.viewport.y - self.viewport.h / 2.0) * self.extent.1 / 2048.0,
        ))
    }
    /// The ground point of a move or attack-move order at `point`: like
    /// `unproject`, but a point past the map's border is the nearest point
    /// on the map (League: a click past the edge still walks towards it).
    /// The HUD, the minimap and outside the viewport stay no order.
    pub fn unproject_order(self, point: (f32, f32)) -> Option<(u64, u64)> {
        if !self.valid() || !self.viewport.contains(point) || self.minimap.contains(point) {
            return None;
        }
        let x = self.center.0
            + (point.0 - self.viewport.x - self.viewport.w / 2.0) * self.extent.0 / 2048.0;
        let y = self.center.1
            + (point.1 - self.viewport.y - self.viewport.h / 2.0) * self.extent.1 / 2048.0;
        let (x, y) = on_map((x, y));
        Some(((x * 1000.0).round() as u64, (y * 1000.0).round() as u64))
    }
    pub fn project(self, point: (u64, u64)) -> Option<(f32, f32)> {
        if !self.valid() {
            return None;
        }
        let result = self.project_unclipped(point.0 as f32 / 1000., point.1 as f32 / 1000.);
        (self.viewport.contains(result) && !self.minimap.contains(result)).then_some(result)
    }
    pub fn project_unclipped(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.viewport.x + self.viewport.w / 2.0 + (x - self.center.0) * 2048.0 / self.extent.0,
            self.viewport.y + self.viewport.h / 2.0 + (y - self.center.1) * 2048.0 / self.extent.1,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Free((f32, f32)),
    /// Follow this player: the camera centred exactly on their champion
    /// (a hard lock, as in League). Since 1.7.2-dev8 the game's own follow
    /// mode with its easing skipped (`windows/view.rs`), so the centre is
    /// the champion as the viewer draws him; the point is the simulation's
    /// position, used only where no drawn one is (tests, the log).
    ///
    /// Superseded 2026-11-05 (1.7.2-dev8): 1.7.2-dev4 to dev7 wrote this
    /// point as the game's free-mode target; the simulation's position moves
    /// at the tick rate while the champion is drawn between ticks, so the
    /// champion jittered on screen (seen in game by the author on 0.7.1,
    /// 1.7.2-dev7).
    Follow(usize, (f32, f32)),
}
impl Request {
    fn on_map(self) -> Self {
        match self {
            Self::Free(at) => Self::Free(on_map(at)),
            Self::Follow(player, at) => Self::Follow(player, on_map(at)),
        }
    }
}
/// `at` kept on the map (0..=960 world units each way on the base map;
/// `map_edge` on a bigger one). The mod owns the
/// game's camera clamp while it owns the camera (`camera_margin`), so every
/// centre it writes is kept on the map here: the camera may centre a
/// champion at the map's edge, never a point past it.
pub fn on_map(at: (f32, f32)) -> (f32, f32) {
    let edge = crate::map_edge::units();
    let axis = |v: f32| {
        if v.is_finite() {
            v.clamp(0., edge)
        } else {
            edge / 2.
        }
    };
    (axis(at.0), axis(at.1))
}
/// The game's camera selection as the viewer hook read it: the mode (1 is
/// free) and, in free mode, the target the game last centred on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NativeCamera {
    pub mode: u32,
    pub target: Option<(f32, f32)>,
}
impl From<u32> for NativeCamera {
    fn from(mode: u32) -> Self {
        Self { mode, target: None }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vision {
    #[default]
    Own,
    Other,
    All,
}
impl Vision {
    pub fn native(self, side: usize) -> Option<u8> {
        if side > 1 {
            return None;
        }
        Some(match self {
            Self::All => 0,
            Self::Own => side as u8 + 1,
            Self::Other => 2 - side as u8,
        })
    }
    pub fn index(self) -> usize {
        match self {
            Self::Own => 0,
            Self::Other => 1,
            Self::All => 2,
        }
    }
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Other,
            2 => Self::All,
            _ => Self::Own,
        }
    }
    /// Whether this choice shows a unit of `team` to the player on `side`;
    /// `seen(s)` says whether side `s` sees it. Your own team and what it
    /// sees always count.
    pub fn shows(self, side: usize, team: usize, seen: impl Fn(usize) -> bool) -> bool {
        if team == side || seen(side) {
            return true;
        }
        match self {
            Self::Own => false,
            Self::Other => side < 2 && (team == 1 - side || seen(1 - side)),
            Self::All => true,
        }
    }
}
/// The strip's vision choice (`Vision::index`), published by the client
/// each frame for the simulation workers: every unit it shows can be
/// hovered, selected, attacked and aimed at (user, 2026-10-18).
static SHOWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn publish_vision(vision: Vision) {
    SHOWN.store(vision.index(), std::sync::atomic::Ordering::Relaxed);
}
pub fn shown_vision() -> Vision {
    Vision::from_index(SHOWN.load(std::sync::atomic::Ordering::Relaxed))
}
#[derive(Default)]
struct State {
    frame: Option<(CameraFrame, Instant)>,
    blocked: Vec<Rect>,
    command_blocked: Vec<Rect>,
    engaged: bool,
    /// Centred on the champion since the match started or control was
    /// last taken; a pause and resume keeps the camera where it is.
    centred: bool,
    locked: bool,
    toggle_requested: bool,
    previous_y: bool,
    previous_middle: bool,
    drag_active: bool,
    previous_cursor: Option<(f32, f32)>,
    expected_follow: bool,
    interrupted_space: bool,
    vision: Vision,
}
#[derive(Default)]
pub struct CameraControl {
    state: Mutex<State>,
}
impl CameraControl {
    pub fn set_vision(&self, vision: Vision) {
        if let Ok(mut s) = self.state.lock() {
            s.vision = vision;
        }
    }
    pub fn vision(&self) -> Vision {
        self.state.lock().map_or(Vision::Own, |s| s.vision)
    }
    /// Copied into the camera's own lists (kept between frames).
    pub fn set_blocked(&self, rects: &[Rect]) {
        if let Ok(mut s) = self.state.lock() {
            s.blocked.clear();
            s.blocked.extend_from_slice(rects);
            s.command_blocked.clear();
            s.command_blocked.extend_from_slice(rects);
        }
    }
    pub fn set_command_blocked(&self, rects: &[Rect]) {
        if let Ok(mut s) = self.state.lock() {
            s.command_blocked.clear();
            s.command_blocked.extend_from_slice(rects);
        }
    }
    pub fn command_blocked(&self, p: (f32, f32)) -> bool {
        self.state
            .lock()
            .map_or(true, |s| s.command_blocked.iter().any(|r| r.contains(p)))
    }
    pub fn overlay_blockers(&self) -> Vec<Rect> {
        self.state
            .lock()
            .map_or_else(|_| Vec::new(), |s| s.blocked.clone())
    }
    pub fn overlay_intersects(&self, r: Rect) -> bool {
        self.state.lock().map_or(true, |s| {
            s.blocked
                .iter()
                .any(|b| r.x < b.x + b.w && r.x + r.w > b.x && r.y < b.y + b.h && r.y + r.h > b.y)
        })
    }
    pub fn capture(&self, frame: CameraFrame) {
        if let Ok(mut s) = self.state.lock() {
            s.frame = frame.valid().then_some((frame, Instant::now()));
        }
    }
    pub fn frame(&self) -> Option<CameraFrame> {
        let s = self.state.lock().ok()?;
        s.frame
            .filter(|(_, t)| t.elapsed() <= Duration::from_millis(250))
            .map(|(f, _)| f)
    }
    pub fn reset(&self) {
        if let Ok(mut s) = self.state.lock() {
            *s = State::default();
        }
    }
    /// A new match or a save exit: everything, vision back to your side.
    pub fn reset_session(&self, keys: Keys) {
        self.reset_keeping(keys, Vision::Own);
    }
    /// Another champion of your team: the camera starts over on it, the
    /// vision choice stays (user, 2026-10-18).
    pub fn reset_for_swap(&self, keys: Keys) {
        self.reset_keeping(keys, self.vision());
    }
    fn reset_keeping(&self, keys: Keys, vision: Vision) {
        if let Ok(mut s) = self.state.lock() {
            *s = State {
                previous_y: keys.camera_toggle,
                previous_middle: keys.middle,
                interrupted_space: keys.space,
                vision,
                ..State::default()
            };
        }
    }
    /// End manual gestures at a handoff while retaining zoom/vision/lock choices.
    pub fn suspend(&self, keys: Keys) {
        if let Ok(mut s) = self.state.lock() {
            s.centred = false;
            s.drag_active = false;
            s.previous_middle = keys.middle;
            s.previous_y = keys.camera_toggle;
            s.previous_cursor = None;
            s.expected_follow = false;
            s.interrupted_space = keys.space;
            s.toggle_requested = false;
        }
    }
    pub fn blocked(&self, p: (f32, f32)) -> bool {
        self.state
            .lock()
            .map_or(true, |s| s.blocked.iter().any(|r| r.contains(p)))
    }
    pub fn describe(&self) -> &'static str {
        self.state.lock().map_or("camera unavailable", |s| {
            if s.locked {
                "camera locked"
            } else if s.expected_follow {
                "camera following (Space)"
            } else {
                "camera free"
            }
        })
    }
    pub fn request_toggle(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.toggle_requested = !s.toggle_requested;
        }
    }
    pub fn set_locked(&self, locked: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.locked = locked;
        }
    }
    pub fn locked(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|s| s.locked || s.expected_follow)
    }
    /// Called only inside the bound viewer's native borrow, including paused
    /// updates. The caller applies this request through native camera config.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &self,
        frame: CameraFrame,
        native: impl Into<NativeCamera>,
        keys: Keys,
        player: usize,
        champion: impl Into<Option<(u64, u64)>>,
        running: bool,
        dt: f32,
        log: &Logger,
    ) -> Option<Request> {
        if crate::ui_state::SETTINGS_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let champion = champion.into();
        let native = native.into();
        let native_mode = native.mode;
        let mut s = self.state.lock().ok()?;
        let mut recenter = !s.engaged || running && !s.centred;
        if !s.engaged {
            s.engaged = true;
            s.locked = keys.camera_lock_default;
        }
        let minimap_navigation = keys.focused
            && !keys.emote_capture
            && keys.left
            && keys.cursor.is_some_and(|p| frame.minimap.contains(p));
        // Following keeps the game's follow mode (2), so the game turning it
        // into free mode (1) means it moved the camera itself: the minimap
        // click navigated (as until 1.7.2-dev3; dev4 to dev7 compared the
        // free-mode target the mod had written). A left press on the
        // minimap that the game did not act on (a ping) keeps the lock.
        let navigated = native_mode == 1;
        if s.expected_follow && navigated && minimap_navigation && !recenter {
            s.locked = false;
            s.expected_follow = false;
            s.interrupted_space = keys.space;
            log.write("CAMERA explicit minimap navigation; unlocked");
        }
        if s.toggle_requested
            || keys.focused && !keys.emote_capture && keys.camera_toggle && !s.previous_y
        {
            s.toggle_requested = false;
            s.locked = !s.locked;
            s.interrupted_space = false;
            log.write(&format!("CAMERA Y locked={}", s.locked));
        }
        if !keys.space {
            s.interrupted_space = false;
        }
        let mut request = None;
        let mut drag = false;
        if !keys.focused
            || keys.emote_capture
            || !keys.middle
            || keys.camera_options.is_some_and(|o| !o.1)
        {
            s.drag_active = false;
        } else if !s.previous_middle {
            s.drag_active = keys.cursor.is_some_and(|p| {
                frame.viewport.contains(p)
                    && !frame.minimap.contains(p)
                    && !s.blocked.iter().any(|r| r.contains(p))
            });
        }
        if s.drag_active && s.previous_middle {
            if let (Some(current), Some(previous)) = (keys.cursor, s.previous_cursor) {
                let delta = (current.0 - previous.0, current.1 - previous.1);
                if delta != (0.0, 0.0) {
                    s.locked = false;
                    s.interrupted_space = keys.space;
                    request = Some(Request::Free((
                        frame.center.0 - delta.0 * frame.extent.0 / 2048.0,
                        frame.center.1 - delta.1 * frame.extent.1 / 2048.0,
                    )));
                    drag = true;
                    recenter = false;
                }
            }
        }
        let following =
            champion.is_some() && (s.locked || keys.focused && keys.space && !s.interrupted_space);
        if following && !drag {
            let at = champion.map_or(frame.center, |c| (c.0 as f32 / 1000.0, c.1 as f32 / 1000.0));
            request = Some(Request::Follow(player, at));
        } else if let Some(champion) = champion.filter(|_| recenter) {
            request = Some(Request::Free((
                champion.0 as f32 / 1000.0,
                champion.1 as f32 / 1000.0,
            )));
        } else if !drag {
            if s.expected_follow || native_mode != 1 {
                request = Some(Request::Free(frame.center));
            }
            if keys.focused && !keys.emote_capture && !keys.middle {
                if let Some(p) = keys
                    .cursor
                    .filter(|_| keys.camera_options.is_none_or(|o| o.0))
                    .filter(|p| (0.0..1920.0).contains(&p.0) && (0.0..1080.0).contains(&p.1))
                {
                    let dx = if p.0 < 12.0 {
                        -1.0
                    } else if p.0 >= 1908.0 {
                        1.0
                    } else {
                        0.0
                    };
                    let dy = if p.1 < 12.0 {
                        -1.0
                    } else if p.1 >= 1068.0 {
                        1.0
                    } else {
                        0.0
                    };
                    if dx != 0.0 || dy != 0.0 {
                        let elapsed = if dt.is_finite() {
                            dt.clamp(0.0, 0.05)
                        } else {
                            0.0
                        };
                        request = Some(Request::Free((
                            frame.center.0
                                + dx * 800.0
                                    * elapsed
                                    * keys.camera_options.map_or(1., |o| o.3 / 1.4)
                                    * frame.extent.0
                                    / 2048.0,
                            frame.center.1
                                + dy * 800.0
                                    * elapsed
                                    * keys.camera_options.map_or(1., |o| o.3 / 1.4)
                                    * frame.extent.1
                                    / 2048.0,
                        )));
                    }
                }
            }
        }
        if !following
            && !drag
            && keys.focused
            && !keys.emote_capture
            && (keys.dx != 0 || keys.dy != 0)
        {
            let elapsed = if dt.is_finite() {
                dt.clamp(0., 0.05)
            } else {
                0.
            };
            let speed = 800. * elapsed * keys.camera_options.map_or(1., |o| o.3 / 1.4);
            request = Some(Request::Free((
                frame.center.0 + keys.dx as f32 * speed * frame.extent.0 / 2048.,
                frame.center.1 + keys.dy as f32 * speed * frame.extent.1 / 2048.,
            )));
        }
        s.expected_follow = following && !drag;
        let request = request.map(Request::on_map);
        s.previous_y = keys.camera_toggle;
        s.previous_middle = keys.middle;
        s.previous_cursor = keys.cursor;
        s.centred |= running;
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pause_and_resume_keeps_the_camera_where_it_is() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-pause");
        let f = frame();
        let keys = Keys {
            focused: true,
            ..Keys::default()
        };
        let centre = Some(Request::Free((300., 400.)));
        // Match start centres once; the shop or F11 pause does not again.
        assert_eq!(
            camera.step(f, 1, keys, 4, (300_000, 400_000), true, 0.016, &log),
            centre
        );
        for running in [true, false, false, true, true] {
            assert_ne!(
                camera.step(f, 1, keys, 4, (300_000, 400_000), running, 0.016, &log),
                centre
            );
        }
        // Taking control back from the AI still does.
        camera.suspend(keys);
        assert_eq!(
            camera.step(f, 1, keys, 4, (300_000, 400_000), true, 0.016, &log),
            centre
        );
    }
    #[test]
    fn reclaim_recenters_without_replaying_a_drag_or_resetting_vision() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-handoff");
        let f = frame();
        let keys = Keys {
            focused: true,
            ..Keys::default()
        };
        camera.step(f, 1, keys, 4, (300_000, 400_000), true, 0.016, &log);
        camera.set_vision(Vision::Other);
        camera.suspend(Keys {
            middle: true,
            camera_toggle: true,
            ..keys
        });
        assert_eq!(camera.vision(), Vision::Other);
        assert_eq!(
            camera.step(f, 1, keys, 4, (500_000, 600_000), true, 0.016, &log),
            Some(Request::Free((500., 600.)))
        );
        camera.set_locked(true);
        camera.suspend(keys);
        assert_eq!(
            camera.step(f, 1, keys, 4, (500_000, 600_000), true, 0.016, &log),
            Some(Request::Follow(4, (500., 600.)))
        );
    }
    #[test]
    fn vision_modes_follow_controlled_side_and_clear_for_next_session() {
        assert_eq!(Vision::Own.native(0), Some(1));
        assert_eq!(Vision::Own.native(1), Some(2));
        assert_eq!(Vision::Other.native(0), Some(2));
        assert_eq!(Vision::Other.native(1), Some(1));
        for side in 0..2 {
            assert_eq!(Vision::All.native(side), Some(0));
        }
        assert_eq!(Vision::Own.native(2), None);
        let camera = CameraControl::default();
        camera.set_vision(Vision::Other);
        // A teammate swap keeps the choice; a new match resets it.
        camera.reset_for_swap(Keys::default());
        assert_eq!(camera.vision(), Vision::Other);
        camera.reset_session(Keys::default());
        assert_eq!(camera.vision(), Vision::Own);
    }
    #[test]
    fn each_vision_choice_shows_what_that_side_sees() {
        // A player on side 0; `seen` lists the sides that see the unit.
        let shows =
            |v: Vision, team: usize, seen: &[usize]| v.shows(0, team, |s| seen.contains(&s));
        for v in [Vision::Own, Vision::Other, Vision::All] {
            assert!(shows(v, 0, &[])); // your team
            assert!(shows(v, 1, &[0])); // an enemy your team sees
        }
        // An enemy and a monster in your fog.
        assert!(!shows(Vision::Own, 1, &[1]));
        assert!(shows(Vision::Other, 1, &[]));
        assert!(shows(Vision::Other, 2, &[1]));
        assert!(!shows(Vision::Other, 2, &[]));
        assert!(shows(Vision::All, 2, &[]));
        assert_eq!(Vision::from_index(Vision::All.index()), Vision::All);
    }
    #[test]
    fn minimap_projection_is_independent_of_camera_pan_and_zoom() {
        let mut f = frame();
        for (point, screen) in [
            ((0, 0), (1581., 740.)),
            ((480_000, 480_000), (1741., 900.)),
            ((960_000, 960_000), (1901., 1060.)),
        ] {
            assert_eq!(f.project_minimap(point), screen);
            if point == (960_000, 960_000) {
                assert!(f.unproject_minimap(screen).is_none()); // Rect excludes its right/bottom edge.
            } else {
                assert_eq!(f.unproject_minimap(screen), Some(point));
            }
        }
        f.center = (180., 790.);
        f.extent = (2048., 2048.);
        assert_eq!(f.unproject_minimap((1741., 900.)), Some((480_000, 480_000)));
        assert!(f.unproject_minimap((1580., 900.)).is_none());
        assert!(f.unproject_minimap((f32::NAN, 900.)).is_none());
    }
    fn frame() -> CameraFrame {
        CameraFrame {
            viewport: Rect {
                x: 0.,
                y: 50.,
                w: 1920.,
                h: 974.,
            },
            center: (480., 480.),
            extent: (1024., 1024.),
            zoom: 1.,
            minimap: Rect {
                x: 1581.,
                y: 740.,
                w: 320.,
                h: 320.,
            },
        }
    }
    #[test]
    fn next_session_clears_lock_and_drag_without_replaying_held_camera_keys() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-session-reset");
        let f = frame();
        let held = Keys {
            focused: true,
            camera_toggle: true,
            middle: true,
            space: true,
            cursor: Some((960., 537.)),
            ..Keys::default()
        };
        camera.capture(f);
        camera.step(f, 1, held, 7, (200_000, 200_000), true, 0.016, &log);
        camera.reset_session(held);
        assert!(camera.frame().is_none());
        camera.step(f, 1, held, 4, (300_000, 400_000), false, 0.016, &log);
        assert_eq!(camera.describe(), "camera free");
        assert!(!camera.state.lock().unwrap().drag_active);
        camera.step(
            f,
            1,
            Keys {
                focused: true,
                ..Keys::default()
            },
            4,
            (300_000, 400_000),
            false,
            0.016,
            &log,
        );
        camera.step(
            f,
            1,
            Keys {
                focused: true,
                camera_toggle: true,
                ..Keys::default()
            },
            4,
            (300_000, 400_000),
            false,
            0.016,
            &log,
        );
        assert_eq!(camera.describe(), "camera locked");
    }
    #[test]
    fn cropped_texture_picking_tracks_pan_zoom_and_roundtrips() {
        let f = frame();
        assert_eq!(f.unproject((960., 537.)), Some((480_000, 480_000)));
        assert_eq!(f.unproject((1060., 637.)), Some((530_000, 530_000)));
        assert_eq!(f.project((530_000, 530_000)), Some((1060., 637.)));
        let panned = CameraFrame {
            center: (580., 280.),
            ..f
        };
        assert_eq!(panned.unproject((1060., 637.)), Some((630_000, 330_000)));
        let zoomed = CameraFrame {
            extent: (512., 512.),
            zoom: 1.,
            ..panned
        };
        assert_eq!(zoomed.unproject((1060., 637.)), Some((605_000, 305_000)));
        let narrow = CameraFrame {
            viewport: Rect {
                x: 942.,
                y: 50.,
                w: 978.,
                h: 974.,
            },
            ..f
        };
        assert_eq!(narrow.unproject((1431., 537.)), Some((480_000, 480_000)));
    }
    #[test]
    fn rejects_ui_minimap_nonfinite_and_off_map_points() {
        let f = frame();
        assert_eq!(f.unproject((960., 20.)), None);
        assert_eq!(f.unproject((1600., 800.)), None);
        assert_eq!(f.unproject((f32::NAN, 100.)), None);
        assert!(!CameraFrame {
            extent: (0., 1.),
            zoom: 1.,
            ..f
        }
        .valid());
        assert_eq!(
            CameraFrame {
                center: (0., 0.),
                ..f
            }
            .unproject((100., 100.)),
            None
        );
    }
    #[test]
    fn an_order_past_the_border_goes_to_the_nearest_point_on_the_map() {
        // The camera at the map's top-left corner: half the view is past it.
        let f = CameraFrame {
            center: (0., 0.),
            ..frame()
        };
        assert_eq!(f.unproject((100., 100.)), None);
        assert_eq!(f.unproject_order((100., 100.)), Some((0, 0)));
        assert_eq!(f.unproject_order((960., 100.)), Some((0, 0)));
        assert_eq!(f.unproject_order((1060., 100.)), Some((50_000, 0)));
        let far = CameraFrame {
            center: (960., 960.),
            ..frame()
        };
        assert_eq!(
            far.unproject_order((1500., 1000.)),
            Some((960_000, 960_000))
        );
        // On the map it is the same point as `unproject`.
        assert_eq!(
            frame().unproject_order((1060., 637.)),
            frame().unproject((1060., 637.))
        );
        // The HUD above the viewport, the minimap and bad input stay no order.
        assert_eq!(f.unproject_order((960., 20.)), None);
        assert_eq!(f.unproject_order((1600., 800.)), None);
        assert_eq!(f.unproject_order((f32::NAN, 100.)), None);
    }
    #[test]
    fn paused_drag_unlocks_and_survives_crossing_hud() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-drag");
        let k = Keys {
            focused: true,
            cursor: Some((960., 537.)),
            ..Keys::default()
        };
        let f = frame();
        camera.step(f, 0, k, 7, (200_000, 300_000), false, 0.016, &log);
        camera.step(
            f,
            1,
            Keys {
                camera_toggle: true,
                ..k
            },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        camera.step(
            f,
            2,
            Keys { middle: true, ..k },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                2,
                Keys {
                    middle: true,
                    cursor: Some((1060., 537.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                false,
                0.,
                &log
            ),
            Some(Request::Free((430., 480.)))
        );
        assert_eq!(camera.describe(), "camera free");
        camera.set_blocked(&[Rect {
            x: 900.,
            y: 500.,
            w: 100.,
            h: 100.,
        }]);
        camera.step(
            f,
            1,
            Keys { middle: true, ..k },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    middle: true,
                    cursor: Some((1100., 537.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                false,
                0.016,
                &log
            ),
            Some(Request::Free((410., 480.)))
        );
    }
    #[test]
    fn death_keeps_drag_and_edge_pan_without_following_an_absent_champion() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-dead-drag");
        let f = frame();
        let keys = Keys {
            focused: true,
            cursor: Some((960., 537.)),
            ..Default::default()
        };
        camera.step(f, 1, keys, 7, (200_000, 300_000), true, 0.016, &log);
        camera.step(
            f,
            1,
            Keys {
                camera_toggle: true,
                ..keys
            },
            7,
            (200_000, 300_000),
            true,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(f, 2, keys, 7, None, true, 0.016, &log),
            Some(Request::Free(f.center))
        );
        assert_eq!(camera.describe(), "camera locked"); // Keep intent until deliberate pan.
        camera.step(
            f,
            1,
            Keys {
                middle: true,
                space: true,
                ..keys
            },
            7,
            None,
            true,
            0.016,
            &log,
        );
        camera.set_blocked(&[Rect {
            x: 1000.,
            y: 500.,
            w: 100.,
            h: 100.,
        }]);
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    middle: true,
                    space: true,
                    cursor: Some((1060., 537.)),
                    ..keys
                },
                7,
                None,
                false,
                0.,
                &log
            ),
            Some(Request::Free((430., 480.)))
        );
        assert_eq!(camera.describe(), "camera free");
        // A drag interrupted held-Space intent; respawn must not unexpectedly snap.
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    space: true,
                    cursor: Some((1060., 537.)),
                    ..keys
                },
                7,
                (900_000, 30_000),
                false,
                0.016,
                &log
            ),
            None
        );
        camera.step(f, 1, keys, 7, None, true, 0.016, &log);
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    cursor: Some((1., 537.)),
                    ..keys
                },
                7,
                None,
                true,
                0.02,
                &log
            ),
            Some(Request::Free((472., 480.)))
        );
    }
    #[test]
    fn death_retains_lock_intent_for_respawn_but_does_not_capture_hud_drags() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-dead-lock");
        let f = frame();
        let keys = Keys {
            focused: true,
            cursor: Some((960., 537.)),
            ..Default::default()
        };
        camera.step(f, 1, keys, 7, None, true, 0.016, &log);
        camera.step(
            f,
            1,
            Keys {
                camera_toggle: true,
                ..keys
            },
            7,
            None,
            true,
            0.016,
            &log,
        );
        assert_eq!(camera.step(f, 1, keys, 7, None, true, 0.016, &log), None);
        assert_eq!(
            camera.step(f, 1, keys, 7, (900_000, 30_000), true, 0.016, &log),
            Some(Request::Follow(7, (900., 30.)))
        );
        camera.reset();
        camera.set_blocked(&[Rect {
            x: 900.,
            y: 500.,
            w: 100.,
            h: 100.,
        }]);
        camera.step(f, 1, keys, 7, None, true, 0.016, &log);
        camera.step(
            f,
            1,
            Keys {
                middle: true,
                ..keys
            },
            7,
            None,
            true,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    middle: true,
                    cursor: Some((1060., 537.)),
                    ..keys
                },
                7,
                None,
                true,
                0.016,
                &log
            ),
            None
        );
    }
    #[test]
    fn held_space_survives_native_mode_changes_and_releases_in_place() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("space-follow");
        let k = Keys {
            focused: true,
            ..Keys::default()
        };
        let f = frame();
        camera.step(f, 0, k, 7, (200_000, 300_000), true, 0.016, &log);
        for mode in [1, 2, 1, 0, 2] {
            assert_eq!(
                camera.step(
                    f,
                    mode,
                    Keys { space: true, ..k },
                    7,
                    (200_000, 300_000),
                    true,
                    0.016,
                    &log
                ),
                Some(Request::Follow(7, (200., 300.)))
            );
        }
        assert_eq!(
            camera.step(f, 2, k, 7, (200_000, 300_000), true, 0.016, &log),
            Some(Request::Free(f.center))
        );
    }
    #[test]
    fn edge_scroll_uses_window_edges_even_over_hud_and_minimap() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("outer-edges");
        let k = Keys {
            focused: true,
            ..Keys::default()
        };
        let f = frame();
        camera.step(f, 0, k, 7, (200_000, 300_000), true, 0.016, &log);
        camera.set_blocked(&[
            Rect {
                x: 0.,
                y: 0.,
                w: 1920.,
                h: 100.,
            },
            Rect {
                x: 0.,
                y: 1000.,
                w: 1920.,
                h: 80.,
            },
        ]);
        for (cursor, expected) in [
            ((960., 2.), (480., 473.6)),
            ((960., 1078.), (480., 486.4)),
            ((1918., 800.), (486.4, 480.)),
            ((2., 537.), (473.6, 480.)),
        ] {
            assert_eq!(
                camera.step(
                    f,
                    1,
                    Keys {
                        cursor: Some(cursor),
                        ..k
                    },
                    7,
                    (200_000, 300_000),
                    true,
                    0.016,
                    &log
                ),
                Some(Request::Free(expected))
            );
        }
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    cursor: Some((960., 60.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            None
        );
        camera.step(
            f,
            1,
            Keys {
                camera_toggle: true,
                ..k
            },
            7,
            (200_000, 300_000),
            true,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                2,
                Keys {
                    cursor: Some((960., 2.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            Some(Request::Follow(7, (200., 300.)))
        );
    }
    #[test]
    fn drag_started_on_hud_never_captures_and_release_ends_capture() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("drag-capture");
        let k = Keys {
            focused: true,
            cursor: Some((960., 537.)),
            ..Keys::default()
        };
        let f = frame();
        camera.step(f, 0, k, 7, (200_000, 300_000), false, 0.016, &log);
        camera.set_blocked(&[Rect {
            x: 900.,
            y: 500.,
            w: 100.,
            h: 100.,
        }]);
        camera.step(
            f,
            1,
            Keys { middle: true, ..k },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    middle: true,
                    cursor: Some((1100., 537.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                false,
                0.016,
                &log
            ),
            None
        );
        camera.step(
            f,
            1,
            Keys {
                cursor: Some((1100., 537.)),
                ..k
            },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        camera.step(
            f,
            1,
            Keys {
                middle: true,
                cursor: Some((1100., 537.)),
                ..k
            },
            7,
            (200_000, 300_000),
            false,
            0.016,
            &log,
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys { middle: true, ..k },
                7,
                (200_000, 300_000),
                false,
                0.016,
                &log
            ),
            Some(Request::Free((550., 480.)))
        );
        assert_eq!(
            camera.step(f, 1, k, 7, (200_000, 300_000), false, 0.016, &log),
            None
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    cursor: Some((1200., 537.)),
                    ..k
                },
                7,
                (200_000, 300_000),
                false,
                0.016,
                &log
            ),
            None
        );
    }
    #[test]
    fn temporary_follow_releases_in_place_and_explicit_minimap_unlocks() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera");
        let k = Keys {
            focused: true,
            ..Keys::default()
        };
        let f = frame();
        assert_eq!(
            camera.step(f, 0, k, 7, (200_000, 300_000), true, 0.016, &log),
            Some(Request::Free((200., 300.)))
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys { space: true, ..k },
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            Some(Request::Follow(7, (200., 300.)))
        );
        assert_eq!(
            camera.step(f, 2, k, 7, (200_000, 300_000), true, 0.016, &log),
            Some(Request::Free(f.center))
        );
        assert_eq!(
            camera.step(
                f,
                1,
                Keys {
                    camera_toggle: true,
                    ..k
                },
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            Some(Request::Follow(7, (200., 300.)))
        );
        assert_eq!(
            camera.step(f, 2, k, 7, (200_000, 300_000), true, 0.016, &log),
            Some(Request::Follow(7, (200., 300.)))
        );
        let on_minimap = Keys {
            left: true,
            cursor: Some((1600., 800.)),
            ..k
        };
        // A left press on the minimap the game did not act on (still the
        // follow mode the mod wrote) keeps the lock.
        let kept = NativeCamera::from(2);
        assert_eq!(
            camera.step(
                f,
                kept,
                on_minimap,
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            Some(Request::Follow(7, (200., 300.)))
        );
        assert_eq!(camera.describe(), "camera locked");
        // The game moved the camera to the clicked point: unlocked there.
        let moved = NativeCamera {
            mode: 1,
            target: Some((600., 700.)),
        };
        assert_eq!(
            camera.step(
                f,
                moved,
                on_minimap,
                7,
                (200_000, 300_000),
                true,
                0.016,
                &log
            ),
            None
        );
        assert_eq!(camera.describe(), "camera free");
    }
    #[test]
    fn following_centres_exactly_on_the_champion_and_stays_on_the_map() {
        let camera = CameraControl::default();
        let log = crate::test_support::logger("camera-hard-lock");
        let f = frame();
        let k = Keys {
            focused: true,
            ..Keys::default()
        };
        camera.step(f, 1, k, 7, (200_000, 300_000), true, 0.016, &log);
        camera.set_locked(true);
        // Every frame the request is the champion's own position, however
        // far the camera is from it (no easing).
        for (champion, at) in [
            ((200_000, 300_000), (200., 300.)),
            ((900_500, 12_250), (900.5, 12.25)),
            ((0, 960_000), (0., 960.)),
        ] {
            assert_eq!(
                camera.step(f, 1, k, 7, champion, true, 0.016, &log),
                Some(Request::Follow(7, at))
            );
        }
        // A centre past the map is never asked for.
        assert_eq!(
            camera.step(f, 1, k, 7, (990_000, 1_200_000), true, 0.016, &log),
            Some(Request::Follow(7, (960., 960.)))
        );
        assert_eq!(on_map((-5., 1e9)), (0., 960.));
        assert_eq!(on_map((f32::NAN, 12.)), (480., 12.));
    }
}
