//! Tests for `abilities.rs`, one file per topic; shared helpers here.
mod casting;
mod feedback;
mod readiness;
mod targeting;
use super::*;
fn budget(a: &Abilities, action: usize) {
    a.observe_native((1, 33, 1), 7, action);
    a.observe_charges(
        (1, 33, 1),
        7,
        [Some(Charges {
            capacity: 360,
            cost: 120,
            uses: 3,
        }); 3],
    );
}
fn enemy(id: usize, position: (u64, u64)) -> Unit {
    Unit {
        id,
        position,
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    }
}
use crate::test_support::logger;
fn setup(casting: u32, target: u32) -> (Abilities, crate::camera::CameraControl, Logger) {
    let a = Abilities::default();
    let c = crate::camera::CameraControl::default();
    c.capture(CameraFrame {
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
    let log = logger("abilities");
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [0; 3]);
    a.observe_metadata(
        (1, 33, 1),
        7,
        [Descriptor::from_fields(casting, target, 100_000, 0, 1, 0); 3],
        &log,
    );
    a.update(keys(false, false), true, &c, &log);
    (a, c, log)
}
fn keys(pressed: bool, shift: bool) -> Keys {
    Keys {
        focused: true,
        abilities: [pressed, false, false],
        shift,
        cursor: Some((1160., 537.)),
        ..Keys::default()
    }
}
fn take(
    a: &Abilities,
    units: &[Unit],
    valid: impl FnMut(&InputV1) -> bool,
    log: &Logger,
) -> Option<InputV1> {
    a.take_input((1, 33, 1), 7, (200_000, 200_000), units, valid, log)
}
fn unit_at(id: usize, position: (u64, u64), friendly: bool) -> Unit {
    Unit {
        id,
        position,
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly,
        in_cc: false,
        is_tower: false,
        body: None,
    }
}
