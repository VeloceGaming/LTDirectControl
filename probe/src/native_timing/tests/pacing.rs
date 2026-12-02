//! Tests for `native_timing.rs`: pacing.
use super::*;
#[test]
fn spectator_start_consumes_initial_frame_once_and_can_take_over_and_pause() {
    let log = logger("spectator-start");
    let t = NativeTiming::new(true);
    {
        let mut s = t.state.lock().unwrap();
        s.installed = true;
        s.client = Some(crate::platform_input::thread_id().wrapping_add(1));
    }
    let key = (31, 32, 33);
    t.observe_start(key, 1, true, true, &log);
    {
        let mut s = t.state.lock().unwrap();
        assert_eq!(s.phase, Phase::Ai);
        s.client = Some(crate::platform_input::thread_id());
        s.heartbeat = Some(Instant::now());
        s.battlefield = true;
        s.selected = true;
        s.produced = 1;
        s.boundary_seen = true;
    }
    t.after_view(ViewMode::Running, 1, 0, 1, &log);
    assert!(t.state.lock().unwrap().bootstrap_applied);
    t.request_action(true);
    let a = t.take_action().unwrap();
    assert_eq!(a, SessionAction::TakeControl);
    t.apply_action(a, &log);
    assert!(!t.claim_startup_shop());
    t.request_action(true);
    let a = t.take_action().unwrap();
    assert_eq!(a, SessionAction::Pause);
    t.apply_action(a, &log);
    t.after_view(ViewMode::Paused, 0, 0, 1, &log);
    assert_eq!(t.ui_phase(), Some(Phase::Paused));
    assert!(t.state.lock().unwrap().pause_acknowledged);
}
#[test]
fn a_running_worker_without_frames_is_reported_once() {
    let log = logger("worker-stall");
    let t = active();
    let mut s = t.state.lock().unwrap();
    s.phase = Phase::Running;
    (s.produced, s.consumed) = (5, 5);
    let old = Instant::now() - Duration::from_secs(4);
    s.progress = Some(old);
    NativeTiming::watch_worker(&mut s, &log);
    assert_eq!(s.stalled, Some(old));
    NativeTiming::watch_worker(&mut s, &log);
    assert_eq!(s.stalled, Some(old));
    // Waiting for playback (a frame queued) or paused is not a stall.
    s.stalled = None;
    s.progress = Some(old);
    s.produced = 6;
    NativeTiming::watch_worker(&mut s, &log);
    assert!(s.stalled.is_none() && s.progress != Some(old));
    s.produced = 5;
    s.phase = Phase::Paused;
    s.progress = Some(old);
    NativeTiming::watch_worker(&mut s, &log);
    assert!(s.stalled.is_none() && s.progress != Some(old));
}
#[test]
fn f12_is_an_edge_and_ai_heartbeat_failure_cannot_be_reclaimed() {
    let t = active();
    let log = logger("handoff-edges");
    t.state.lock().unwrap().phase = Phase::Running;
    let f12 = Keys {
        release: true,
        ..Keys::default()
    };
    t.heartbeat(true, true, f12, &log);
    t.apply_action(t.take_action().unwrap(), &log);
    t.request_action(true);
    t.apply_action(t.take_action().unwrap(), &log);
    t.heartbeat(true, true, f12, &log);
    assert!(t.take_action().is_none()); // Held F12 cannot undo a button reclaim.
    t.request_action(false);
    t.apply_action(t.take_action().unwrap(), &log);
    t.state.lock().unwrap().heartbeat = Some(Instant::now() - Duration::from_secs(3));
    assert_eq!(t.before_view(100, 0, 0, &log), ViewMode::Native);
    assert_eq!(t.ui_phase(), Some(Phase::Released));
    t.heartbeat(
        true,
        true,
        Keys {
            start: true,
            ..Keys::default()
        },
        &log,
    );
    t.request_action(true);
    assert!(t.take_action().is_none());
    t.apply_action(SessionAction::TakeControl, &log);
    assert_eq!(t.ui_phase(), Some(Phase::Released));
}
#[test]
fn paused_worker_waits_at_publication_and_resume_or_return_ai_wakes_it() {
    use std::sync::{mpsc, Arc};
    let t = Arc::new(active());
    let log = Arc::new(logger("session-pause-boundary"));
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Running;
        s.bootstrap_applied = true;
        s.played_tick = 1;
        s.produced = 1;
        s.consumed = 1;
    }
    t.apply_action(SessionAction::Pause, &log);
    let (send, receive) = mpsc::channel();
    let (go, proceed) = mpsc::channel();
    let worker_t = t.clone();
    let worker_log = log.clone();
    let worker = std::thread::spawn(move || {
        worker_t.state.lock().unwrap().worker = Some(crate::platform_input::thread_id());
        assert!(worker_t.allows_input((1, 2, 3)));
        worker_t.after_publication(42, &worker_log);
        send.send("resumed").unwrap();
        proceed.recv_timeout(Duration::from_secs(1)).unwrap();
        worker_t.after_publication(42, &worker_log);
        send.send("released").unwrap();
    });
    let wait_produced = |n| {
        let deadline = Instant::now() + Duration::from_secs(1);
        while t.state.lock().unwrap().produced < n {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    };
    wait_produced(2);
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    assert_eq!(t.before_view(100, 1, 1, &log), ViewMode::Paused);
    t.after_view(ViewMode::Paused, 1, 1, 1, &log);
    t.apply_action(SessionAction::Resume, &log);
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    t.after_view(ViewMode::Running, 1, 0, 2, &log);
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "resumed"
    );
    t.apply_action(SessionAction::Pause, &log);
    go.send(()).unwrap();
    wait_produced(3);
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    t.apply_action(SessionAction::ReturnAi, &log);
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    // AI remains paced; handoff never allows the worker to run ahead.
    t.after_view(ViewMode::Running, 1, 0, 3, &log);
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "released"
    );
    worker.join().unwrap();
}

#[test]
fn owed_playback_time_comes_back_gently_and_is_bounded() {
    // A normal remainder is left alone.
    assert_eq!(smooth(0.4, 0.), (0.4, 0., 0.));
    // 1.5 ticks left over: one whole tick is held, a quarter returns.
    let (clock, owed, dropped) = smooth(1.5, 0.);
    assert!((clock - 0.75).abs() < 1e-6 && (owed - 0.75).abs() < 1e-6 && dropped == 0.);
    // Owed time beyond the bound is dropped.
    let (clock, owed, dropped) = smooth(3.2, 1.0);
    assert!((dropped - 2.0).abs() < 1e-6);
    assert!((owed - (MAX_OWED - PAYBACK)).abs() < 1e-6 && (clock - 0.45).abs() < 1e-5);
    // Not a clock: left as it is.
    assert!(smooth(f32::NAN, 1.).0.is_nan());
    assert_eq!(smooth(-1., 1.), (-1., 1., 0.));
}
#[test]
fn a_frame_rate_just_under_sixty_never_plays_two_ticks_in_a_row_once_caught_up() {
    // The viewer: the clock gains each frame's time, one tick is played
    // per tick of clock while the queue has one. 58 fps (1.034 ticks a
    // frame); the worker keeps `lead` ticks queued.
    let simulate = |lead: usize, frames: usize, mut clock: f32, mut owed: f32| {
        let mut played = Vec::new();
        for _ in 0..frames {
            let smoothed = smooth(clock, owed);
            clock = smoothed.0 + 60. / 58.;
            owed = smoothed.1;
            let n = (clock.floor() as usize).min(lead);
            clock -= n as f32;
            played.push(n);
        }
        (played, clock, owed)
    };
    // Ten seconds at a lead of 1: the owed time stays bounded.
    let (_, clock, owed) = simulate(1, 580, 0., 0.);
    assert!(owed <= MAX_OWED && clock < 2.);
    // The lead rises to 2: no two frames in a row play two ticks.
    let (played, _, owed) = simulate(2, 60, clock, owed);
    assert!(played.windows(2).all(|w| w != [2, 2]), "{played:?}");
    assert!(owed < 0.01);
}
#[test]
fn frame_lead_follows_the_frame_rate_without_flipping_at_a_boundary() {
    // 60 fps and faster: one tick ahead, as before.
    assert_eq!(lead_for(1, 1.0), 1);
    assert_eq!(lead_for(1, 0.42), 1);
    // Up to 5% slow is tolerated; beyond it the lead rises.
    assert_eq!(lead_for(1, 1.04), 1);
    assert_eq!(lead_for(1, 1.33), 2); // 45 fps
    assert_eq!(lead_for(1, 2.0), 2); // 30 fps
    assert_eq!(lead_for(2, 2.05), 2);
    assert_eq!(lead_for(2, 3.0), 3); // 20 fps
    assert_eq!(lead_for(1, 9.0), MAX_LEAD);
    // Falls back only when the smaller lead is nearly enough.
    assert_eq!(lead_for(2, 1.04), 2);
    assert_eq!(lead_for(2, 1.01), 1);
    assert_eq!(lead_for(4, 1.0), 1);
}
#[test]
fn a_slow_client_raises_the_lead_and_one_long_frame_or_a_pause_does_not() {
    let t = NativeTiming::running_test_worker((1, 2, 3));
    let log = logger("native-lead");
    let mut now = Instant::now();
    let mut frames = |n: usize, us: u64| {
        let mut lead = 0;
        for _ in 0..n {
            now += Duration::from_micros(us);
            lead = t.frame_at(now, 60, &log);
        }
        lead
    };
    assert_eq!(frames(30, 16_667), 1);
    // A single 100 ms hitch at 60 fps, then a two-second pause.
    assert_eq!(frames(1, 100_000), 1);
    assert_eq!(frames(1, 16_667), 1);
    assert_eq!(frames(1, 2_000_000), 1);
    assert_eq!(frames(30, 16_667), 1);
    assert_eq!(t.state.lock().unwrap().lead_changes, 0);
    // Steady 30 fps, then 60 fps again.
    assert_eq!(frames(60, 33_333), 2);
    assert_eq!(frames(120, 16_667), 1);
    assert_eq!(t.state.lock().unwrap().lead_changes, 2);
}
#[test]
fn playback_rate_windows_restart_after_a_pause() {
    let t = NativeTiming::running_test_worker((1, 2, 3));
    let log = logger("native-rate");
    let mut now = Instant::now();
    t.frame_at(now, 60, &log);
    // Five seconds at one tick in every two frames: slow.
    for _ in 0..300 {
        now += Duration::from_micros(16_667);
        t.frame_at(now, 60, &log);
    }
    t.state.lock().unwrap().consumed += 150;
    // A pause: the window restarts and the slow stretch is not reported.
    now += Duration::from_secs(3);
    t.frame_at(now, 60, &log);
    assert_eq!(t.state.lock().unwrap().rate.unwrap().1, 150);
    for _ in 0..660 {
        now += Duration::from_micros(16_667);
        t.state.lock().unwrap().consumed += 1;
        t.frame_at(now, 60, &log);
    }
    assert_eq!(t.state.lock().unwrap().slow_reports, 0);
    // Half speed for a full window is reported.
    for i in 0..660 {
        now += Duration::from_micros(16_667);
        t.state.lock().unwrap().consumed += i % 2;
        t.frame_at(now, 60, &log);
    }
    assert_eq!(t.state.lock().unwrap().slow_reports, 1);
}
#[test]
fn the_speed_field_becomes_a_multiplier_and_odd_values_count_as_one() {
    for speed in [0.5, 1., 1.5, 2., 3.] {
        assert_eq!(spectator_multiplier(speed), speed);
    }
    assert_eq!(spectator_multiplier(0.25), 0.25);
    assert_eq!(spectator_multiplier(4.), 4.);
    for odd in [0., 0.2, 4.5, -1., 100., f32::NAN, f32::INFINITY] {
        assert_eq!(spectator_multiplier(odd), 1., "{odd}");
    }
    // Raw bits that are not a speed at all (an unknown layout).
    assert_eq!(spectator_multiplier(f32::from_bits(0xffff_ffff)), 1.);
}
#[test]
fn the_ai_lead_is_the_frame_lead_times_the_rounded_up_speed_capped() {
    assert_eq!(spectator_lead(1, 0.5), 1);
    assert_eq!(spectator_lead(1, 1.), 1);
    assert_eq!(spectator_lead(1, 1.5), 2);
    assert_eq!(spectator_lead(1, 2.), 2);
    assert_eq!(spectator_lead(1, 3.), 3);
    assert_eq!(spectator_lead(2, 3.), 6);
    assert_eq!(spectator_lead(4, 3.), MAX_SPECTATOR_LEAD);
    assert_eq!(spectator_lead(4, 4.), MAX_SPECTATOR_LEAD);
    assert_eq!(spectator_lead(4, f32::NAN), 4);
    // Only the AI phase multiplies.
    let t = spectating();
    let mut s = t.state.lock().unwrap();
    (s.lead, s.spectator) = (2, 3.);
    assert_eq!(NativeTiming::effective_lead(&s), 6);
    s.phase = Phase::Running;
    assert_eq!(NativeTiming::effective_lead(&s), 2);
}
#[test]
fn only_the_ai_phase_leaves_the_speed_and_pause_fields_to_the_game() {
    let all = PlaybackPlan {
        force_speed: true,
        clear_pause: true,
    };
    for phase in [
        None,
        Some(Phase::Ready),
        Some(Phase::Running),
        Some(Phase::Paused),
        Some(Phase::Loading),
    ] {
        assert_eq!(playback_plan(phase), all);
    }
    // Sync and mode are forced in every phase (the hook writes them
    // unconditionally; `windows/tests.rs` checks the bytes).
    let ai = playback_plan(Some(Phase::Ai));
    assert!(!ai.force_speed && !ai.clear_pause);
}
#[test]
fn ai_fields_set_the_multiplier_and_each_change_is_logged_within_a_budget() {
    let log = logger("spectator-fields");
    let t = spectating();
    t.spectator_fields(0, 0, 3f32.to_bits(), 0, &log);
    assert_eq!(t.state.lock().unwrap().spectator, 3.);
    // Unchanged fields write no line; each change writes one.
    t.spectator_fields(0, 0, 3f32.to_bits(), 0, &log);
    assert_eq!(t.state.lock().unwrap().field_lines, 1);
    t.spectator_fields(0, 0, 3f32.to_bits(), 1, &log);
    assert_eq!(t.state.lock().unwrap().field_lines, 2);
    t.spectator_fields(0, 0, f32::NAN.to_bits(), 1, &log);
    assert_eq!(t.state.lock().unwrap().spectator, 1.);
    for i in 0..400u32 {
        t.spectator_fields(0, i, 2f32.to_bits(), 0, &log);
    }
    assert_eq!(t.state.lock().unwrap().field_lines, FIELD_LINES);
    assert_eq!(t.state.lock().unwrap().spectator, 2.);
    // Outside the AI phase nothing is followed.
    t.state.lock().unwrap().phase = Phase::Running;
    t.spectator_fields(0, 0, 3f32.to_bits(), 0, &log);
    let s = t.state.lock().unwrap();
    assert_eq!((s.spectator, s.fields_seen), (1., None));
}
#[test]
fn the_frame_guard_follows_the_ai_lead_and_never_drops_below_the_old_limit() {
    let log = logger("spectator-guard");
    let t = spectating();
    {
        let mut s = t.state.lock().unwrap();
        assert_eq!(NativeTiming::frame_limit(&s), MAX_LEAD);
        (s.lead, s.spectator) = (4, 3.);
        assert!(NativeTiming::may_produce(&mut s));
        assert_eq!(NativeTiming::frame_limit(&s), MAX_SPECTATOR_LEAD);
        s.produced = 12;
    }
    // A frame may play the whole queue the AI lead allowed...
    t.after_view(ViewMode::Running, 12, 0, 12, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ai);
    // ...but not more than could have been queued.
    t.state.lock().unwrap().produced = 26;
    t.after_view(ViewMode::Running, 14, 0, 26, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Released);
}
#[test]
fn ai_playback_follows_each_speed_without_a_release() {
    let log = logger("spectator-speeds");
    for (us, frame_lead) in [(16_667, 1), (33_333, 2), (66_667, 4)] {
        for speed in [0.5, 1., 1.5, 2., 3.] {
            let t = spectating();
            let mut viewer = Viewer::new();
            // Let the frame lead settle at this frame rate.
            for _ in 0..120 {
                viewer.frame(&t, us, speed, &log);
            }
            let before = viewer.played;
            for _ in 0..120 {
                viewer.frame(&t, us, speed, &log);
            }
            let s = t.state.lock().unwrap();
            assert_eq!(s.phase, Phase::Ai, "{us} us at {speed}x");
            assert_eq!(s.lead, frame_lead, "{us} us at {speed}x");
            let per_frame = (viewer.played - before) as f32 / 120.;
            let expected = speed * us as f32 * 60. / 1e6;
            assert!(
                (per_frame - expected).abs() <= 0.05 * expected,
                "{us} us at {speed}x: {per_frame} ticks per frame, expected {expected}"
            );
        }
    }
}
#[test]
fn f11_at_3x_restores_control_pacing_and_drains_without_a_release() {
    let log = logger("spectator-take-control");
    // 60 fps: AI lead 3; after F11 no frame plays more than two ticks.
    // 15 fps: AI lead 12; after F11 the queue drains at 1x.
    for (us, max_after) in [(16_667, 2), (66_667, MAX_LEAD + 1)] {
        let t = spectating();
        let mut viewer = Viewer::new();
        for _ in 0..200 {
            viewer.frame(&t, us, 3., &log);
        }
        let frame_lead = t.state.lock().unwrap().lead;
        let queued = {
            // The worker has filled the queue when F11 arrives.
            let mut s = t.state.lock().unwrap();
            while NativeTiming::may_produce(&mut s) {
                s.produced += 1;
            }
            s.produced - s.consumed
        };
        assert_eq!(queued, spectator_lead(frame_lead, 3.), "{us} us");
        take_control(&t, &log);
        {
            // The next frame forces 1x and the worker's lead is the frame lead.
            let s = t.state.lock().unwrap();
            assert_eq!(s.phase, Phase::Running);
            assert_eq!(s.spectator, 1.);
            assert_eq!(NativeTiming::effective_lead(&s), frame_lead);
            assert!(s.drain.is_some());
        }
        assert!(t.playback_plan().force_speed);
        let mut most = 0;
        for _ in 0..120 {
            most = most.max(viewer.frame(&t, us, 3., &log));
            let s = t.state.lock().unwrap();
            assert_eq!(s.phase, Phase::Running, "{us} us");
        }
        assert!(most <= max_after, "{us} us: {most} ticks in one frame");
        let s = t.state.lock().unwrap();
        assert!(s.drain.is_none(), "{us} us: queue never drained");
        assert!(s.produced - s.consumed <= frame_lead);
        assert_eq!(NativeTiming::frame_limit(&s), MAX_LEAD);
    }
}
#[test]
fn a_slower_speed_button_at_a_low_frame_rate_drains_without_a_release() {
    let log = logger("spectator-downshift");
    let t = spectating();
    let mut viewer = Viewer::new();
    for _ in 0..200 {
        viewer.frame(&t, 66_667, 3., &log);
    }
    for speed in [0.5, 2., 1., 3., 0.5] {
        for _ in 0..60 {
            viewer.frame(&t, 66_667, speed, &log);
            assert_eq!(t.state.lock().unwrap().phase, Phase::Ai, "{speed}x");
        }
    }
}
#[test]
fn the_spectator_window_averages_ai_frames() {
    let log = logger("spectator-window");
    let t = spectating();
    let mut s = t.state.lock().unwrap();
    s.spectator = 2.;
    NativeTiming::spectator_window(&mut s, 2, 3, &log);
    NativeTiming::spectator_window(&mut s, 2, 1, &log);
    assert_eq!((s.window.frames, s.window.ticks, s.window.queue), (2, 4, 4));
    // Once the window is over, one line is written and it starts again.
    s.window.start = Some(Instant::now() - SPECTATOR_WINDOW);
    NativeTiming::spectator_window(&mut s, 2, 2, &log);
    assert_eq!(s.window.frames, 0);
    assert!(s.window.start.is_none());
}
// 1.5.1-dev2: the game's pause, and the playback-rate window.

#[test]
fn the_games_pause_keeps_the_multiplier_and_the_lead_and_logs_nothing() {
    let log = logger("spectator-pause");
    let t = spectating();
    t.spectator_fields(0, 0, 2f32.to_bits(), 1, &log);
    let (lead, lines) = {
        let s = t.state.lock().unwrap();
        (NativeTiming::effective_lead(&s), s.field_lines)
    };
    assert_eq!(lead, 2);
    // The pause button writes speed 0 (seen in game, 1.5.1-dev1), +0 or -0.
    for zero in [0f32, -0f32] {
        t.spectator_fields(0, 0, zero.to_bits(), 1, &log);
        let s = t.state.lock().unwrap();
        assert_eq!(s.spectator, 2.);
        assert_eq!(NativeTiming::effective_lead(&s), lead);
        assert_eq!(s.field_lines, lines);
    }
    // Resuming at the same speed is no change: no line either.
    t.spectator_fields(0, 0, 2f32.to_bits(), 1, &log);
    assert_eq!(t.state.lock().unwrap().field_lines, lines);
    // A different speed after the pause is a change.
    t.spectator_fields(0, 0, 3f32.to_bits(), 1, &log);
    let s = t.state.lock().unwrap();
    assert_eq!((s.spectator, s.field_lines), (3., lines + 1));
}
#[test]
fn pause_and_resume_at_2x_play_on_without_a_release() {
    let log = logger("spectator-pause-play");
    let t = spectating();
    let mut viewer = Viewer::new();
    for speed in [2., 0., 2.] {
        let before = viewer.played;
        for _ in 0..120 {
            viewer.frame(&t, 16_667, speed, &log);
            assert_eq!(t.state.lock().unwrap().phase, Phase::Ai, "{speed}x");
        }
        let played = viewer.played - before;
        if speed == 0. {
            // The test viewer's model of the game (a guess): at most
            // what its clock owed from before the pause still plays.
            assert!(played <= 2, "{played} ticks while paused");
        } else {
            assert!(played >= 230, "{played} ticks in 2 s at 2x");
        }
        assert_eq!(t.state.lock().unwrap().spectator, 2.);
    }
}
#[test]
fn a_rate_window_in_which_the_speed_changed_is_not_judged_slow() {
    // The stage-one artifact: 0.5x for half a window, then 3x, judged
    // against 3x alone. Two windows of 600 frames; the switch is in the
    // first, the second is steady at 3x.
    assert_eq!(rate_windows(0.5, &[(0, 0.5), (300, 3.)], &[(300, 3.)]), 0);
    // A pause in the window (the game plays nothing) is skipped too.
    let paused = rate_windows(
        2.,
        &[(0, 2.), (100, 0.), (400, 2.)],
        &[(100, 0.), (400, 2.)],
    );
    assert_eq!(paused, 0);
    // F11 changes the expected rate as well.
    let log = logger("spectator-rate-f11");
    let t = spectating();
    t.spectator_fields(0, 0, 3f32.to_bits(), 0, &log);
    t.state.lock().unwrap().rate_unsteady = false;
    take_control(&t, &log);
    assert!(t.state.lock().unwrap().rate_unsteady);
}
