//! Movement: the native move and steering hooks, stop and recall.
use super::*;

pub(crate) static ORIGINAL_STEER: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ORIGINAL_DIRECT_STEP: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ORIGINAL_MOVE: AtomicUsize = AtomicUsize::new(0);
pub(crate) static NOTIFY_STOP: AtomicUsize = AtomicUsize::new(0);
pub(crate) static NOTIFY_CANCEL_RECALL: AtomicUsize = AtomicUsize::new(0);
pub(crate) type MoveFn = unsafe extern "system" fn(usize, u64, u64, usize);
pub(crate) type StopEventFn = unsafe extern "system" fn(usize, usize);
pub(crate) type SteerFn =
    unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, u64, u64, usize);
pub(crate) type DirectStepFn =
    unsafe extern "system" fn(usize, usize, usize, usize, usize, u64, u64, usize);
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "system" fn steer_hook(
    world: usize,
    navigation: usize,
    bounds: usize,
    actor: usize,
    x: usize,
    y: usize,
    speed: usize,
    goal_x: u64,
    goal_y: u64,
    events: usize,
) {
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Steer);
    STEER_ENTRIES.fetch_add(1, Ordering::Relaxed);
    crate::perf::hook(crate::perf::Hook::Steer);
    let original: SteerFn = std::mem::transmute(ORIGINAL_STEER.load(Ordering::Acquire));
    let direct = catch_unwind(AssertUnwindSafe(|| {
        let shared = SHARED.get()?;
        PATCHES.get()?;
        let key = owned_steering(shared, actor, x, y)?;
        let _profile = crate::perf::work(crate::perf::Work::OwnedSteering);
        OWNED_STEER_ENTRIES.fetch_add(1, Ordering::Relaxed);
        // These fields belong to the current borrowed native entity. No
        // pointer from an earlier input call or published frame is reused.
        let from = (
            std::ptr::read_unaligned(x as *const u64),
            std::ptr::read_unaligned(y as *const u64),
        );
        shared
            .movement
            .direct_segment(key, actor, from, (goal_x, goal_y), &shared.logger)
            .then_some(())
    }))
    .unwrap_or(None)
    .is_some();
    if direct {
        DIRECT_STEPS.fetch_add(1, Ordering::Relaxed);
        let step: DirectStepFn = std::mem::transmute(ORIGINAL_DIRECT_STEP.load(Ordering::Acquire));
        step(world, actor, x, y, speed, goal_x, goal_y, events);
    } else {
        original(
            world, navigation, bounds, actor, x, y, speed, goal_x, goal_y, events,
        );
    }
}

pub(crate) unsafe fn owned_steering(
    shared: &Shared,
    actor: usize,
    x: usize,
    y: usize,
) -> Option<crate::native_timing::MatchKey> {
    // The fingerprinted caller establishes x/y as adjacent EntityData
    // position fields. Recover only this call's current borrow.
    let key = owned_key(shared, actor)?;
    let entity = x.checked_sub(UNIT_POSITION)?;
    if y != x.checked_add(8)? || owned_entity(shared, entity) != Some((key, actor)) {
        let failures = STEER_POINTER_REJECTIONS.fetch_add(1, Ordering::Relaxed);
        if failures < 8 {
            shared.logger.write(&format!("MOVEMENT STEERING_REJECT actor={actor} reason=current-position-fields-mismatch; native navigation retained"));
        }
        return None;
    }
    Some(key)
}
pub(crate) fn take_stop_ticket(
    key: crate::native_timing::MatchKey,
    actor: usize,
) -> Option<StopTicket> {
    STOP_TICKET.with(|slot| {
        slot.get()
            .filter(|t| t.actor == actor && t.key == key)
            .inspect(|_| slot.set(None))
    })
}
pub(crate) unsafe fn can_stop_movement(entity: usize) -> bool {
    can_stop_action(entity, 2) && !move_blocked(entity)
}
/// The game's move also refuses while the champion carries this version's
/// blocking status (`layout::MOVE_BLOCK_STATUS`; Beta 2: Bombardier
/// deployed), compared as the game does: the kind at +0, the name at +4.
pub(crate) unsafe fn move_blocked(entity: usize) -> bool {
    let Some(status) = MOVE_BLOCK_STATUS else {
        return false;
    };
    let list = std::ptr::read_unaligned((entity + status.list) as *const usize);
    let count = std::ptr::read_unaligned((entity + status.list + 8) as *const usize);
    if count == 0 || list == 0 || count > 512 {
        return false;
    }
    (0..count).any(|i| {
        let entry = list + i * status.entry;
        std::ptr::read_unaligned(entry as *const u32) == status.kind
            && std::slice::from_raw_parts((entry + 4) as *const u8, status.name.len())
                == status.name
    })
}
/// The cancel-recall event of a version that builds it inline
/// (`layout::CANCEL_RECALL_INLINE`; Beta 2), built the way the game builds
/// it: an entry appended with the game's own stop-event function, then
/// turned into tag 0 with a pointer at +8 to a payload `{ kind, 0, actor }`
/// from the process heap, which the game's allocator uses and frees from.
/// Same arguments as the game's function on other versions (&events,
/// actor). Nothing is appended when the payload cannot be allocated.
pub(crate) unsafe extern "system" fn push_inline_cancel(events: usize, actor: usize) {
    let Some(event) = CANCEL_RECALL_INLINE else {
        return;
    };
    let list = std::ptr::read_unaligned(events as *const usize);
    if list == 0 {
        return;
    }
    let heap = GetProcessHeap();
    if heap.is_null() {
        return;
    }
    let payload = HeapAlloc(heap, 0, 0x18) as *mut u64;
    if payload.is_null() {
        return;
    }
    payload.write_unaligned(event.kind);
    payload.add(1).write_unaligned(0);
    payload.add(2).write_unaligned(actor as u64);
    let stop: StopEventFn = std::mem::transmute(NOTIFY_STOP.load(Ordering::Acquire));
    // The list is (capacity, pointer, length).
    let before = std::ptr::read_unaligned((list + 0x10) as *const usize);
    stop(events, actor);
    let length = std::ptr::read_unaligned((list + 0x10) as *const usize);
    if length != before.wrapping_add(1) {
        HeapFree(heap, 0, payload as *mut c_void);
        return;
    }
    let entry = std::ptr::read_unaligned((list + 8) as *const usize) + (length - 1) * event.entry;
    std::ptr::write(entry as *mut u8, 0);
    std::ptr::write_unaligned((entry + 8) as *mut usize, payload as usize);
}
pub(crate) unsafe fn can_stop_action(entity: usize, action: usize) -> bool {
    if std::ptr::read_unaligned((entity + UNIT_KIND) as *const u32) != 15
        || std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize) != action
    {
        return false;
    }
    let count = std::ptr::read_unaligned((entity + UNIT_EFFECTS + 8) as *const usize);
    if count > 512 {
        return false;
    }
    let effects = std::ptr::read_unaligned((entity + UNIT_EFFECTS) as *const usize);
    if count != 0 && effects == 0 {
        return false;
    }
    // Preserve the native effect gate, including forced movement and CC.
    (0..count).all(|i| {
        let kind = std::ptr::read_unaligned((effects + i * 0x28) as *const u32);
        kind < 32 && (0x3b8u32 & (1u32 << kind)) != 0
    })
}
pub(crate) unsafe fn repeated_move(entity: usize, x: u64, y: u64, hold: bool) -> bool {
    !hold
        && can_stop_movement(entity)
        && std::ptr::read_unaligned((entity + UNIT_ACTION + 8) as *const u64) == x
        && std::ptr::read_unaligned((entity + UNIT_ACTION + 0x10) as *const u64) == y
}
pub(crate) unsafe fn stop_movement(
    entity: usize,
    actor: usize,
    events: usize,
    notify: StopEventFn,
) -> bool {
    if std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize) == 0 {
        return true;
    }
    if !can_stop_movement(entity) {
        return false;
    }
    notify(events, actor);
    std::ptr::write_unaligned((entity + UNIT_ACTION) as *mut usize, 0);
    true
}
pub(crate) unsafe fn stop_recall(
    entity: usize,
    actor: usize,
    events: usize,
    notify: StopEventFn,
) -> bool {
    if std::ptr::read_unaligned((entity + UNIT_KIND) as *const u32) != 15
        || std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize) != 1
    {
        return false;
    }
    notify(events, actor);
    std::ptr::write_unaligned((entity + UNIT_ACTION) as *mut usize, 0);
    true
}
pub(crate) unsafe fn cancel_recall(shared: &Shared, entity: usize, actor: usize, events: usize) {
    let notify: StopEventFn = std::mem::transmute(NOTIFY_CANCEL_RECALL.load(Ordering::Acquire));
    if stop_recall(entity, actor, events, notify) {
        shared.movement.observe_action(0, &shared.logger);
        shared.logger.write(&format!("RECALL NATIVE_CANCEL actor={actor} action=1->0; native return cancellation event emitted"));
    }
}
pub(crate) unsafe extern "system" fn move_hook(entity: usize, x: u64, y: u64, events: usize) {
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Move);
    let _profile = crate::perf::work(crate::perf::Work::MoveInclusive);
    crate::perf::hook(crate::perf::Hook::Move);
    let original: MoveFn = std::mem::transmute(ORIGINAL_MOVE.load(Ordering::Acquire));
    let Some(shared) = SHARED.get() else {
        original(entity, x, y, events);
        return;
    };
    let handled = catch_unwind(AssertUnwindSafe(|| {
        // A skill held during windup reaches this hook as a current-position
        // Move. An empty effect queue plus observed attack timing proves the
        // accepted attack is no longer pending; only its animation remains.
        let Some((key, actor)) = owned_entity(shared, entity) else {
            return false;
        };
        observe_owned_abilities(shared, entity, key, actor);
        // Reads the combat family's entity fields.
        if installed(family::COMBAT) && finish_attack_backswing(shared, key, actor, entity, events)
        {
            observe_owned_abilities(shared, entity, key, actor);
        }
        let Some(ticket) = take_stop_ticket(key, actor) else {
            return false;
        };
        if ticket.cancel_recall {
            cancel_recall(shared, entity, ticket.actor, events);
        }
        let action = std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize);
        // While the attack order waits for its cooldown the game used to get
        // an attack input, which it ignores. Keep the locked attack (wind-up
        // and backswing) just as untouched: this input does not reach it.
        if ticket.attack_wait && action == 3 {
            return true;
        }
        let goal = (
            std::ptr::read_unaligned((entity + UNIT_ACTION + 8) as *const u64),
            std::ptr::read_unaligned((entity + UNIT_ACTION + 0x10) as *const u64),
        );
        let position = (
            std::ptr::read_unaligned((entity + UNIT_POSITION) as *const u64),
            std::ptr::read_unaligned((entity + UNIT_POSITION + 8) as *const u64),
        );
        let repeated = repeated_move(entity, x, y, ticket.hold);
        shared.movement.trace_native_move(
            ticket.actor,
            position,
            action,
            (x, y),
            goal,
            repeated,
            &shared.logger,
        );
        if !ticket.hold {
            return repeated;
        }
        let actor = ticket.actor;
        let action = std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize);
        let notify: StopEventFn = std::mem::transmute(NOTIFY_STOP.load(Ordering::Acquire));
        let stopped = stop_movement(entity, actor, events, notify);
        if stopped && action == 2 {
            shared.logger.write(&format!(
                "MANUAL NATIVE_STOP actor={actor} action=2->0; native stop-animation event emitted"
            ));
        }
        stopped
    }))
    .unwrap_or_else(|_| {
        shared
            .timing
            .cancel("Movement stop adapter panic", &shared.logger);
        false
    });
    if !handled {
        original(entity, x, y, events);
    }
}
