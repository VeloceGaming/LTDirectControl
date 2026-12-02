//! What a ping means (1.7.1-dev17; "here" versus "that" since
//! 1.7.1-dev15): the author's spec section 10.2. Pure functions.
//!
//! The wheel speaks about *here*, the place at the press point: a pit
//! while its monster is alive, the own base, a lane, or the ground (with
//! the nearest enemy champion within [`NEAR_ENEMY`], if any). Its eight
//! slots never change: the four main slots (right, down, left, up) are
//! personal, the four sub slots between them the team's calls (1.7.2-dev7,
//! League's layout; until dev6 the right half was personal, the left the
//! team's, superseded 2026-11-05).
//!
//! | Slot | Order |
//! | --- | --- |
//! | Assist me (main, down) | the fight call on the enemy champion nearest the **player** within `NEAR_ENEMY`, to everyone; none: a mark at the player |
//! | On my way (main, right) | hold the wave: a driven window on every laner of the point's lane (`ping_orders::Drive::Hold`; bottom's two since 1.7.11-dev5, before only the one nearest the point) |
//! | Enemy missing (main, left) | the fog ping's vision write to everyone, and a regroup window on every other lane's laners ([`Team::others`]) |
//! | Retreat (main, up) | a retreat window on the allies within [`RETREAT_NEAR`] of the point |
//! | Take here (sub, up-right) | pit: the team strategy's take (1.7.2-dev10, `plan_call`) and the walk; lane: Nexus(lane); base: push its nearest lane; ground: the fight call on a near enemy, else a mark |
//! | Defend here (sub, down-left) | pit: Setup with battle; lane: DefenseLine(lane); base: Defense; ground: a mark |
//! | Poke (sub, up-left) | the team strategy's window (`plan_call`): `object_battle` and `tower_press` Poking |
//! | All-in (sub, down-right) | the team strategy's window: `object_battle` Initiating, `object_buildup` Gather |
//!
//! Lane orders go to that lane's laners, or everyone when it is the
//! controlled athlete's own lane ([`Team::crew`]); pit orders to everyone.
//! "The point's lane" is the lane there, else the nearest lane.
//!
//! The armed click speaks about *that*, the unit under the cursor at the
//! click ([`Clicked`]); with none it is Take here's reading of the ground.
//!
//! | Click on | Order |
//! | --- | --- |
//! | an enemy champion the team sees | the fight call |
//! | an enemy the team cannot see | the fog ping at the click point (the vision write) |
//! | a pit monster, alive | take, as Take here at that pit |
//! | a tower | push its lane: Nexus to its laner |
//! | an ally | nothing yet (reserved) |
//! | anything else or nothing | Take here at the click point |
//!
//! A choice nobody can hear, or that this game version cannot send, marks
//! the place: nothing greys and nothing is lost.
//!
//! Superseded 2026-11-04 (dev17): dev15 and dev16's four slots (go,
//! defend, missing, careful), go's and defend's variants (with a fight,
//! everyone), careful's stop call, I'm coming's hide-lane call and the fog
//! ping's Mia call (inert in the viewed match's AI kind).
use super::places::{self, Pit};
use crate::native_adapter::ping_orders::{Drive, Objective, Send};
use crate::native_adapter::PingReach;

/// World units.
pub type Point = (u64, u64);

/// An enemy champion within this many map units of a ground point (or of
/// the player, for Assist me) gets the fight call (the author's spec,
/// "about 300").
pub const NEAR_ENEMY: f32 = 300.;
/// Retreat reaches the allies within this many map units of the point:
/// the radius the game uses for "an enemy near the tower"
/// (docs/investigation-team-ai.md section 15), the same as `NEAR_ENEMY`.
pub const RETREAT_NEAR: f32 = 300.;

/// The wheel's eight slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    AssistMe,
    OnMyWay,
    EnemyMissing,
    Retreat,
    TakeHere,
    DefendHere,
    Poke,
    AllIn,
}
impl Slot {
    /// By the gesture's direction (`gesture::slot_at_degrees`: 45° each,
    /// clockwise on screen from right): right, down-right, down, down-left,
    /// left, up-left, up, up-right. The even ones are the main (personal)
    /// slots, the odd ones the sub (team) slots.
    pub const RING: [Slot; 8] = [
        Slot::OnMyWay,
        Slot::AllIn,
        Slot::AssistMe,
        Slot::DefendHere,
        Slot::EnemyMissing,
        Slot::Poke,
        Slot::Retreat,
        Slot::TakeHere,
    ];
    pub fn at(n: usize) -> Option<Slot> {
        Self::RING.get(n).copied()
    }
    /// Its name, the tooltip's words.
    pub fn word(self) -> &'static str {
        match self {
            Slot::AssistMe => crate::lang::tr("Assist me"),
            Slot::OnMyWay => crate::lang::tr("On my way"),
            Slot::EnemyMissing => crate::lang::tr("Enemy missing"),
            Slot::Retreat => crate::lang::tr("Retreat"),
            Slot::TakeHere => crate::lang::tr("Take here"),
            Slot::DefendHere => crate::lang::tr("Defend here"),
            Slot::Poke => crate::lang::tr("Poke"),
            Slot::AllIn => crate::lang::tr("All-in"),
        }
    }
    /// Its glyph on the wheel.
    pub fn glyph(self) -> Glyph {
        match self {
            Slot::AssistMe => Glyph::Assist,
            Slot::OnMyWay => Glyph::Coming,
            Slot::EnemyMissing => Glyph::Missing,
            Slot::Retreat => Glyph::Leave,
            Slot::TakeHere => Glyph::Take,
            Slot::DefendHere => Glyph::Defend,
            Slot::Poke => Glyph::Poke,
            Slot::AllIn => Glyph::AllIn,
        }
    }
    pub fn log_name(self) -> &'static str {
        match self {
            Slot::AssistMe => "assist_me",
            Slot::OnMyWay => "on_my_way",
            Slot::EnemyMissing => "enemy_missing",
            Slot::Retreat => "retreat",
            Slot::TakeHere => "take_here",
            Slot::DefendHere => "defend_here",
            Slot::Poke => "poke",
            Slot::AllIn => "all_in",
        }
    }
    /// The place word the tooltip adds (`Take here · Serpen`), where the
    /// slot reads the place.
    pub fn place_word(self, place: Place) -> Option<&'static str> {
        match self {
            Slot::TakeHere | Slot::DefendHere => match place {
                Place::Pit(p) if p.tag == Objective::SERPEN => Some(crate::lang::tr("Serpen")),
                Place::Pit(_) => Some(crate::lang::tr("Morgard")),
                Place::Lane { lane, .. } => Some(lane_word(lane)),
                Place::Base(_) => Some(crate::lang::tr("base")),
                Place::Ground { .. } => None,
            },
            Slot::OnMyWay | Slot::EnemyMissing => Some(lane_word(place.lane())),
            _ => None,
        }
    }
}
/// A lane's word in the tooltip (its own keys: "Top", "Mid" and "Bottom"
/// name roles elsewhere, and some languages word them so).
pub fn lane_word(lane: u8) -> &'static str {
    match lane {
        0 => crate::lang::tr("Top lane"),
        1 => crate::lang::tr("Mid lane"),
        _ => crate::lang::tr("Bottom lane"),
    }
}

/// The pixel glyphs (design/pings/glyphs-pixel.svg and glyphs-pixel-extra.svg,
/// matched by their labels; pictures: `tools/generate_ping_assets.py`,
/// `wheel_draw::stem`). The fight call's focus has no glyph of its own: it
/// shows the crossed swords, contest's. "All in" is the extra sheet's green
/// banner (label `all in (banner)`; 1.7.2-dev6, until then the swords).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Go,
    Defend,
    Missing,
    Take,
    Contest,
    Leave,
    Push,
    Coming,
    Accepted,
    Busy,
    Declined,
    Assist,
    Poke,
    AllIn,
}
impl Glyph {
    /// The glyph's one colour (0xRRGGBBAA), the answer stack's top line
    /// (the generator's record keeps the same values; a test compares).
    pub fn color(self) -> u32 {
        match self {
            Glyph::Go | Glyph::Coming | Glyph::Accepted | Glyph::AllIn => 0x5bd16eff,
            Glyph::Defend => 0x4fa3e6ff,
            Glyph::Missing | Glyph::Busy => 0xfdee00ff,
            Glyph::Leave | Glyph::Declined => 0xff4d5eff,
            Glyph::Take => 0xb77cffff,
            Glyph::Contest | Glyph::Poke => 0xff9640ff,
            Glyph::Push => 0xff7ac8ff,
            Glyph::Assist => 0x46d6d0ff,
        }
    }
}

/// An enemy champion: his entity id and, once known, his player index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enemy {
    pub entity: usize,
    pub index: Option<u8>,
}
/// Where the wheel's press was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Pit(Pit),
    Base(Point),
    /// A lane, with the nearest enemy the team sees.
    Lane {
        lane: u8,
        at: Point,
        enemy: Option<Enemy>,
    },
    /// Plain ground, with the nearest enemy champion within
    /// [`NEAR_ENEMY`].
    Ground {
        at: Point,
        enemy: Option<Enemy>,
    },
}
impl Place {
    pub fn at(self) -> Point {
        match self {
            Place::Pit(p) => p.at,
            Place::Base(at) | Place::Lane { at, .. } | Place::Ground { at, .. } => at,
        }
    }
    /// The point's lane: the lane there, else the nearest lane.
    pub fn lane(self) -> u8 {
        match self {
            Place::Lane { lane, .. } => lane,
            other => places::nearest_lane(other.at()),
        }
    }
    pub fn text(self) -> String {
        match self {
            Place::Pit(p) => format!(
                "pit={} at={},{}",
                if p.tag == 0 { "Morgard" } else { "Serpen" },
                p.at.0,
                p.at.1
            ),
            Place::Base(at) => format!("base at={},{}", at.0, at.1),
            Place::Lane { lane, at, .. } => format!("lane={lane} at={},{}", at.0, at.1),
            Place::Ground { at, enemy } => format!(
                "ground at={},{} enemy={}",
                at.0,
                at.1,
                enemy.map_or("none".to_owned(), |e| e.entity.to_string())
            ),
        }
    }
}
/// What the armed click landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clicked {
    Enemy(Enemy),
    /// A live pit's monster (its entity) and its pit.
    Monster(usize, Pit),
    /// A tower (its entity) and the lane it stands on.
    Tower(usize, u8),
    Ally(usize),
    /// A unit the team cannot see (honest mechanics: no knowledge the team
    /// lacks): the fog ping at the point, with the lane there if any.
    Fog(Point, Option<u8>),
    /// Nothing, or a unit without a ping of its own: the ground there.
    Ground(Place),
}
impl Clicked {
    pub fn text(self) -> String {
        match self {
            Clicked::Enemy(e) => format!(
                "enemy={} index={}",
                e.entity,
                e.index.map_or("?".to_owned(), |i| i.to_string())
            ),
            Clicked::Monster(id, p) => format!(
                "monster={id} pit={}",
                if p.tag == 0 { "Morgard" } else { "Serpen" }
            ),
            Clicked::Tower(id, lane) => format!("tower={id} lane={lane}"),
            Clicked::Ally(id) => format!("ally={id}"),
            Clicked::Fog(at, lane) => format!(
                "fog at={},{} lane={}",
                at.0,
                at.1,
                lane.map_or("none".to_owned(), |l| l.to_string())
            ),
            Clicked::Ground(place) => place.text(),
        }
    }
}

/// Who can hear: the controlled athlete's team by brain index (roster slot
/// 0 top, 1 jungle, 2 mid, 3 and 4 bottom).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Team {
    /// The controlled athlete's own index (never a recipient).
    pub me: Option<u8>,
    /// Each teammate's champion position (the controlled athlete's too),
    /// while he lives and is known.
    pub pos: [Option<Point>; 5],
    pub reach: PingReach,
}
pub type Mask = [bool; 5];
fn gap(a: Point, b: Point) -> f32 {
    (a.0 as f32 - b.0 as f32).hypot(a.1 as f32 - b.1 as f32) / 1000.
}
impl Team {
    fn hears(&self, i: usize) -> bool {
        self.pos[i].is_some() && self.me != Some(i as u8)
    }
    /// Every teammate who can hear.
    fn everyone(&self) -> Mask {
        std::array::from_fn(|i| self.hears(i))
    }
    /// The controlled athlete's position.
    pub fn me_at(&self) -> Option<Point> {
        self.pos[usize::from(self.me?).min(4)]
    }
    /// The controlled athlete is that lane's laner.
    fn mine(&self, lane: u8) -> bool {
        self.me
            .and_then(crate::native_adapter::ping_orders::own_lane)
            == Some(lane)
    }
    /// Who a lane order goes to (1.7.1-dev16): that lane's laners, or
    /// everyone when the lane is the controlled athlete's own.
    fn crew(&self, lane: u8) -> Mask {
        if self.mine(lane) {
            self.everyone()
        } else {
            self.laners(lane)
        }
    }
    /// That lane's laners (bottom has two), never the jungler.
    fn laners(&self, lane: u8) -> Mask {
        std::array::from_fn(|i| {
            self.hears(i) && crate::native_adapter::ping_orders::own_lane(i as u8) == Some(lane)
        })
    }
    /// Every laner but `lane`'s (1.7.1-dev18, spec section 11.4): roster
    /// slots 0, 2, 3, 4 off that lane, never the jungler or the player.
    /// Superseded 2026-11-04: dev17's neighbouring lanes only (mid's were
    /// top and bottom, a side lane's mid), which left a side lane's ping
    /// unheard on the other side lane.
    fn others(&self, lane: u8) -> Mask {
        std::array::from_fn(|i| {
            self.hears(i)
                && crate::native_adapter::ping_orders::own_lane(i as u8).is_some_and(|l| l != lane)
        })
    }
    /// The allies within `RETREAT_NEAR` of `at`.
    fn near(&self, at: Point) -> Mask {
        std::array::from_fn(|i| {
            self.hears(i) && self.pos[i].is_some_and(|p| gap(p, at) <= RETREAT_NEAR)
        })
    }
}

/// A team strategy window (`plan_call`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanCall {
    Poke,
    AllIn,
    /// Take here at Serpen's pit, the click on Serpen (1.7.2-dev10, the
    /// author's choice "A"): `early_serpen` Must (and since dev11
    /// `early_serpen_top` Must), `object_buildup` Gather,
    /// `object_finish` KillPriority, so the game's own team play takes it.
    /// Superseded 2026-11-05: `KillFirst`, `object_finish` alone (1.7.1-dev18,
    /// spec section 11.5), with the objective planted natively.
    TakeSerpen,
    /// The same at Morgard's pit: `morgard_use` Gather instead of
    /// `early_serpen`.
    TakeMorgard,
    /// Defend here at Serpen's pit (1.7.3-dev1): `early_serpen` and
    /// `early_serpen_top` Must, `object_buildup` Gather, `object_finish`
    /// BattlePriority, with the walk, like a take. Superseded 2026-11-05:
    /// `FightFirst`, `object_finish` BattlePriority alone, with the
    /// objective (Setup with battle) planted natively.
    DefendSerpen,
    /// The same at Morgard's pit: `morgard_use` Gather instead of the two
    /// Serpen fields, as for a take.
    DefendMorgard,
    /// With a Take at Serpen's pit made the team's own call (1.7.3-dev7):
    /// `early_serpen` and `early_serpen_top` Must, nothing else. Before the
    /// first Serpen a team strategy of Giveup is the direct hunt's refusal
    /// 2 (read from the code; seen in the author's dev6 log: every Serpen
    /// ping refused with 2).
    SerpenEarly,
}
impl PlanCall {
    /// The pit a Take names (Serpen 0, Morgard 1); None for the others.
    pub fn take_pit(self) -> Option<u8> {
        match self {
            PlanCall::TakeSerpen => Some(0),
            PlanCall::TakeMorgard => Some(1),
            _ => None,
        }
    }
    /// The pit a Take or a Defend names (Serpen 0, Morgard 1).
    pub fn pit(self) -> Option<u8> {
        match self {
            PlanCall::TakeSerpen | PlanCall::DefendSerpen => Some(0),
            PlanCall::TakeMorgard | PlanCall::DefendMorgard => Some(1),
            _ => None,
        }
    }
    /// Its name in the log.
    pub fn text(self) -> &'static str {
        match self {
            PlanCall::Poke => "poke",
            PlanCall::AllIn => "all_in",
            PlanCall::TakeSerpen => "take_serpen",
            PlanCall::TakeMorgard => "take_morgard",
            PlanCall::DefendSerpen => "defend_serpen",
            PlanCall::DefendMorgard => "defend_morgard",
            PlanCall::SerpenEarly => "serpen_early",
        }
    }
}
/// The finishing rule a pit order also sets (spec section 11.5): Take
/// (Setup without battle) kills first, Defend (with battle) fights first;
/// None for any other order, or where this version sends no team plan
/// (0.6.5: `reach.calls` off, as for Poke and All-in). The fight plan's
/// "objective priority" exit reads `object_finish`
/// (docs/investigation-team-ai.md section 17, exit 4).
pub fn finish(order: Order, reach: PingReach) -> Option<PlanCall> {
    let Order::Send(Send::Objective(o), _) = order else {
        return None;
    };
    let battle = o.pit_battle().filter(|_| reach.calls)?;
    let serpen = o.tag() == Objective::SERPEN;
    Some(if battle && serpen {
        PlanCall::DefendSerpen
    } else if battle {
        PlanCall::DefendMorgard
    } else if serpen {
        PlanCall::TakeSerpen
    } else {
        PlanCall::TakeMorgard
    })
}

/// What a choice does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The fight call on an enemy champion (entity id), to every teammate.
    Fight(usize),
    Send(Send, Mask),
    /// A driven window (`ping_orders::Drive`) on these teammates.
    Drive(Drive, Mask),
    /// Enemy missing: the fog ping's vision write naming this enemy (None:
    /// the worker picks) to `fog`, and the regroup window on `regroup`.
    Missing {
        enemy: Option<u8>,
        fog: Mask,
        regroup: Mask,
    },
    /// The armed click's fog ping: the vision write only.
    Fog(Option<u8>, Mask),
    /// A team strategy window; the mask says whose rows the stack shows.
    Plan(PlanCall, Mask),
    /// Only the mark at the place.
    Mark,
}
/// A choice: its order and the glyph the pin and the stack show (the
/// order's, so the player sees how "here" was understood).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub glyph: Glyph,
    pub order: Order,
}

/// The lane's enemy laner by roster slot (lane 0 slot 0, 1 slot 2, 2 slot
/// 3), for a fog ping on a lane.
fn enemy_laner(lane: u8) -> u8 {
    match lane {
        0 => 0,
        1 => 2,
        _ => 3,
    }
}

/// A choice that sends, when someone can hear it and this version can send
/// it; else the mark with the same glyph.
fn send(team: &Team, glyph: Glyph, send: Send, to: Mask) -> Choice {
    let reachable = match send {
        Send::Fog(_) => team.reach.calls,
        Send::Objective(_) => team.reach.objectives,
    };
    let order = if reachable && to.contains(&true) {
        Order::Send(send, to)
    } else {
        Order::Mark
    };
    Choice { glyph, order }
}
fn mark(glyph: Glyph) -> Choice {
    Choice {
        glyph,
        order: Order::Mark,
    }
}
/// A driven window on `to`, when someone can hear it.
fn drive(team: &Team, glyph: Glyph, drive: Drive, to: Mask) -> Choice {
    let order = if team.reach.calls && to.contains(&true) {
        Order::Drive(drive, to)
    } else {
        Order::Mark
    };
    Choice { glyph, order }
}
/// The fog ping (the armed click on an enemy the team cannot see), naming
/// the lane's enemy laner on a lane.
fn fog(team: &Team, lane: Option<u8>) -> Choice {
    let to = team.everyone();
    let order = if team.reach.calls && to.contains(&true) {
        Order::Fog(lane.map(enemy_laner), to)
    } else {
        Order::Mark
    };
    Choice {
        glyph: Glyph::Missing,
        order,
    }
}
fn fight(team: &Team, entity: usize, glyph: Glyph) -> Choice {
    let order = if team.reach.calls && team.everyone().contains(&true) {
        Order::Fight(entity)
    } else {
        Order::Mark
    };
    Choice { glyph, order }
}
/// A team strategy window, where this version sends the pings' orders at
/// all (0.6.5: the place only, as every other order).
fn plan(team: &Team, glyph: Glyph, call: PlanCall) -> Choice {
    let order = if team.reach.calls {
        Order::Plan(call, team.everyone())
    } else {
        Order::Mark
    };
    Choice { glyph, order }
}
/// Take here on a lane: Nexus(lane) to its crew.
fn push(team: &Team, lane: u8) -> Choice {
    let nexus = Send::Objective(Objective::with_lane(Objective::NEXUS, lane));
    send(team, Glyph::Push, nexus, team.crew(lane))
}

/// What the wheel knows at its press: the place, and the enemy champion
/// nearest the player within `NEAR_ENEMY` (for Assist me).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    pub place: Place,
    pub near_me: Option<Enemy>,
}

/// The wheel's choice of `slot` at `here`.
pub fn wheel(here: Here, slot: Slot, team: &Team) -> Choice {
    let place = here.place;
    let all = team.everyone();
    match slot {
        Slot::AssistMe => match here.near_me {
            Some(e) => fight(team, e.entity, Glyph::Assist),
            None => mark(Glyph::Assist),
        },
        Slot::OnMyWay => {
            let lane = place.lane();
            let hold = Drive::Hold { lane };
            drive(
                team,
                Glyph::Coming,
                hold,
                // Every laner of the lane (1.7.11-dev5, the author: on
                // bottom "support doesn't respond to the ping even when
                // around"); each answers for himself, the support through the
                // game's own support rule. Superseded 2026-11-30: only the
                // laner nearest the point (1.7.1-dev17).
                team.laners(lane),
            )
        }
        Slot::EnemyMissing => {
            let regroup = team.others(place.lane());
            let enemy = match place {
                Place::Lane { lane, .. } => Some(enemy_laner(lane)),
                _ => None,
            };
            let order = if team.reach.calls && all.contains(&true) {
                Order::Missing {
                    enemy,
                    fog: all,
                    regroup,
                }
            } else {
                Order::Mark
            };
            Choice {
                glyph: Glyph::Missing,
                order,
            }
        }
        Slot::Retreat => drive(team, Glyph::Leave, Drive::Retreat, team.near(place.at())),
        Slot::TakeHere => match place {
            Place::Pit(pit) => send(
                team,
                Glyph::Take,
                Send::Objective(Objective::pit(pit.tag, Objective::SETUP, false)),
                all,
            ),
            Place::Lane { lane, .. } => push(team, lane),
            Place::Base(at) => push(team, places::nearest_lane(at)),
            Place::Ground { enemy: Some(e), .. } => fight(team, e.entity, Glyph::Contest),
            Place::Ground { .. } => mark(Glyph::Go),
        },
        Slot::DefendHere => match place {
            Place::Pit(pit) => send(
                team,
                Glyph::Contest,
                Send::Objective(Objective::pit(pit.tag, Objective::SETUP, true)),
                all,
            ),
            Place::Lane { lane, .. } => send(
                team,
                Glyph::Defend,
                Send::Objective(Objective::with_lane(Objective::DEFENSE_LINE, lane)),
                team.crew(lane),
            ),
            Place::Base(_) => send(
                team,
                Glyph::Defend,
                Send::Objective(Objective::DEFENSE),
                all,
            ),
            Place::Ground { .. } => mark(Glyph::Defend),
        },
        Slot::Poke => plan(team, Glyph::Poke, PlanCall::Poke),
        Slot::AllIn => plan(team, Glyph::AllIn, PlanCall::AllIn),
    }
}

/// The armed click's choice on what it landed on; None for an ally
/// (nothing yet).
pub fn click(on: Clicked, team: &Team) -> Option<Choice> {
    let all = team.everyone();
    Some(match on {
        Clicked::Enemy(e) => fight(team, e.entity, Glyph::Contest),
        Clicked::Monster(_, pit) => send(
            team,
            Glyph::Take,
            Send::Objective(Objective::pit(pit.tag, Objective::SETUP, false)),
            all,
        ),
        Clicked::Tower(_, lane) => push(team, lane),
        Clicked::Ally(_) => return None,
        Clicked::Fog(_, lane) => fog(team, lane),
        Clicked::Ground(place) => wheel(
            Here {
                place,
                near_me: None,
            },
            Slot::TakeHere,
            team,
        ),
    })
}

#[cfg(test)]
mod tests;
