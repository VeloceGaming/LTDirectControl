//! Tests for `native_timing.rs`: session.
use super::*;
#[test]
fn preparation_auto_start_keeps_shop_eligibility_but_requires_no_role_fallback() {
    let log = logger("start-modes");
    for (automatic, fallback, expected) in [
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ] {
        let t = active();
        {
            let mut s = t.state.lock().unwrap();
            s.boundary_seen = true;
            s.bootstrap_applied = true;
            s.pause_acknowledged = true;
            s.role_fallback = fallback;
            s.startup_shop_pending = true;
        }
        t.heartbeat_with_start(true, true, Keys::default(), automatic, &log);
        assert_eq!(t.ui_phase(), Some(Phase::Ready));
        let action = t.take_action();
        assert_eq!(action.is_some(), expected);
        if let Some(action) = action {
            assert_eq!(action, SessionAction::Start);
            t.apply_action(action, &log);
            assert_eq!(t.ui_phase(), Some(Phase::Running));
            assert!(t.claim_startup_shop());
            assert!(!t.claim_startup_shop());
        }
    }
}
#[test]
fn watch_or_handoff_discards_delayed_startup_shop_until_next_match() {
    let log = logger("startup-shop-handoff");
    for phase in [Phase::Ready, Phase::Running, Phase::Paused] {
        let t = active();
        {
            let mut s = t.state.lock().unwrap();
            s.phase = phase;
            s.battlefield = true;
            s.selected = true;
            s.heartbeat = Some(Instant::now());
            s.startup_shop_pending = true;
        }
        t.request_action(false);
        t.apply_action(t.take_action().unwrap(), &log);
        assert_eq!(t.ui_phase(), Some(Phase::Ai));
        t.request_action(true);
        t.apply_action(t.take_action().unwrap(), &log);
        assert_eq!(t.ui_phase(), Some(Phase::Running));
        assert!(!t.claim_startup_shop());
        // A later pause or a now-ready shop plan cannot recreate the claim.
        t.state.lock().unwrap().phase = Phase::Paused;
        assert!(!t.claim_startup_shop());
        t.state.lock().unwrap().battlefield = false;
        t.rearm(true, Keys::default(), &log);
        let key = (91, 92, 93);
        t.state.lock().unwrap().client = Some(crate::platform_input::thread_id().wrapping_add(1));
        t.observe_start(key, 1, false, true, &log);
        assert!(t.state.lock().unwrap().startup_shop_pending);
    }
}
#[test]
fn a_left_match_is_recognised_by_key_only() {
    assert_ne!(key_id((0, 0, 0)), 0);
    LEFT_MATCH.store(key_id((7, 8, 9)), std::sync::atomic::Ordering::Relaxed);
    assert!(left_match((7, 8, 9)));
    assert!(!left_match((7, 8, 10)));
    LEFT_MATCH.store(0, std::sync::atomic::Ordering::Relaxed);
}
#[test]
fn repeated_handoffs_keep_binding_pacing_and_never_reclaim_on_mouse_input() {
    let t = active();
    let log = logger("repeated-handoff");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Running;
        s.worker = Some(crate::platform_input::thread_id());
        s.view = Some(100);
        s.sender = Some(42);
        s.produced = 50;
        s.consumed = 49;
        s.played_tick = 49;
        s.bootstrap_applied = true;
    }
    for _ in 0..4 {
        t.request_action(false);
        t.apply_action(t.take_action().unwrap(), &log);
        assert_eq!(t.phase(), Some(Phase::Ai));
        assert!(t.client_session(Some(100)));
        assert!(!t.client_session(Some(200)));
        assert!(!t.client_controls(None));
        assert!(!t.client_early_input());
        assert!(!t.allows_input((1, 2, 3)));
        t.heartbeat(
            true,
            true,
            Keys {
                left: true,
                right: true,
                ..Keys::default()
            },
            &log,
        );
        assert!(t.take_action().is_none());
        assert_eq!(t.before_view(100, 49, 1, &log), ViewMode::Running);
        t.heartbeat(
            true,
            true,
            Keys {
                start: true,
                ..Keys::default()
            },
            &log,
        );
        assert_eq!(t.take_action(), Some(SessionAction::TakeControl));
        t.apply_action(SessionAction::TakeControl, &log);
        assert!(t.client_controls(Some(100)));
        assert!(t.allows_input((1, 2, 3)));
        assert!(!t.allows_input((1, 2, 4)));
        t.heartbeat(true, true, Keys::default(), &log);
        let s = t.state.lock().unwrap();
        assert_eq!(
            (
                s.generation,
                s.key,
                s.sender,
                s.view,
                s.produced,
                s.consumed,
                s.played_tick
            ),
            (0, Some((1, 2, 3)), Some(42), Some(100), 50, 49, 49)
        );
    }
}
#[test]
fn f11_pauses_while_running_and_resumes_when_paused() {
    let t = active();
    let log = logger("f11-toggle");
    t.state.lock().unwrap().phase = Phase::Running;
    let f11 = Keys {
        start: true,
        ..Keys::default()
    };
    // Pressing F11 while running queues the Pause button's action.
    t.heartbeat(true, true, f11, &log);
    assert_eq!(t.take_action(), Some(SessionAction::Pause));
    t.apply_action(SessionAction::Pause, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Paused);
    // Holding F11 does nothing more; a new press resumes.
    t.heartbeat(true, true, f11, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Paused);
    t.heartbeat(true, true, Keys::default(), &log);
    t.heartbeat(true, true, f11, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Running);
}
#[test]
fn the_simulation_worker_sees_the_phase_the_client_only_api_hides() {
    let t = active();
    {
        let mut s = t.state.lock().unwrap();
        // A different client thread: this test thread is only the worker.
        s.client = Some(u64::MAX);
        s.worker = Some(crate::platform_input::thread_id());
        s.phase = Phase::Loading;
    }
    assert_eq!(t.phase(), None);
    assert_eq!(t.worker_phase((1, 2, 3)), Some(Phase::Loading));
    assert_eq!(t.worker_phase((9, 9, 9)), None);
}
#[test]
fn pending_pause_prevents_early_capture_and_trace_does_not_cross_sessions() {
    let t = active();
    let log = logger("early-phase-and-trace");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Running;
        s.worker = Some(crate::platform_input::thread_id());
    }
    assert!(t.client_early_input());
    t.request_action(true);
    assert!(!t.client_early_input());
    let stamp = crate::input_trace::Stamp::new("right-click");
    t.trace_dispatch(
        (1, 2, 4),
        stamp,
        &mod_api_stable::InputV1::move_to(20, 20),
        &log,
    );
    assert!(t.state.lock().unwrap().traces.is_empty());
    t.trace_dispatch(
        (1, 2, 3),
        stamp,
        &mod_api_stable::InputV1::move_to(20, 20),
        &log,
    );
    assert_eq!(t.state.lock().unwrap().traces.len(), 1);
    {
        let mut s = t.state.lock().unwrap();
        s.produced = 1;
        s.traces[0].published = true;
    }
    t.after_view(ViewMode::Running, 1, 0, 1, &log);
    assert!(t.state.lock().unwrap().traces.is_empty());
    t.cancel("test", &log);
    t.heartbeat(false, false, Keys::default(), &log);
    t.rearm(false, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().trace_count, 0);
    assert!(!t.client_early_input());
}
#[test]
fn portrait_selection_waits_for_start_without_a_ready_expiry_but_keeps_heartbeat_guard() {
    let t = active();
    let log = logger("prepared-selection-wait");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Ready;
        s.began = Instant::now() - Duration::from_secs(3600);
        s.produced = 1;
        s.consumed = 1;
        s.played_tick = 1;
        s.bootstrap_applied = true;
        s.pause_acknowledged = true;
    }
    assert_eq!(t.before_view(100, 0, 1, &log), ViewMode::Paused);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ready);
    assert_eq!(t.state.lock().unwrap().played_tick, 1);
    t.state.lock().unwrap().heartbeat = Some(Instant::now() - Duration::from_secs(3));
    assert_eq!(t.before_view(100, 0, 1, &log), ViewMode::Native);
}
#[test]
fn next_battle_clears_binding_and_rejects_same_battle_reentry() {
    let t = active();
    let log = logger("next-battle");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Running;
        s.worker = Some(99);
        s.view = Some(100);
        s.sender = Some(42);
        s.produced = 50;
        s.consumed = 49;
        s.played_tick = 49;
        s.bootstrap_applied = true;
    }
    t.request_action(false);
    t.apply_action(t.take_action().unwrap(), &log);
    assert!(!t.needs_rearm(true, false)); // Still on the battlefield.
    t.heartbeat(false, false, Keys::default(), &log);
    assert!(!t.needs_rearm(false, false)); // Result/feedback/replay screen.
    assert!(t.needs_rearm(true, false));
    t.rearm(
        false,
        Keys {
            start: true,
            ..Keys::default()
        },
        &log,
    );
    {
        let s = t.state.lock().unwrap();
        assert_eq!(s.phase, Phase::Armed);
        assert!(s.key.is_none() && s.worker.is_none() && s.sender.is_none() && s.view.is_none());
        assert_eq!((s.produced, s.consumed, s.played_tick), (0, 0, 0));
        assert!(!s.bootstrap_applied && !s.pause_acknowledged && !s.selected);
        assert!(s.previous_start && s.pending_action.is_none());
    }
    assert!(!t.needs_rearm(true, false));
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                t.observe((1, 2, 3), 1, &log); // Late same-battle analysis.
                assert!(!t.owns_worker((1, 2, 3)));
                t.observe((4, 2, 4), 1, &log); // Next set, same match id.
                assert!(t.owns_worker((4, 2, 4)));
            })
            .join()
            .unwrap();
    });
    assert_eq!(t.match_key(), Some((4, 2, 4)));
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    assert!(!t.client_controls(None)); // Must bootstrap/confirm again.
    assert!(!t.allows_input((1, 2, 3)));
}
#[test]
fn title_boundary_allows_reloading_the_same_saved_battle_without_old_state() {
    let t = active();
    let log = logger("reload-save");
    t.cancel("Left battlefield", &log);
    t.rearm(false, Keys::default(), &log);
    assert!(t.state.lock().unwrap().retired.contains(&(1, 2, 3)));
    assert!(t.needs_rearm(false, true));
    t.rearm(true, Keys::default(), &log);
    assert_eq!(t.generation(), 2);
    t.set_binding_window(false);
    std::thread::scope(|scope| {
        scope
            .spawn(|| t.observe((1, 2, 3), 1, &log))
            .join()
            .unwrap();
    });
    assert!(t.match_key().is_none()); // No binding at title/result/feedback.
    t.set_binding_window(true);
    std::thread::scope(|scope| {
        scope
            .spawn(|| t.observe((1, 2, 3), 1, &log))
            .join()
            .unwrap();
    });
    assert_eq!(t.match_key(), Some((1, 2, 3)));
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    assert!(!t.needs_rearm(true, false));
    t.installed(false, "adapter failure", &log);
    assert!(!t.needs_rearm(true, true)); // Never revive a failed install.
}
#[test]
fn old_publication_wait_returns_after_rearm_without_touching_new_session() {
    use std::sync::{mpsc, Arc};
    let t = Arc::new(active());
    let log = Arc::new(logger("old-worker-generation"));
    let (done, receive) = mpsc::channel();
    let worker_t = t.clone();
    let worker_log = log.clone();
    let worker = std::thread::spawn(move || {
        worker_t.state.lock().unwrap().worker = Some(crate::platform_input::thread_id());
        worker_t.after_publication(42, &worker_log);
        done.send(()).unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(1);
    while !t.state.lock().unwrap().boundary_seen {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    // Keep the same OS worker id, so generation (not thread mismatch) must
    // break the old wait. Rearm and emulate the next bind under one lock.
    let old_worker = t.state.lock().unwrap().worker;
    t.cancel("Left battlefield", &log);
    t.rearm(false, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.key = Some((4, 2, 4));
        s.worker = old_worker;
        s.sender = Some(42);
        s.phase = Phase::Loading;
    }
    receive.recv_timeout(Duration::from_secs(1)).unwrap();
    worker.join().unwrap();
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    assert_eq!(t.state.lock().unwrap().produced, 0);
}
#[test]
fn spectator_ownership_is_bound_to_client_view_and_heartbeat_without_test_cutoff() {
    let t = active();
    let log = logger("spectator-scope");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Ready;
        s.view = Some(100);
    }
    assert!(t.client_controls(Some(100)));
    assert!(!t.client_controls(Some(200)));
    std::thread::scope(|scope| {
        assert!(!scope.spawn(|| t.client_controls(Some(100))).join().unwrap());
    });
    t.state.lock().unwrap().heartbeat = Some(Instant::now() - Duration::from_secs(3));
    assert!(!t.client_controls(Some(100)));
    {
        let mut s = t.state.lock().unwrap();
        s.heartbeat = Some(Instant::now());
        s.phase = Phase::Running;
        s.running = Some(Instant::now() - Duration::from_secs(61));
    }
    assert!(t.client_controls(Some(100))); // 61 seconds no longer ends control.
    t.cancel("release", &log);
    assert!(!t.client_controls(None));
}
#[test]
fn read_only_sampling_keeps_original_worker_after_release_but_stops_at_exit() {
    let t = active();
    {
        let mut s = t.state.lock().unwrap();
        s.battlefield = true;
        s.phase = Phase::Released;
        s.worker = Some(crate::platform_input::thread_id());
    }
    assert!(t.accepts_sample((1, 2, 3)));
    assert!(!t.accepts_sample((1, 2, 4)));
    std::thread::scope(|s| {
        assert!(!s.spawn(|| t.accepts_sample((1, 2, 3))).join().unwrap());
    });
    t.state.lock().unwrap().battlefield = false;
    assert!(!t.accepts_sample((1, 2, 3)));
}
#[test]
fn session_buttons_start_pause_resume_and_release_with_scoped_requests() {
    let t = active();
    let log = logger("session-buttons");
    t.heartbeat(true, true, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Ready;
        s.view = Some(100);
        s.worker = Some(crate::platform_input::thread_id());
        s.bootstrap_applied = true;
        s.played_tick = 1;
        s.produced = 3;
        s.consumed = 1;
    }
    t.request_action(true);
    assert_eq!(t.take_action(), Some(SessionAction::Start));
    t.apply_action(SessionAction::Start, &log);
    t.state.lock().unwrap().running = Some(Instant::now() - Duration::from_secs(3600));
    assert!(t.client_running());
    assert!(t.allows_input((1, 2, 3)));
    t.request_action(true);
    let pause = t.take_action().unwrap();
    assert_eq!(pause, SessionAction::Pause);
    t.apply_action(pause, &log);
    assert!(!t.client_running());
    assert!(t.client_controls(Some(100))); // HUD/camera remain owned.
    assert!(t.allows_input((1, 2, 3))); // In-flight tick cannot regain native AI.
    assert_eq!(t.before_view(100, 1, 2, &log), ViewMode::Paused);
    t.after_view(ViewMode::Paused, 2, 2, 1, &log);
    assert!(t.state.lock().unwrap().pause_acknowledged);
    t.request_action(true);
    let resume = t.take_action().unwrap();
    assert_eq!(resume, SessionAction::Resume);
    t.apply_action(resume, &log);
    assert_eq!(t.before_view(100, 1, 2, &log), ViewMode::Running);
    assert!(t.allows_input((1, 2, 3)));
    t.request_action(false);
    t.apply_action(t.take_action().unwrap(), &log);
    assert!(!t.client_controls(None));
    assert!(!t.allows_input((1, 2, 3)));
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ai);
    assert_eq!(t.before_view(100, 1, 2, &log), ViewMode::Running);
    t.request_action(true);
    assert_eq!(t.take_action(), Some(SessionAction::TakeControl));
    t.apply_action(SessionAction::TakeControl, &log);
    assert!(t.client_controls(Some(100)));
    assert!(t.allows_input((1, 2, 3)));
    let s = t.state.lock().unwrap();
    assert_eq!(
        (s.key, s.view, s.produced, s.consumed, s.played_tick),
        (Some((1, 2, 3)), Some(100), 3, 1, 1)
    );
}
#[test]
fn queued_button_actions_expire_on_phase_or_key_changes_and_pause_retains_guards() {
    let t = active();
    let log = logger("session-stale-buttons");
    t.heartbeat(true, true, Keys::default(), &log);
    t.request_action(true); // Loading clicks never queue Start.
    assert!(t.take_action().is_none());
    t.state.lock().unwrap().phase = Phase::Ready;
    t.request_action(true);
    t.state.lock().unwrap().phase = Phase::Running;
    assert!(t.take_action().is_none());
    t.request_action(true);
    t.state.lock().unwrap().key = Some((1, 2, 4));
    assert!(t.take_action().is_none());
    t.request_action(true);
    t.request_action(false);
    t.request_action(true);
    assert_eq!(t.take_action(), Some(SessionAction::ReturnAi));
    t.state.lock().unwrap().phase = Phase::Paused;
    t.state.lock().unwrap().began = Instant::now() - Duration::from_secs(3600);
    assert_eq!(t.before_view(100, 0, 0, &log), ViewMode::Paused); // No READY expiry while paused.
    t.state.lock().unwrap().heartbeat = Some(Instant::now() - Duration::from_secs(3));
    assert_eq!(t.before_view(100, 0, 0, &log), ViewMode::Native);
    assert_eq!(
        t.state.lock().unwrap().reason,
        "Client heartbeat missing for 2s"
    );
}
#[test]
fn ready_needs_published_applied_selected_and_battlefield() {
    let t = active();
    let log = logger("native-ready");
    t.heartbeat(true, true, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    {
        let mut s = t.state.lock().unwrap();
        s.boundary_seen = true;
        s.bootstrap_applied = true;
    }
    t.heartbeat(true, false, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    t.heartbeat(true, true, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    t.after_view(ViewMode::Paused, 0, 0, 0, &log);
    t.heartbeat(true, true, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ready);
    t.heartbeat(
        true,
        true,
        Keys {
            start: true,
            ..Keys::default()
        },
        &log,
    );
    assert_eq!(t.state.lock().unwrap().phase, Phase::Running);
    t.heartbeat(
        true,
        true,
        Keys {
            release: true,
            ..Keys::default()
        },
        &log,
    );
    assert_eq!(t.take_action(), Some(SessionAction::ReturnAi));
    t.apply_action(SessionAction::ReturnAi, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ai);
}
#[test]
fn viewer_bootstraps_once_then_holds_and_rejects_view_change() {
    let t = active();
    let log = logger("native-view");
    assert_eq!(t.before_view(100, 0, 0, &log), ViewMode::Paused);
    assert_eq!(t.before_view(100, 0, 1, &log), ViewMode::Bootstrap);
    t.after_view(ViewMode::Bootstrap, 1, 0, 1, &log);
    assert_eq!(t.before_view(100, 1, 1, &log), ViewMode::Paused);
    assert_eq!(t.before_view(200, 1, 1, &log), ViewMode::Native);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Released);
}
#[test]
fn paused_consumer_and_loading_timeout_fail_open() {
    let t = active();
    let log = logger("native-guards");
    t.after_view(ViewMode::Paused, 1, 0, 1, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Released);
    let t = active();
    t.state.lock().unwrap().began = Instant::now() - Duration::from_secs(16);
    assert_eq!(t.before_view(100, 0, 0, &log), ViewMode::Native);
}

#[test]
fn sdk_observation_returns_before_ready_and_only_publication_boundary_waits() {
    use std::sync::{mpsc, Arc};
    let t = Arc::new(NativeTiming::new(true));
    let log = Arc::new(logger("native-boundary"));
    t.installed(true, "test", &log);
    t.heartbeat(false, false, Keys::default(), &log);
    let (send, receive) = mpsc::channel();
    let worker_t = t.clone();
    let worker_log = log.clone();
    let worker = std::thread::spawn(move || {
        worker_t.observe((1, 2, 3), 1, &worker_log);
        send.send("SDK returned").unwrap();
        worker_t.after_publication(42, &worker_log);
        assert!(worker_t.allows_input((1, 2, 3)));
        assert!(!worker_t.allows_input((1, 2, 4)));
        send.send("tick 2 permitted").unwrap();
        worker_t.after_publication(42, &worker_log);
        send.send("tick 3 permitted").unwrap();
        // No SDK callback is needed for the next publication to be gated.
        worker_t.after_publication(42, &worker_log);
        send.send("released").unwrap();
    });
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "SDK returned"
    );
    let deadline = Instant::now() + Duration::from_secs(1);
    while !t.state.lock().unwrap().boundary_seen {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    assert_eq!(t.before_view(100, 0, 1, &log), ViewMode::Bootstrap);
    t.after_view(ViewMode::Bootstrap, 1, 0, 1, &log);
    t.after_view(ViewMode::Paused, 0, 0, 1, &log);
    t.heartbeat(true, true, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ready);
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    t.heartbeat(
        true,
        true,
        Keys {
            start: true,
            ..Keys::default()
        },
        &log,
    );
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "tick 2 permitted"
    );
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    t.after_view(ViewMode::Running, 1, 0, 2, &log);
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "tick 3 permitted"
    );
    assert!(receive.recv_timeout(Duration::from_millis(10)).is_err());
    t.cancel("test cancellation", &log);
    assert_eq!(
        receive.recv_timeout(Duration::from_secs(1)).unwrap(),
        "released"
    );
    worker.join().unwrap();
    assert!(!t.allows_input((1, 2, 3)));
}

#[test]
fn premature_start_does_not_queue_and_running_continues_past_sixty_seconds() {
    let t = active();
    let log = logger("native-start");
    let start = Keys {
        start: true,
        ..Keys::default()
    };
    t.heartbeat(false, true, start, &log);
    {
        let mut s = t.state.lock().unwrap();
        s.boundary_seen = true;
        s.bootstrap_applied = true;
    }
    t.heartbeat(true, true, start, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Loading);
    t.after_view(ViewMode::Paused, 0, 0, 0, &log);
    t.heartbeat(true, true, start, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Ready);
    t.heartbeat(true, true, Keys::default(), &log);
    t.heartbeat(true, true, start, &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Running);
    t.state.lock().unwrap().running = Some(Instant::now() - Duration::from_secs(61));
    assert_eq!(t.before_view(100, 1, 0, &log), ViewMode::Running);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Running);
}

#[test]
fn client_deadline_releases_even_when_hooks_never_arrive() {
    let t = active();
    let log = logger("native-client-deadline");
    assert!(t.describe().contains("Waiting for live worker hook"));
    assert!(!t.describe().contains("paused"));
    t.state.lock().unwrap().began = Instant::now() - Duration::from_secs(16);
    t.heartbeat(true, true, Keys::default(), &log);
    assert_eq!(t.state.lock().unwrap().phase, Phase::Released);
    assert!(t.describe().contains("Control inactive"));
    assert!(!t.allows_input((1, 2, 3)));
}

#[test]
fn short_client_stall_keeps_control_until_the_explicit_heartbeat_guard_releases() {
    let t = active();
    let log = logger("native-persistent-control");
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Running;
        s.worker = Some(crate::platform_input::thread_id());
        s.battlefield = true;
        s.selected = true;
        s.running = Some(Instant::now());
        s.heartbeat = Some(Instant::now() - Duration::from_millis(500));
    }
    assert!(t.allows_input((1, 2, 3)));
    assert!(!t.allows_input((1, 2, 4)));
    {
        let mut s = t.state.lock().unwrap();
        s.heartbeat = Some(Instant::now() - Duration::from_secs(3));
        NativeTiming::check_limits(&mut s, &log);
        assert_eq!(s.phase, Phase::Released);
        assert_eq!(s.reason, "Client heartbeat missing for 2s");
    }
    assert!(!t.allows_input((1, 2, 3)));
}

#[test]
fn entrances_record_rejections_before_any_control() {
    let t = NativeTiming::new(true);
    let log = logger("native-entrances");
    assert_eq!(t.hook_entry(true, &log), (false, true));
    t.installed(true, "test", &log);
    assert!(!t.hook_entry(false, &log).0);
    t.heartbeat(false, false, Keys::default(), &log);
    {
        let mut s = t.state.lock().unwrap();
        s.key = Some((1, 2, 3));
        s.phase = Phase::Loading;
    }
    assert!(t.hook_entry(false, &log).0);
    // This call is on the client, not the bound simulation worker.
    assert!(!t.hook_entry(true, &log).0);
    let s = t.state.lock().unwrap();
    assert_eq!(s.worker_calls, 2);
    assert_eq!(s.viewer_calls, 2);
    assert_eq!(s.produced, 0);
    assert_eq!(s.consumed, 0);
    drop(s);
    t.cancel("test", &log);
    assert!(!t.hook_entry(false, &log).0);
}
#[test]
fn played_tick_change_without_queue_consumption_is_not_a_pause_ack() {
    let t = active();
    let log = logger("native-false-pause");
    t.after_view(ViewMode::Bootstrap, 1, 0, 1, &log);
    t.after_view(ViewMode::Paused, 0, 0, 2, &log);
    let s = t.state.lock().unwrap();
    assert_eq!(s.phase, Phase::Released);
    assert!(!s.pause_acknowledged);
}
#[test]
fn a_steady_window_that_plays_slow_is_still_reported() {
    // 3x expected, 2 ticks a frame played: both windows are slow.
    assert_eq!(rate_windows(3., &[(0, 2.)], &[]), 2);
    // A skipped window does not hide the steady slow one after it.
    assert_eq!(rate_windows(0.5, &[(0, 0.5), (300, 2.)], &[(300, 3.)]), 1);
    // At the selected speed nothing is reported.
    for speed in [0.5, 1., 1.5, 2., 3.] {
        assert_eq!(rate_windows(speed, &[(0, speed)], &[]), 0, "{speed}x");
    }
}
