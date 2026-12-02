//! Tests for `camera.rs`.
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
    let shows = |v: Vision, team: usize, seen: &[usize]| v.shows(0, team, |s| seen.contains(&s));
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
