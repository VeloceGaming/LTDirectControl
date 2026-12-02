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
fn kept_team(
    kept: Option<usize>,
    team: usize,
    athletes_still_on_team: impl FnOnce() -> bool,
) -> KeptTeam {
    if kept != Some(team) {
        KeptTeam::Scan
    } else if athletes_still_on_team() {
        KeptTeam::Keep
    } else {
        KeptTeam::Left
    }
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
    /// A save exit: the next save may be another career, so the next
    /// management frame scans every athlete again.
    pub fn forget_team(&self) {
        if let Ok(mut known) = self.known.lock() {
            *known = KnownTeam::default();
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
    pub fn load_own_team(&self, ctx: &StableClient<'_>, logger: &Logger) {
        if !self.enabled || ctx.scene_kind() != Some(mod_api_stable::SceneKindV1::InGame) {
            return;
        }
        if self
            .state
            .lock()
            .is_ok_and(|state| state.selection.own_team.is_some())
        {
            self.learn_lineup(ctx, logger);
            return;
        }
        let Some(team) = ctx.player_team_id() else {
            return;
        };
        let Some(name) = ctx.team_name(team).filter(|name| !name.is_empty()) else {
            return;
        };
        // Diagnostic, once per session: does the team record list its
        // roster (a cheaper path for a later build)? Not used for logic.
        if !TEAM_KEYS_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let keys = ctx
                .record_get_json(RecordKindV1::Team, team, "")
                .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
                .map(|value| match value.as_object() {
                    Some(map) => map.keys().cloned().collect::<Vec<_>>().join(","),
                    None => format!("not an object ({} bytes)", value.to_string().len()),
                })
                .unwrap_or_else(|| "unavailable".into());
            logger.write(&format!(
                "MANUAL team record keys team={team}: {}",
                keys.chars().take(300).collect::<String>()
            ));
        }
        let contract = |athlete: usize| -> Option<usize> {
            contract_team(&ctx.record_get_json(RecordKindV1::Athlete, athlete, "contract")?)
        };
        // The game is called with no lock held: take the state out, put it back.
        let Some(mut known) = self.known.lock().ok().map(|mut k| std::mem::take(&mut *k)) else {
            return;
        };
        let kept = known.team.as_ref().map(|(t, _, _)| *t);
        let outcome = kept_team(kept, team, || {
            known
                .team
                .as_ref()
                .is_some_and(|(_, _, athletes)| athletes.iter().all(|a| contract(*a) == Some(team)))
        });
        let athletes = match outcome {
            KeptTeam::Keep => known.team.as_ref().map(|(_, _, a)| a.clone()),
            KeptTeam::Scan | KeptTeam::Left => {
                if outcome == KeptTeam::Left {
                    logger.write(&format!(
                        "MANUAL own_team={team}: a kept athlete left, or their contract could not be read; scanning the save again"
                    ));
                }
                known.team = None;
                // At most SCAN_CHUNK contracts this frame; None until done.
                // An empty result (the management data not ready) scans again.
                let ids = ctx.athlete_ids();
                known
                    .scan
                    .step(team, &ids, contract)
                    .filter(|found| !found.is_empty())
            }
        };
        if let Some(athletes) = &athletes {
            known.team = Some((team, name.clone(), athletes.clone()));
        }
        let restarted = outcome == KeptTeam::Keep;
        if let Ok(mut slot) = self.known.lock() {
            *slot = known;
        }
        let Some(athletes) = athletes else {
            return;
        };
        if let Ok(mut state) = self.state.lock() {
            if state.selection.resolve_owner(team, name, athletes) {
                logger.write(&format!(
                    "MANUAL own_team={team} name={:?} athletes={:?}{}",
                    state.selection.team_name,
                    state.selection.athletes,
                    if restarted {
                        " (kept from the last match; their contracts re-checked)"
                    } else {
                        ""
                    }
                ));
            }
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
    pub fn begin_match(&self, key: MatchKey, logger: &Logger) {
        if !self.enabled {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            if state.selection.match_key.is_none() && crate::settings::GLOBAL.get().is_some() {
                state.selection.lane = crate::settings::option("preferred_role") as usize;
            }
            if state.selection.begin(key) {
                if let Some(grid) = state.pending_navigation.take() {
                    state.navigation = Some(grid);
                }
                state.target = None;
                state.route.clear();
                state.marker = None;
                state.champion_position = None;
                state.updated = None;
                state.units.clear();
                state.units_updated = None;
                state.hover_units.clear();
                state.dead_units.clear();
                state.hover_updated = None;
                state.hover_actor = None;
                state.attack_move_armed = false;
                state.pending_recall = None;
                state.cancel_recall = false;
                state.native_action = None;
                state.attack_range = None;
                state.acquisition_debug = None;
                state.notice = "Selection locked for this match".into();
                logger.write(&format!(
                    "MANUAL locked own_lane={} key={key:?}",
                    state.selection.lane
                ));
            }
        }
    }
    pub fn register_player(&self, key: MatchKey, player: PlayerIdentity, logger: &Logger) {
        if !self.enabled {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            let before = state.selection.selected().map(|player| player.player);
            state.selection.register(key, player);
            if let Some(selected) = state
                .selection
                .selected()
                .filter(|player| Some(player.player) != before)
            {
                logger.write(&format!(
                    "MANUAL bound player={} athlete={} side={} lane={} champion={:?}",
                    selected.player,
                    selected.athlete,
                    selected.side,
                    selected.lane,
                    selected.champion
                ));
            }
        }
    }
    pub fn selected(&self) -> Option<usize> {
        if !self.enabled {
            return None;
        }
        self.state
            .lock()
            .ok()?
            .selection
            .selected()
            .map(|player| player.player)
    }
    pub fn own_players(&self) -> Vec<PlayerIdentity> {
        self.state
            .lock()
            .map_or(Vec::new(), |s| s.selection.own_players())
    }
    pub fn choose_prepared(&self, key: MatchKey, lane: usize, keys: Keys, logger: &Logger) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if !s.selection.choose_prepared(key, lane) {
            return false;
        }
        // The first "MANUAL bound" names the default lane; this is the
        // champion the player went on to choose.
        if let Some(selected) = s.selection.selected() {
            logger.write(&format!(
                "MANUAL rebound player={} athlete={} side={} lane={} champion={:?}",
                selected.player, selected.athlete, selected.side, selected.lane, selected.champion
            ));
        }
        s.target = None;
        s.route.clear();
        s.marker = None;
        s.champion_position = None;
        s.units.clear();
        s.units_updated = None;
        s.hover_units.clear();
        s.dead_units.clear();
        s.hover_updated = None;
        s.hover_actor = None;
        s.attack_move_armed = false;
        s.pending_recall = None;
        s.cancel_recall = false;
        s.native_action = None;
        s.attack_range = None;
        crate::skill_preview::set_attack_range(None);
        s.acquisition_debug = None;
        s.hover_keys = None;
        s.frame_markers = (None, None);
        s.attack_click = None;
        s.frame_click = None;
        s.notice.clear();
        s.previous_left = keys.left;
        s.previous_right = keys.right || keys.attack_click;
        s.previous_recall = keys.recall;
        s.previous_attack_move = keys.attack_move;
        logger.write(&format!(
            "MANUAL PREPARED_SELECTION key={key:?} lane={lane} player={:?}",
            s.selection.selected().map(|p| p.player)
        ));
        true
    }
    pub fn describe(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let state = self.state.lock().ok()?;
        let lane = LANES[state.selection.lane];
        let owner = if state.selection.team_name.is_empty() {
            "your team"
        } else {
            &state.selection.team_name
        };
        Some(if state.selection.match_key.is_none() {
            format!("{owner}: {lane} selected | Ctrl+1..5 before match")
        } else if let Some(player) = state.selection.selected() {
            let side = if player.side == 0 { "BLUE" } else { "RED" };
            format!(
                "Your {lane}: {} ({side}) | Right-click move/attack | A attack-move | Q/W/R | Shift aim | B recall | S stop",
                player.champion,
            )
        } else {
            format!("Your {lane}: waiting for own-team identity")
        })
    }
    pub fn hud_identity(&self) -> Option<(MatchKey, usize)> {
        let state = self.state.lock().ok()?;
        Some((
            state.selection.match_key?,
            state.selection.selected()?.player,
        ))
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
    fn acquisition_debug_snapshot(&self, paused: bool) -> Option<AcquisitionDebug> {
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
    fn range_preview(&self) -> Option<((u64, u64), u64)> {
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
    fn target_markers(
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
    #[cfg(test)]
    pub fn update_mouse(
        &self,
        keys: Keys,
        active: bool,
        camera: &crate::camera::CameraControl,
        log: &Logger,
    ) {
        self.update_mouse_with_cast(keys, active, camera, log, false, false);
    }
    pub fn update_mouse_with_cast(
        &self,
        keys: Keys,
        active: bool,
        camera: &crate::camera::CameraControl,
        log: &Logger,
        left_reserved: bool,
        paused: bool,
    ) {
        let Ok(mut s) = self.state.lock() else { return };
        s.hover_keys = active.then_some(keys);
        s.champion_only = keys.champion_only;
        let focus_returned = keys.focused && !s.mouse_focused;
        let right_down = keys.right || keys.attack_click;
        // A press the poll missed is a click too (`mouse_presses`).
        let presses = keys.presses;
        let click = (right_down && !s.previous_right || presses.right) && !focus_returned;
        let held = right_down && s.previous_right && !focus_returned;
        if !held {
            s.right_hold = None;
        }
        let stop = keys.stop && !s.previous_stop && !focus_returned;
        let left_click =
            (keys.left && !s.previous_left || presses.left) && !focus_returned && !left_reserved;
        let arm = keys.attack_move && !s.previous_attack_move && !focus_returned;
        let recall = keys.recall && !s.previous_recall && !focus_returned;
        s.mouse_focused = keys.focused;
        s.previous_right = keys.right || keys.attack_click;
        s.previous_stop = keys.stop;
        s.previous_left = keys.left;
        s.previous_attack_move = keys.attack_move;
        s.previous_recall = keys.recall;
        let keys = presses.applied(keys);
        if !active || !keys.focused || keys.emote_capture || stop || keys.escape || recall {
            s.right_hold = None;
        }
        if !active {
            s.clicks.clear();
            s.target = None;
            s.route.clear();
            s.marker = None;
            s.attack_move_armed = false;
            s.pending_recall = None;
            s.command_stamp = None;
            s.cancel_recall = false;
            s.manual_release = None;
            // During a pause the units stand still: keep the last list, so a
            // plain left-click can still tell a unit from empty ground (the
            // author, 2026-10-21: selecting and closing the shop work in every
            // pause, including the shop's own).
            if paused {
                if left_click && keys.focused && !keys.emote_capture {
                    plain_click(&s, camera, keys);
                }
            } else {
                s.hover_units.clear();
                s.hover_updated = None;
                s.hover_actor = None;
            }
            return;
        }
        if !keys.focused {
            s.attack_move_armed = false;
            s.pending_recall = None;
            return;
        }
        if keys.emote_capture {
            return;
        }
        if stop || keys.escape {
            s.target = None;
            s.route.clear();
            s.marker = None;
            s.attack_move_armed = false;
            s.pending_recall = None;
            if stop || keys.escape {
                s.cancel_recall = true;
            }
            if stop {
                s.manual_release = Some(Instant::now());
                s.command_stamp = Some(crate::input_trace::Stamp::new("S"));
                log.write("MANUAL STOP S; cancel selected champion movement");
            }
        } else {
            if recall && !click && !arm {
                s.target = None;
                s.route.clear();
                s.marker = None;
                s.attack_move_armed = false;
                s.cancel_recall = false;
                s.manual_release = None;
                s.pending_recall = Some(Instant::now());
                s.command_stamp = Some(crate::input_trace::Stamp::new("B"));
                log.write(
                    "RECALL PRESS B; previous order cleared; one native return request queued",
                );
                return;
            }
            if arm {
                s.attack_move_armed = true;
                s.pending_recall = None;
                s.cancel_recall = true;
                log.write("MANUAL ATTACK_MOVE armed; left-click to choose destination");
            }
            // Like League: a plain left-click selects the unit under the
            // cursor for the stats frame; empty ground clears it. UI areas,
            // the minimap and an armed attack-move keep the click. With the
            // shop open, empty ground closes the shop instead and the
            // selection stays (the author, 2026-10-21).
            if left_click && !s.attack_move_armed {
                plain_click(&s, camera, keys);
            }
            let attack_click = s.attack_move_armed && left_click;
            let attack_move = attack_click || (click && keys.attack_click);
            // Holding right-click repeats a ground order to the cursor; it
            // never turns into an attack on a unit the cursor passes over.
            let repeat = !click
                && !attack_move
                && s.right_hold
                    .is_some_and(|(_, at)| at.elapsed() >= HOLD_REPEAT);
            if repeat {
                let (held_attack_move, _) = s.right_hold.expect("checked above");
                s.right_hold = Some((held_attack_move, Instant::now()));
                let frame = camera.frame();
                let minimap_target =
                    frame.and_then(|f| keys.cursor.and_then(|p| f.unproject_minimap(p)));
                let target = minimap_target.or_else(|| {
                    keys.cursor
                        .filter(|p| !camera.command_blocked(*p))
                        .and_then(|p| frame.and_then(|f| f.unproject_order(p)))
                });
                // An enemy under the cursor of a held move is attacked, as a
                // click on it would be; attack-move picks its own targets.
                let hit = (!held_attack_move && minimap_target.is_none() && target.is_some())
                    .then(|| {
                        s.units_updated
                            .filter(|t| t.elapsed() <= Duration::from_millis(250))
                            .and_then(|_| {
                                crate::combat::clicked_unit(
                                    frame?,
                                    keys.cursor?,
                                    &s.units,
                                    keys.champion_only,
                                )
                            })
                    })
                    .flatten();
                if let Some(id) = hit {
                    s.repeat_attack(id);
                } else if let Some(target) = target {
                    s.repeat_order(target, held_attack_move, minimap_target.is_some());
                }
                return;
            }
            if !click && !attack_move {
                return;
            }
            if click {
                s.attack_move_armed = false;
                s.pending_recall = None;
            }
            let frame = camera.frame();
            let minimap_target =
                frame.and_then(|f| keys.cursor.and_then(|p| f.unproject_minimap(p)));
            let target = minimap_target.or_else(|| {
                keys.cursor
                    .filter(|p| !camera.command_blocked(*p))
                    .and_then(|p| frame.and_then(|f| f.unproject_order(p)))
            });
            if let Some(target) = target {
                let hit = minimap_target
                    .is_none()
                    .then(|| {
                        s.units_updated
                            .filter(|t| t.elapsed() <= Duration::from_millis(250))
                            .and_then(|_| {
                                crate::combat::clicked_unit(
                                    frame?,
                                    keys.cursor?,
                                    &s.units,
                                    keys.champion_only,
                                )
                            })
                    })
                    .flatten();
                let order = if let Some(id) = hit.filter(|_| !keys.attack_click) {
                    Order::Attack(id)
                } else if attack_click {
                    Order::AttackClick(target)
                } else if attack_move {
                    Order::AttackMove(target)
                } else {
                    Order::Move(target)
                };
                // A unit click already has sprite feedback. Use the same body
                // picker at click time, including allies, rather than the next
                // frame's hover (which may have moved away by then).
                let clicked_body = hit.is_some()
                    || (minimap_target.is_none()
                        && s.hover_updated
                            .is_some_and(|t| t.elapsed() <= Duration::from_millis(250))
                        && frame.zip(keys.cursor).is_some_and(|(f, cursor)| {
                            crate::combat::clicked_units(
                                f,
                                cursor,
                                &s.hover_units,
                                keys.champion_only,
                            )
                            .into_iter()
                            .any(|id| Some(id) != s.hover_actor)
                        }));
                // A direct attack is laid over the walk in progress; whether
                // the walk continues beside it is decided each tick.
                let carried = match (order, s.target) {
                    (
                        Order::Attack(_),
                        Some(Order::Move(_) | Order::AttackMove(_) | Order::AttackClick(_)),
                    ) => s.target,
                    (Order::Attack(_), Some(Order::Attack(_))) => s.carry,
                    _ => None,
                }
                .map(|walk| (walk, std::mem::take(&mut s.route)));
                s.carry = None;
                s.target = Some(order);
                s.attack_click = match order {
                    Order::Attack(id) => Some((id, Instant::now())),
                    _ => None,
                };
                let label = if attack_move {
                    "A-click"
                } else {
                    "right-click"
                };
                s.command_stamp = Some(crate::input_trace::Stamp::press(label, &presses));
                s.route.clear();
                if matches!(order, Order::Move(_)) {
                    if let (Some(grid), Some(start)) = (&s.navigation, s.champion_position) {
                        if let Some(route) = grid.route(start, target) {
                            if let Some(end) = route.last().copied() {
                                s.target = Some(Order::Move(end));
                            }
                            s.route = route.into();
                        } else {
                            s.target = None;
                            s.route.clear();
                            log.write("MANUAL MOVE no traversable map route; command ignored");
                        }
                    }
                }
                if let Some((walk, route)) = carried {
                    s.carry = Some(walk);
                    s.route = route;
                }
                s.cancel_recall = true;
                s.attack_move_armed = false;
                s.right_hold = match order {
                    Order::Move(_) if click => Some((false, Instant::now())),
                    Order::AttackMove(_) if click => Some((true, Instant::now())),
                    _ => None,
                };
                s.manual_release = matches!(s.target, Some(Order::Move(_))).then(Instant::now);
                s.marker = s.target.map(|order| match order {
                    Order::Move(p) => p,
                    _ => target,
                });
                s.clicks.clear();
                if let Some(position) = s.marker.filter(|_| !clicked_body) {
                    s.clicks.push_back(ClickFeedback {
                        position,
                        attack: !matches!(order, Order::Move(_)),
                        minimap: minimap_target.is_some(),
                        at: Instant::now(),
                    });
                }
                log.write(&format!(
                    "MANUAL CLICK player={:?} order={order:?} champion_only={} cursor={:?} target={target:?} camera={frame:?}",
                    s.selection.selected().map(|p| p.player),
                    keys.champion_only,
                    keys.cursor
                ));
            } else {
                log.write(&format!(
                    "MANUAL CLICK ignored cursor={:?}; UI/minimap/off-map or camera unavailable",
                    keys.cursor
                ));
            }
        }
    }
}
/// Whether Unit highlight (`hover_outline`: 0 Off, 1 Outline, 2 Ground
/// ring) draws ground rings: chosen, or standing in for an outline that is
/// not installed because another mod holds the unit renderer.
pub fn ground_rings(choice: f64, outline_installed: bool) -> bool {
    choice == 2. || (choice == 1. && !outline_installed)
}
/// A ground marker under `unit`: an ellipse at its feet, `extra` px
/// outside the highlight radii (corner brackets for towers), drawn outside
/// the HUD and the minimap.
fn draw_marker(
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
/// A plain left-click at the cursor, running or paused: outside UI areas
/// and the minimap, it selects the unit there or, on empty ground, clears
/// the selection or closes an open shop.
fn plain_click(s: &State, camera: &crate::camera::CameraControl, keys: Keys) {
    let (Some(frame), Some(p)) = (camera.frame(), keys.cursor) else {
        return;
    };
    if camera.command_blocked(p) || frame.minimap.contains(p) {
        return;
    }
    let units = if s.champion_position.is_some() {
        &s.hover_units
    } else {
        &s.dead_units
    };
    let id = crate::combat::clicked_units(frame, p, units, false)
        .first()
        .copied();
    let shop_open = crate::ui_state::SHOP_OPEN.load(std::sync::atomic::Ordering::Relaxed);
    match plain_left_click(id, shop_open) {
        LeftClick::Select(id) => crate::stats_panel::select(id),
        LeftClick::CloseShop => {
            crate::ui_state::SHOP_CLOSE.store(true, std::sync::atomic::Ordering::Relaxed)
        }
    }
}
fn plain_left_click(unit: Option<usize>, shop_open: bool) -> LeftClick {
    match unit {
        None if shop_open => LeftClick::CloseShop,
        unit => LeftClick::Select(unit),
    }
}
#[cfg(test)]
mod tests;
