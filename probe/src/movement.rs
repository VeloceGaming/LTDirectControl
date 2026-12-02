//! Persistent player orders (move, attack, attack-move, stop), movement
//! steering toward them, click feedback and own-team athlete selection.
use super::{
    combat::{Order, Unit},
    own_selection::{contract_team, MatchKey, OwnSelection, PlayerIdentity, TeamScan},
    platform_input::Keys,
    Logger,
};
use mod_api_stable::{InputV1, RecordKindV1, StableClient};
use std::sync::Mutex;
use std::time::{Duration, Instant};
mod lineup;
const LANES: [&str; 5] = ["top", "jungle", "mid", "bottom", "support"];
pub(crate) const ATTACK_CLICK_DURATION: Duration = Duration::from_millis(120);
/// While right-click is held after a move (or Shift + right-click
/// attack-move), the order is re-issued to the cursor this often: 250 ms,
/// League's rate as players estimate it, about four a second (the author,
/// 2026-11-05: "the same speed as League"; Riot publishes no number).
/// Single clicks are not limited by it.
///
/// Superseded 2026-11-05 (1.7.2-dev8): 100 ms (the author, 2026-10-19).
pub(crate) const HOLD_REPEAT: Duration = Duration::from_millis(250);
#[derive(Clone, Copy)]
pub struct CosmeticAnchor {
    pub key: MatchKey,
    pub player: usize,
    pub position: Option<(u64, u64)>,
}
#[derive(Clone, Copy)]
pub struct ClickFeedback {
    pub position: (u64, u64),
    pub attack: bool,
    pub minimap: bool,
    pub at: Instant,
}

#[derive(Default)]
struct State {
    navigation: Option<crate::map_path::Grid>,
    pending_navigation: Option<crate::map_path::Grid>,
    route: std::collections::VecDeque<(u64, u64)>,
    trace_at: Option<Instant>,
    trace_count: usize,
    steering_trace: Option<((u64, u64), bool)>,
    selection: OwnSelection,
    previous_choice: Option<usize>,
    notice: String,
    updated: Option<Instant>,
    target: Option<Order>,
    /// The ground order a direct attack order replaced, with its `route`.
    /// A champion whose attack does not lock him keeps following it.
    carry: Option<Order>,
    /// Whether the controlled champion's last basic attack locked him in
    /// place (true) or left him free to move (false), learned from the attack
    /// itself by the native attack hook. None until his first attack.
    attack_kind: Option<((MatchKey, usize), bool)>,
    command_stamp: Option<crate::input_trace::Stamp>,
    units: Vec<Unit>,
    units_updated: Option<Instant>,
    /// Acquisition range from the same simulation borrow as `units`. AA reach
    /// is checked separately while an attack waits for its cooldown.
    order_range: Option<u64>,
    acquisition_debug: Option<AcquisitionDebug>,
    previous_left: bool,
    previous_attack_move: bool,
    attack_move_armed: bool,
    marker: Option<(u64, u64)>,
    champion_position: Option<(u64, u64)>,
    previous_right: bool,
    /// Right-click held after a ground order: (attack-move, last issued).
    /// None after an attack on a clicked unit, which holding never repeats.
    right_hold: Option<(bool, Instant)>,
    previous_stop: bool,
    previous_recall: bool,
    pending_recall: Option<Instant>,
    cancel_recall: bool,
    /// Latest manual ground Move or S stop. Attack, A-click and recall clear
    /// it; automatic chase/hold inputs never set it.
    manual_release: Option<Instant>,
    native_action: Option<(usize, Instant)>,
    mouse_focused: bool,
    attack_range: Option<(u64, Instant)>,
    hover_keys: Option<Keys>,
    hover_units: Vec<Unit>,
    hover_updated: Option<Instant>,
    hover_actor: Option<usize>,
    /// Units a left-click may select while the champion is dead (its own
    /// think does not run then); hover and orders stay off.
    dead_units: Vec<Unit>,
    frame_markers: (Option<Unit>, Option<Unit>),
    attack_click: Option<(usize, Instant)>,
    frame_click: Option<(usize, Instant)>,
    champion_only: bool,
    clicks: std::collections::VecDeque<ClickFeedback>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct AcquisitionDebug {
    position: (u64, u64),
    aa: u64,
    radius: u64,
    at: Instant,
}
/// The unit hovered last frame (usize::MAX: none), for hover stickiness.
static LAST_HOVER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
pub struct Movement {
    enabled: bool,
    state: Mutex<State>,
    /// Your team as last found, and the scan finding it. Kept across
    /// matches (`reset_session` clears `state`, not this), so a new match
    /// re-checks only these athletes; a save exit forgets it.
    known: Mutex<KnownTeam>,
}
#[derive(Default)]
struct KnownTeam {
    /// (team, name, athletes) from the last complete scan.
    team: Option<(usize, String, std::collections::BTreeSet<usize>)>,
    scan: TeamScan,
}
/// The team record's keys are logged once per game session (a diagnostic).
static TEAM_KEYS_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What `load_own_team` does with a team kept from before this match.
#[derive(Debug, PartialEq)]
enum KeptTeam {
    /// None kept, or another team: scan the save.
    Scan,
    /// Every kept athlete still has your team's contract: use it.
    Keep,
    /// One has left (or could not be read): forget it and scan.
    Left,
}
impl State {
    /// A repeat while right-click is held: the same ground order to the
    /// cursor, routed like a click, with the click marker following the
    /// cursor (League), but no log line or input-delay sample.
    fn repeat_order(&mut self, target: (u64, u64), attack_move: bool, minimap: bool) {
        let (order, route) = if attack_move {
            (Order::AttackMove(target), Vec::new())
        } else {
            match (&self.navigation, self.champion_position) {
                (Some(grid), Some(start)) => {
                    // No traversable route: keep the order already given.
                    let Some(route) = grid.route(start, target) else {
                        return;
                    };
                    let end = route.last().copied().unwrap_or(target);
                    (Order::Move(end), route)
                }
                _ => (Order::Move(target), Vec::new()),
            }
        };
        let end = match order {
            Order::Move(p) | Order::AttackMove(p) => p,
            _ => target,
        };
        self.carry = None;
        self.target = Some(order);
        self.route = route.into();
        self.marker = Some(end);
        self.manual_release = (!attack_move).then(Instant::now);
        self.attack_click = None;
        self.cancel_recall = true;
        self.clicks.clear();
        self.clicks.push_back(ClickFeedback {
            position: end,
            attack: attack_move,
            minimap,
            at: Instant::now(),
        });
    }
    /// A held drag that reaches an enemy attacks it (the author, 2026-10-19,
    /// option b: leaving it walks again); the same enemy is not re-ordered.
    fn repeat_attack(&mut self, id: usize) {
        if self.target == Some(Order::Attack(id)) {
            return;
        }
        self.carry = None;
        self.route.clear();
        self.target = Some(Order::Attack(id));
        self.marker = None;
        self.manual_release = None;
        self.attack_click = Some((id, Instant::now()));
        self.cancel_recall = true;
        self.clicks.clear();
    }
    /// Next point of the walk a direct attack order was laid over, if any.
    fn onward(&mut self, position: (u64, u64)) -> Option<(u64, u64)> {
        let goal = match self.carry? {
            Order::Move(goal) | Order::AttackMove(goal) | Order::AttackClick(goal) => goal,
            Order::Attack(_) => return None,
        };
        let reached = |p: (u64, u64)| {
            position.0.abs_diff(p.0).pow(2) + position.1.abs_diff(p.1).pow(2) <= 4_000_000
        };
        while self.route.front().is_some_and(|p| reached(*p)) {
            self.route.pop_front();
        }
        if let Some(waypoint) = self.route.front().copied() {
            return Some(waypoint);
        }
        if reached(goal) {
            self.carry = None;
            return None;
        }
        Some(goal)
    }
}
impl Movement {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            state: Mutex::default(),
            known: Mutex::default(),
        }
    }
    pub fn reset_session(&self, keys: Keys, logger: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            let lane = s.selection.lane;
            let navigation = s.pending_navigation.take().or_else(|| s.navigation.take());
            *s = State::default();
            s.navigation = navigation;
            s.selection.lane = lane;
            s.previous_choice = keys.selection;
            s.previous_left = keys.left;
            s.previous_right = keys.right || keys.attack_click;
            s.previous_stop = keys.stop;
            s.previous_recall = keys.recall;
            s.previous_attack_move = keys.attack_move;
            logger.write(&format!(
                "MANUAL RESET lane={lane}; ownership, roster, actor and commands cleared"
            ));
        }
    }
    pub fn update(&self, keys: Keys, battlefield: bool, pre_match: bool, logger: &Logger) {
        if !self.enabled {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let choice = if keys.focused { keys.selection } else { None };
        if choice != state.previous_choice {
            if let Some(lane) = choice.filter(|lane| *lane < 5) {
                let accepted = pre_match && state.selection.choose(lane);
                if accepted {
                    crate::settings::set_option("preferred_role", lane as f64);
                }
                state.notice = if accepted {
                    format!(
                        "Selected: your {} | Y lock / Space follow in match",
                        LANES[lane]
                    )
                } else {
                    format!(
                        "Selection locked: your {} remains selected",
                        LANES[state.selection.lane]
                    )
                };
                logger.write(&format!(
                    "MANUAL choice lane={lane} accepted={accepted} notice={:?}",
                    state.notice
                ));
            }
            state.previous_choice = choice;
        }
        if !battlefield {
            state.target = None;
            state.route.clear();
            state.marker = None;
            state.attack_move_armed = false;
            state.pending_recall = None;
            state.hover_units.clear();
            state.hover_updated = None;
            state.hover_actor = None;
        }
        state.updated = Some(Instant::now());
    }
    pub fn notice(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let state = self.state.lock().ok()?;
        Some(
            if state
                .native_action
                .is_some_and(|(a, t)| a == 1 && t.elapsed() <= Duration::from_millis(250))
            {
                "Recalling: native channel active | Right-click / S / Esc cancels".into()
            } else if state.notice.is_empty() {
                "Ctrl+1 top / 2 jungle / 3 mid / 4 bottom / 5 support".into()
            } else {
                state.notice.clone()
            },
        )
    }
    #[cfg(test)]
    fn input(&self, player: usize, position: (u64, u64)) -> Option<InputV1> {
        self.combat_input(
            player,
            position,
            Vec::new(),
            Some(120_000),
            Default::default(),
        )
        .map(|r| r.0)
    }
    /// The native attack hook saw a basic attack of the controlled champion
    /// start: `locks` when it locked him in place, false when it left him
    /// free to move (Gunner). The latest attack decides.
    pub fn observe_attack_kind(&self, key: MatchKey, actor: usize, locks: bool, log: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            let kind = Some(((key, actor), locks));
            if s.attack_kind != kind {
                s.attack_kind = kind;
                log.write(&format!(
                    "ATTACK KIND actor={actor} locks_movement={locks}; while an attack waits for cooldown the champion {}",
                    if locks { "stands" } else { "keeps walking" }
                ));
            }
        }
    }
    pub fn combat_input(
        &self,
        player: usize,
        position: (u64, u64),
        units: impl IntoIterator<Item = Unit>,
        acquisition_range: Option<u64>,
        attack: crate::combat::AttackState,
    ) -> Option<(InputV1, Option<(u64, u64)>)> {
        if !self.enabled {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        if state.selection.selected()?.player != player {
            return None;
        }
        state.units.clear();
        state.units.extend(units);
        state.units_updated = Some(Instant::now());
        state.order_range = acquisition_range;
        state.champion_position = Some(position);
        // Some always replaces the selected champion's AI input. A hold is
        // completed by the fingerprinted native movement-consumer hook.
        // Accepted world orders outlive the foreground input heartbeat.
        // Focus loss stops collecting input; it does not mean a Stop command.
        if state
            .pending_recall
            .take()
            .is_some_and(|t| t.elapsed() <= Duration::from_millis(250))
        {
            return Some((InputV1::return_home(), None));
        }
        // Learned for another champion (swap) or another match: forget it.
        if state.attack_kind.map(|kind| kind.0) != attack.actor {
            state.attack_kind = None;
        }
        let locks = state.attack_kind.map(|kind| kind.1);
        let free = locks == Some(false);
        if matches!(state.target, Some(Order::Attack(id)) if !state.units.iter().any(|u| u.id == id))
        {
            // The target is gone. A champion who was walking and shooting
            // goes on with his walk; anyone else has nothing left to do.
            state.target = state.carry.take().filter(|_| free);
            state.marker = state.target.map(|order| match order {
                Order::Move(goal) | Order::AttackMove(goal) | Order::AttackClick(goal) => goal,
                Order::Attack(_) => position,
            });
            if state.target.is_none() {
                state.route.clear();
            }
        }
        if let Some(target) = state.target {
            if let Order::Move(goal) = target {
                while state.route.front().is_some_and(|p| {
                    position.0.abs_diff(p.0).pow(2) + position.1.abs_diff(p.1).pow(2) <= 4_000_000
                }) {
                    state.route.pop_front();
                }
                if let Some(waypoint) = state.route.front().copied() {
                    return Some((InputV1::move_to(waypoint.0, waypoint.1), None));
                }
                if position.0.abs_diff(goal.0).pow(2) + position.1.abs_diff(goal.1).pow(2)
                    <= 4_000_000
                {
                    state.target = None;
                    state.route.clear();
                    state.marker = None;
                }
            }
            let result = target.resolve_filtered(
                position,
                &state.units,
                state.champion_only,
                acquisition_range,
            );
            if matches!(target, Order::Move(_))
                && result.0 == InputV1::move_to(position.0, position.1)
            {
                state.target = None;
                state.route.clear();
            }
            if let (true, Some(enemy)) = (
                result.0.kind == mod_api_stable::InputKindV1::Attack.code(),
                result.1,
            ) {
                let in_reach = attack
                    .range
                    .map(|range| crate::combat::attack_in_range(position, enemy, range));
                // A walk only continues beside the attack: it ends when the
                // champion must approach his target or must stand to attack.
                if matches!(target, Order::Attack(_))
                    && (in_reach == Some(false) || (in_reach == Some(true) && locks == Some(true)))
                {
                    state.carry = None;
                    state.route.clear();
                }
                // Attack only when it can happen. On cooldown the game would
                // ignore the input and leave the previous movement running.
                if in_reach == Some(false) && !attack.ready {
                    return Some((InputV1::move_to(enemy.0, enemy.1), result.1));
                }
                if in_reach == Some(true) && !attack.ready {
                    let onward = match target {
                        Order::AttackMove(goal) | Order::AttackClick(goal) => Some(goal),
                        _ => state.onward(position),
                    };
                    return Some((
                        crate::combat::attack_wait(position, !free, onward),
                        result.1,
                    ));
                }
            }
            return Some(result);
        }
        Some((InputV1::move_to(position.0, position.1), None))
    }
    /// A manual ground Move or S stop was issued after `since` and is still the
    /// player's latest intent (no later attack, A-click or recall order).
    pub fn manual_release_after(&self, since: Instant) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.manual_release.is_some_and(|at| at > since)
                && s.pending_recall.is_none()
                && !matches!(
                    s.target,
                    Some(Order::Attack(_) | Order::AttackMove(_) | Order::AttackClick(_))
                )
        })
    }
    pub fn observe_position(&self, position: Option<(u64, u64)>) {
        if let Ok(mut s) = self.state.lock() {
            s.champion_position = position;
            if position.is_none() {
                s.target = None;
                s.route.clear();
                s.marker = None;
                s.units.clear();
                s.hover_units.clear();
                s.hover_updated = None;
                s.hover_actor = None;
                s.attack_move_armed = false;
                s.pending_recall = None;
                s.cancel_recall = false;
                s.native_action = None;
                s.attack_range = None;
            }
        }
    }
    /// The units the picker currently uses (selection markers).
    pub fn hover_units(&self) -> Vec<Unit> {
        self.state
            .lock()
            .map(|s| s.hover_units.clone())
            .unwrap_or_default()
    }
    pub fn observe_hover_units(&self, key: MatchKey, player: usize, actor: usize, units: &[Unit]) {
        if !self.enabled {
            return;
        }
        if let Ok(mut s) = self.state.lock() {
            if s.selection.match_key != Some(key)
                || s.selection.selected().is_none_or(|p| p.player != player)
                || s.champion_position.is_none()
            {
                return;
            }
            s.hover_actor = Some(actor);
            s.hover_units.clear();
            s.hover_units.extend_from_slice(units);
            s.hover_updated = Some(Instant::now());
            s.dead_units.clear();
        }
    }
    /// The selected player's visible units while its champion is dead, for
    /// left-click selection only (the author, 2026-10-20: the selected
    /// unit's panel vanished during death).
    pub fn observe_dead_units(&self, key: MatchKey, player: usize, units: &[Unit]) {
        if !self.enabled {
            return;
        }
        if let Ok(mut s) = self.state.lock() {
            if s.selection.match_key != Some(key)
                || s.selection.selected().is_none_or(|p| p.player != player)
                || s.champion_position.is_some()
            {
                return;
            }
            s.dead_units.clear();
            s.dead_units.extend_from_slice(units);
        }
    }
    pub fn camera_target(&self) -> Option<(PlayerIdentity, Option<(u64, u64)>)> {
        let s = self.state.lock().ok()?;
        Some((s.selection.selected()?.clone(), s.champion_position))
    }
    /// Scalar-only anchor for local effects; do not copy champion strings or
    /// expose SDK/native entity pointers to the presentation code.
    pub fn cosmetic_anchor(&self) -> Option<CosmeticAnchor> {
        let s = self.state.lock().ok()?;
        Some(CosmeticAnchor {
            key: s.selection.match_key?,
            player: s.selection.selected()?.player,
            position: s.champion_position,
        })
    }
    /// A copy of the live match's wall grid (pings.rs).
    pub fn navigation(&self) -> Option<crate::map_path::Grid> {
        self.state.lock().ok()?.navigation.clone()
    }
    pub fn set_navigation(&self, grid: Option<crate::map_path::Grid>) {
        if let Ok(mut s) = self.state.lock() {
            // Map callbacks also run for background simulations. Once the live
            // match is bound, pin its geometry and retain accepted waypoints.
            // Stage new geometry for the next session instead.
            if let Some(grid) = grid {
                if s.selection.match_key.is_some() {
                    s.pending_navigation = Some(grid);
                } else {
                    s.navigation = Some(grid);
                }
            }
        }
    }
    pub fn direct_segment(
        &self,
        key: MatchKey,
        actor: usize,
        from: (u64, u64),
        goal: (u64, u64),
        log: &Logger,
    ) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if s.selection.match_key != Some(key) || s.hover_actor != Some(actor) {
            return false;
        }
        let clear = [from.0, from.1, goal.0, goal.1]
            .into_iter()
            .all(|v| v < 960_000)
            && s.navigation.as_ref().is_some_and(|g| g.clear(from, goal));
        if s.steering_trace != Some((goal, clear)) {
            log.write(&format!("MOVEMENT STEERING actor={actor} from={from:?} goal={goal:?} direct={clear}; native speed retained"));
            s.steering_trace = Some((goal, clear));
        }
        clear
    }
    #[allow(clippy::too_many_arguments)]
    pub fn trace_native_move(
        &self,
        actor: usize,
        position: (u64, u64),
        action: usize,
        requested: (u64, u64),
        native_goal: (u64, u64),
        repeated: bool,
        log: &Logger,
    ) {
        if let Ok(mut s) = self.state.lock() {
            if s.trace_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(200))
            {
                return;
            }
            s.trace_count += 1;
            s.trace_at = Some(Instant::now());
            log.write(&format!("MOVEMENT TRACE actor={actor} position={position:?} action={action} order={:?} requested={requested:?} native_goal={native_goal:?} repeated_suppressed={repeated} remaining_waypoints={}",s.target,s.route.len()));
        }
    }
    pub fn attack_move_armed(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.attack_move_armed)
    }
    pub fn cursor_enemy(&self) -> Option<Unit> {
        self.state
            .lock()
            .ok()?
            .frame_markers
            .0
            .filter(|u| !u.friendly)
    }
    pub fn click_feedback(&self) -> Vec<ClickFeedback> {
        let Ok(mut s) = self.state.lock() else {
            return Vec::new();
        };
        s.clicks
            .retain(|c| c.at.elapsed() < Duration::from_millis(250));
        if !s.hover_keys.is_some_and(|k| k.focused) {
            return Vec::new();
        }
        s.clicks.iter().copied().collect()
    }
    pub fn take_command_stamp(&self) -> Option<crate::input_trace::Stamp> {
        self.state.lock().ok()?.command_stamp.take()
    }
    pub fn clear_commands(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.target = None;
            s.route.clear();
            s.marker = None;
            s.attack_move_armed = false;
            s.pending_recall = None;
            s.command_stamp = None;
            s.cancel_recall = false;
        }
    }
    pub fn observe_attack_range(&self, key: MatchKey, range: Option<u64>, log: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            if s.selection.match_key != Some(key) {
                return;
            }
            if s.attack_range.map(|(r, _)| r) != range {
                log.write(&format!(
                    "ATTACK RANGE key={key:?} native_effect_range={range:?}"
                ));
            }
            s.attack_range = range.map(|r| (r, Instant::now()));
            crate::skill_preview::set_attack_range(range);
        }
    }
    pub fn apply_ability_action(&self, action: crate::abilities::ClientAction) {
        if let Ok(mut s) = self.state.lock() {
            if action.disarm_attack_move {
                s.attack_move_armed = false;
            }
            if action.new_cast {
                s.pending_recall = None;
            }
        }
    }
    pub fn take_cancel_recall(&self, player: usize) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if s.selection.selected().is_none_or(|p| p.player != player) {
            return false;
        }
        std::mem::take(&mut s.cancel_recall)
    }
    pub fn observe_action(&self, action: usize, log: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            let before = s.native_action.map(|(a, _)| a);
            if before != Some(action) && (before == Some(1) || action == 1) {
                log.write(&format!("RECALL NATIVE_ACTION {:?}->{action}", before));
            }
            s.native_action = Some((action, Instant::now()));
        }
    }
    // motion: A2
    /// The game reports the controlled athlete recalling (its native action
    /// 1, the state the RECALL NATIVE_ACTION log line follows), recently.
    pub fn recalling(&self) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.native_action.is_some_and(|(action, at)| {
                action == 1 && at.elapsed() <= Duration::from_millis(250)
            })
        })
    }
    pub fn recall_rejected(&self, log: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            s.notice =
                "Recall not started: native return command unavailable; press B again when ready"
                    .into();
        }
        log.write("RECALL REJECTED; one-shot consumed; manual ownership retained");
    }
}
/// What a plain left-click on the battlefield does (UI areas, the minimap,
/// an armed attack-move and an aimed skill have already taken theirs).
#[derive(Debug, PartialEq)]
enum LeftClick {
    /// Select the unit under the cursor for the stats panel; None clears it.
    Select(Option<usize>),
    /// Empty ground while the shop is open: close the shop, keep the
    /// selection (the author, 2026-10-21).
    CloseShop,
}

mod markers;
mod mouse;
mod team;
pub(crate) use markers::ground_rings;
#[cfg(test)]
use mouse::plain_left_click;
#[cfg(test)]
use team::kept_team;

#[cfg(test)]
mod tests;
