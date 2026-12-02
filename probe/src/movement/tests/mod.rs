//! Tests for `movement.rs`, one file per topic; shared helpers here.
mod attack;
mod feedback;
mod orders;
mod session;
use super::*;
use crate::test_support::logger;
fn hover_ally() -> Unit {
    Unit {
        id: 91,
        position: (300_000, 200_000),
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly: true,
        in_cc: false,
        is_tower: false,
        body: None,
    }
}
fn keys(dx: i8, dy: i8) -> Keys {
    Keys {
        focused: true,
        dx,
        dy,
        selection: None,
        ..Keys::default()
    }
}
fn movement() -> Movement {
    let movement = Movement::new(true);
    movement.state.lock().unwrap().selection.athletes.insert(60);
    movement
}
fn start(movement: &Movement, log: &Logger, lane: usize) {
    movement.begin_match((1, 33, 1), log);
    movement.register_player(
        (1, 33, 1),
        PlayerIdentity {
            player: 5 + lane,
            athlete: 60,
            lane,
            side: 1,
            champion: "soldier".into(),
        },
        log,
    );
}
fn recall_camera() -> crate::camera::CameraControl {
    let camera = crate::camera::CameraControl::default();
    camera.capture(crate::camera::CameraFrame {
        viewport: crate::camera::Rect {
            x: 0.,
            y: 50.,
            w: 1920.,
            h: 974.,
        },
        center: (200., 200.),
        extent: (1024., 1024.),
        zoom: 1.,
        minimap: crate::camera::Rect {
            x: 1581.,
            y: 740.,
            w: 320.,
            h: 320.,
        },
    });
    camera
}

const ME: (MatchKey, usize) = ((1, 33, 1), 100);
fn attack(ready: bool) -> crate::combat::AttackState {
    crate::combat::AttackState {
        actor: Some(ME),
        range: Some(60_000),
        ready,
    }
}
fn foe(x: u64) -> Unit {
    Unit {
        id: 29,
        position: (x, 200_000),
        friendly: false,
        ..hover_ally()
    }
}
const HERE: (u64, u64) = (200_000, 200_000);
fn attack_input() -> InputV1 {
    InputV1::action(
        mod_api_stable::InputKindV1::Attack,
        mod_api_stable::InputTargetV1::target(29),
    )
}
