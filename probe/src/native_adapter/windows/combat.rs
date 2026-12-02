//! Basic attacks, Q/W/R skills and skill aim: native hooks that observe
//! and steer the controlled athlete, plus ability state reads.
use super::*;

pub(crate) static ORIGINAL_AIM: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ORIGINAL_ATTACK: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ATTACK_TRACE: crate::attack_trace::AttackTrace =
    crate::attack_trace::AttackTrace::new();
pub(crate) static ORIGINAL_SKILLS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
pub(crate) type AttackFn = unsafe extern "system" fn(usize, usize, usize);
pub(crate) type AimFn = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize);
pub(crate) static PRESERVED_AIMS: AtomicUsize = AtomicUsize::new(0);
/// Read from the current SDK simulation borrow, not the previous consumer hook.
/// SDK entity_pos (2e16650) uses this shared-borrow +208 getter and these fields.
pub(crate) unsafe fn attack_ranges(
    state: usize,
    table: usize,
    actor: usize,
) -> Option<(u64, Option<u64>)> {
    let shared = SHARED.get()?;
    let base = family_base(family::COMBAT)?;
    owned_key(shared, actor)?;
    if state == 0
        || table == 0
        || std::ptr::read_unaligned(table as *const usize) < 0x50
        || std::ptr::read_unaligned((table + 0x48) as *const usize) != base + ENTITY_GETTER
    {
        return None;
    }
    let object = std::ptr::read_unaligned(state as *const usize);
    let vtable = std::ptr::read_unaligned((state + 8) as *const usize);
    if object == 0 || vtable == 0 {
        return None;
    }
    let get: unsafe extern "system" fn(usize, usize) -> usize =
        std::mem::transmute(std::ptr::read_unaligned((vtable + 0x208) as *const usize));
    let entity = get(object, actor);
    if entity == 0 || owned_entity(shared, entity).map(|(_, id)| id) != Some(actor) {
        return None;
    }
    let current = read_effect_metadata(entity, UNIT_ATTACK)?.range;
    let maximum = read_attack_maximum(entity, crate::acquisition::cap());
    Some((current, maximum))
}
/// The same fingerprinted AA descriptor used above: no new pointer or hook.
pub(crate) unsafe fn read_attack_maximum(entity: usize, cap: Option<u64>) -> Option<u64> {
    crate::acquisition::maximum(
        std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x10) as *const u64),
        std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x18) as *const u64),
        cap,
    )
}
pub(crate) unsafe fn manual_aim_words(
    shared: &Shared,
    actor: usize,
    target: usize,
) -> Option<(crate::native_timing::MatchKey, [usize; 3])> {
    let key = owned_key(shared, actor)?;
    if target == 0 || !target.is_multiple_of(8) {
        return None;
    }
    let words = std::ptr::read_unaligned(target as *const [usize; 3]);
    // Low dword is the tag; upper dword is enum padding.
    matches!(words[0] as u32, 1 | 2).then_some((key, words))
}
/// The native routine borrows the POD target only for this call. Run its
/// stat/RNG evaluation normally, but give it a copy for manual ground/direction
/// casts. The effect below the call still receives the original cursor aim.
pub(crate) unsafe fn evaluate_aim(
    original: AimFn,
    mut args: [usize; 7],
    preserve: bool,
) -> Option<[usize; 3]> {
    if !preserve {
        original(
            args[0], args[1], args[2], args[3], args[4], args[5], args[6],
        );
        return None;
    }
    let mut copy = std::ptr::read_unaligned(args[6] as *const [usize; 3]);
    args[6] = copy.as_mut_ptr() as usize;
    original(
        args[0], args[1], args[2], args[3], args[4], args[5], args[6],
    );
    Some(copy)
}
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "system" fn aim_hook(
    rng: usize,
    sim: usize,
    table: usize,
    navigation: usize,
    actor: usize,
    effect: usize,
    target: usize,
) {
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Aim);
    crate::perf::hook(crate::perf::Hook::Aim);
    let original: AimFn = std::mem::transmute(ORIGINAL_AIM.load(Ordering::Acquire));
    let manual = catch_unwind(AssertUnwindSafe(|| {
        let shared = SHARED.get()?;
        PATCHES.get()?;
        manual_aim_words(shared, actor, target)
    }))
    .unwrap_or(None);
    let corrected = evaluate_aim(
        original,
        [rng, sim, table, navigation, actor, effect, target],
        manual.is_some(),
    );
    if let (Some((key, before)), Some(corrected)) = (manual, corrected) {
        let count = PRESERVED_AIMS.fetch_add(1, Ordering::Relaxed) + 1;
        if (before[1..] != corrected[1..] || count <= 3) && SHARED.get().is_some() {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                SHARED.get().unwrap().logger.write(&format!(
                    "AIM PRESERVED actor={actor} key={key:?} kind={} cursor=({},{}) native_suggestion=({},{}) count={count}",
                    before[0] as u32, before[1] as i64, before[2] as i64,
                    corrected[1] as i64, corrected[2] as i64,
                ));
            }));
        }
    }
}
pub(crate) static ORIGINAL_CAST_RULE: AtomicUsize = AtomicUsize::new(0);
static CAST_RULES_SKIPPED: AtomicUsize = AtomicUsize::new(0);
pub(crate) type CastRuleFn = unsafe extern "system" fn(usize, usize, usize, usize, usize) -> u64;
/// The effect's name, borrowed for this call only.
pub(crate) unsafe fn effect_name<'a>(
    rule: &crate::native_adapter::CastRule,
    effect: usize,
) -> Option<&'a [u8]> {
    if effect == 0 {
        return None;
    }
    let name = std::ptr::read_unaligned((effect + rule.name_ptr) as *const usize);
    let len = std::ptr::read_unaligned((effect + rule.name_len) as *const usize);
    (name != 0 && (1..=64).contains(&len))
        .then(|| std::slice::from_raw_parts(name as *const u8, len))
}
/// The game's per-champion cast rules (`layout::CAST_RULE`): the
/// controlled athlete passes them, except the rules the table keeps; every
/// other unit, and anything this cannot read, gets the game's answer.
pub(crate) unsafe extern "system" fn cast_rule_hook(
    effect: usize,
    world: usize,
    context: usize,
    caster: usize,
    target: usize,
) -> u64 {
    let skip = catch_unwind(AssertUnwindSafe(|| {
        let rule = CAST_RULE?;
        let shared = SHARED.get()?;
        PATCHES.get()?;
        if caster == 0 {
            return None;
        }
        owned_entity(shared, caster)?;
        let name = effect_name(&rule, effect)?;
        if rule.kept.iter().any(|kept| kept.as_bytes() == name) {
            return None;
        }
        let count = CAST_RULES_SKIPPED.fetch_add(1, Ordering::Relaxed) + 1;
        if count <= 30 {
            shared.logger.write(&format!(
                "CAST RULE SKIPPED effect={} count={count}",
                String::from_utf8_lossy(name)
            ));
        }
        Some(())
    }))
    .unwrap_or(None);
    if skip.is_some() {
        return 1;
    }
    let original: CastRuleFn = std::mem::transmute(ORIGINAL_CAST_RULE.load(Ordering::Acquire));
    original(effect, world, context, caster, target)
}
/// Copy scalar state from the live worker only; never retain native objects.
pub(crate) unsafe fn observe_owned_abilities(
    shared: &Shared,
    entity: usize,
    key: crate::native_timing::MatchKey,
    actor: usize,
) -> bool {
    if owned_entity(shared, entity) != Some((key, actor)) {
        return false;
    }
    let _profile = crate::perf::work(crate::perf::Work::OwnedAbilities);
    if crate::logging::verbose() {
        for line in ATTACK_TRACE.sample(key, actor, attack_snapshot(entity)) {
            shared.logger.write(&line);
        }
    }
    // Use the same borrowed state for readiness and the native action/count
    // snapshot, including immediately after a consumer spends cooldown.
    shared.abilities.observe_actor(
        key,
        Some(actor),
        Some((
            std::ptr::read_unaligned((entity + UNIT_POSITION) as *const u64),
            std::ptr::read_unaligned((entity + UNIT_POSITION + 8) as *const u64),
        )),
        [1, 2, 3]
            .map(|i| std::ptr::read_unaligned((entity + UNIT_COOLDOWNS + 8 * i) as *const usize)),
    );
    shared.abilities.observe_level(
        key,
        actor,
        std::ptr::read_unaligned((entity + UNIT_LEVEL) as *const usize),
    );
    let metadata = read_ability_metadata(entity);
    shared
        .abilities
        .observe_metadata(key, actor, metadata, &shared.logger);
    log_skill_checks(shared, entity, key, actor);
    if let Some(base) =
        family_base(family::COMBAT).filter(|_| shared.abilities.geometry_due(key, actor))
    {
        // What the live reader reads, in research builds only: the preview
        // where the table has no entry, and the comparison below.
        #[cfg(feature = "research")]
        let live = super::research::live_geometry(entity, &metadata);
        #[cfg(not(feature = "research"))]
        let live: [crate::skill_preview::Geometry; 3] = Default::default();
        // Step 4 of the preview plan: the shipped table, sized by the game's
        // numbers by name (stage B, 1.5.0-dev17).
        let champion = shared.abilities.champion(key, actor);
        let stack =
            std::ptr::read_unaligned((entity + super::skill_numbers::ENTITY_STACK) as *const usize)
                .min(64);
        let geometry = std::array::from_fn(|slot| {
            // No cast data (a passive, or not readable): nothing, as before.
            let Some(name) = champion.as_deref().filter(|_| metadata[slot].is_some()) else {
                return live[slot].clone();
            };
            let names = crate::preview_table::names(name, slot);
            let numbers = if metadata[slot].is_some() && !names.is_empty() {
                super::skill_numbers::named(shared, (key, actor), entity, base, slot, name, &names)
            } else {
                None
            };
            let now = crate::preview_table::Live {
                numbers: numbers.as_ref(),
                cast_range: metadata[slot].map(|d| d.range as f32 / 1000.),
                stack,
            };
            match crate::preview_table::geometry(name, slot, &now) {
                Some(table) => {
                    // Once the numbers are read: before that the table uses
                    // its recorded values, which an edit may have changed.
                    #[cfg(feature = "research")]
                    if numbers.is_some() {
                        super::research::compare(
                            shared,
                            (key, actor),
                            name,
                            slot,
                            &table,
                            &live[slot],
                        );
                    }
                    table
                }
                None => live[slot].clone(),
            }
        });
        shared
            .abilities
            .observe_geometry(key, actor, geometry, &shared.logger);
    }
    // Charges come from the game's own cooldown read (simulation.rs).
    shared.abilities.observe_native(
        key,
        actor,
        std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize),
    );
    shared.movement.observe_action(
        std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize),
        &shared.logger,
    );
    shared.movement.observe_attack_range(
        key,
        read_effect_metadata(entity, UNIT_ATTACK)
            .map(|d| d.range)
            .filter(|r| *r > 0),
        &shared.logger,
    );
    // The reach ring (Bombardier Q) shows the range after the cast: the
    // deployed status the game's move checks says the extra is applied.
    crate::skill_preview::set_reach_active(super::movement::move_blocked(entity));
    true
}
/// Diagnostic (1.7.14-dev4, 0.8.0 only): where each of Q/W/R's own cast
/// check lives, as offsets in the executable, once per controlled champion.
/// Goblin's W and R are refused by a check of their own; this names it.
/// Reads two words of the game's static tables; changes nothing.
unsafe fn log_skill_checks(
    shared: &Shared,
    entity: usize,
    key: crate::native_timing::MatchKey,
    actor: usize,
) {
    static LOGGED: std::sync::Mutex<Option<(crate::native_timing::MatchKey, usize)>> =
        std::sync::Mutex::new(None);
    let Some(slots) = UNIT_SKILL_CHECKS else {
        return;
    };
    let Some(base) = family_base(family::COMBAT) else {
        return;
    };
    match LOGGED.lock() {
        Ok(mut last) if *last != Some((key, actor)) => *last = Some((key, actor)),
        _ => return,
    }
    // The executable's mapped size, from its own header.
    let header = base + std::ptr::read_unaligned((base + 0x3c) as *const u32) as usize;
    let size = std::ptr::read_unaligned((header + 0x50) as *const u32) as usize;
    let inside = |address: usize| address >= base && address < base + size;
    let mut line = format!("SKILL CHECK DIAGNOSTIC actor={actor}");
    for (name, slot) in ["Q", "W", "R"].iter().zip(slots) {
        let vtable = std::ptr::read_unaligned((entity + slot + 8) as *const usize);
        let check = (inside(vtable) && inside(vtable + SKILL_CHECK_METHOD + 8))
            .then(|| std::ptr::read_unaligned((vtable + SKILL_CHECK_METHOD) as *const usize));
        line.push_str(&format!(
            " {name}: vtable={} check={}",
            rva(base, inside, vtable),
            check.map_or("unreadable".into(), |c| rva(base, inside, c))
        ));
    }
    shared.logger.write(&line);
}
fn rva(base: usize, inside: impl Fn(usize) -> bool, address: usize) -> String {
    if inside(address) {
        format!("{:#x}", address - base)
    } else {
        "outside".into()
    }
}
pub(crate) unsafe fn read_ability_metadata(
    entity: usize,
) -> [Option<crate::abilities::Descriptor>; 3] {
    [0, 1, 2].map(|i| read_effect_metadata(entity, UNIT_SKILLS + UNIT_SKILL_STRIDE * i))
}
pub(crate) unsafe fn read_effect_metadata(
    entity: usize,
    offset: usize,
) -> Option<crate::abilities::Descriptor> {
    let level = std::ptr::read_unaligned((entity + UNIT_LEVEL) as *const u64);
    let bonus = std::ptr::read_unaligned((entity + UNIT_LEVEL_BONUS) as *const u64);
    let data = entity + offset;
    let casting = std::ptr::read_unaligned((data + 0x30) as *const u32);
    if casting > 3 {
        return None;
    }
    crate::abilities::Descriptor::from_fields(
        casting,
        std::ptr::read_unaligned((data + 0x28) as *const u32),
        std::ptr::read_unaligned((data + 0x10) as *const u64),
        std::ptr::read_unaligned((data + 0x18) as *const u64),
        level,
        bonus,
    )
}
pub(crate) unsafe extern "system" fn attack_hook(entity: usize, input: usize, events: usize) {
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Attack);
    attack_hook_from("input", entity, input, events);
}
pub(crate) unsafe extern "system" fn auto_attack_hook(entity: usize, input: usize, events: usize) {
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Attack);
    attack_hook_from("native-auto", entity, input, events);
}
pub(crate) unsafe fn attack_hook_from(source: &str, entity: usize, input: usize, events: usize) {
    let _profile = crate::perf::work(crate::perf::Work::AttackInclusive);
    crate::perf::hook(crate::perf::Hook::Attack);
    // Research builds only: the effect-tree inventory, the shape table and
    // the skill numbers of every champion (`research.rs`).
    #[cfg(feature = "research")]
    if let Some(shared) = SHARED.get() {
        super::research::observe(shared, entity);
    }
    let original: AttackFn = std::mem::transmute(ORIGINAL_ATTACK.load(Ordering::Acquire));
    let selected = SHARED.get().and_then(|shared| {
        catch_unwind(AssertUnwindSafe(|| {
            let (key, actor) = owned_entity(shared, entity)?;
            observe_owned_abilities(shared, entity, key, actor);
            if let Some(ticket) = (source == "input")
                .then(|| take_stop_ticket(key, actor))
                .flatten()
            {
                // The attack itself is never preceded by a stop: whether the
                // champion stands is the game's own attack deciding.
                if ticket.cancel_recall {
                    cancel_recall(shared, entity, actor, events);
                }
            }
            Some((
                shared,
                key,
                actor,
                std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize),
                std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize),
                attack_snapshot(entity),
            ))
        }))
        .unwrap_or_else(|_| {
            shared
                .timing
                .cancel("Ability observation adapter panic", &shared.logger);
            None
        })
    });
    original(entity, input, events);
    if let Some((shared, key, actor, previous_len, before_cooldown, before)) = selected {
        let after = attack_snapshot(entity);
        if after.cooldown > before_cooldown && crate::logging::verbose() {
            let start = crate::attack_trace::Start {
                before,
                after,
                kind: std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x2c) as *const u32),
                start_timing: (std::ptr::read_unaligned(
                    (entity + UNIT_ATTACK + 0x30) as *const i32,
                ) != -1)
                    .then(|| std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x20) as *const u64)),
                speed: std::ptr::read_unaligned((entity + UNIT_ATTACK_SPEED) as *const i32),
                queued_delay: queued_attack_delay(entity, previous_len),
            };
            for line in ATTACK_TRACE.start(key, actor, source, start) {
                shared.logger.write(&line);
            }
        }
        if let Some(hit) = locked_attack_hit_tick(entity, previous_len) {
            let cooldown = std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize);
            shared
                .abilities
                .observe_attack_started(key, actor, hit, cooldown);
            shared.logger.write(&format!("ATTACK START source={source} actor={actor} branch=locked hit_tick={hit} cooldown={cooldown}; release allowed only after the hit tick"));
        } else if std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize)
            > before_cooldown
        {
            shared.logger.write(&format!("ATTACK OBSERVED source={source} actor={actor} pending-effect-unconfirmed; preserving native animation"));
        }
        if let Some(locks) = started_attack_locks(entity, previous_len, before_cooldown) {
            shared
                .movement
                .observe_attack_kind(key, actor, locks, &shared.logger);
        }
        observe_owned_abilities(shared, entity, key, actor);
    }
}
/// Whether the basic attack this call started locked the champion in place
/// (action 3: Ninja) or left him free to move with the effect queued (Gunner).
/// None when no attack started or the outcome is neither: an ignored call is
/// not evidence.
pub(crate) unsafe fn started_attack_locks(
    entity: usize,
    previous_len: usize,
    before_cooldown: usize,
) -> Option<bool> {
    if std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize) <= before_cooldown {
        return None;
    }
    if std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize) == 3 {
        return Some(true);
    }
    queued_attack_delay(entity, previous_len).map(|_| false)
}
/// Hit tick of a BaseAttack that locked action 3 in this call. The native
/// consumer either locks action 3 without a queue entry or queues a delayed
/// effect without locking (0.50 trace: Ninja locked, Gunner queued). The
/// locked hit is the declared start timing (+4a8, present unless +4b8 is
/// -1) scaled by the action's attack-speed factor (+80 = 100 + bonus).
/// Release later requires elapsed (+78) strictly beyond this tick.
pub(crate) unsafe fn locked_attack_hit_tick(entity: usize, previous_len: usize) -> Option<usize> {
    if std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize) != 3
        || std::ptr::read_unaligned((entity + UNIT_ACTION + 8) as *const usize) != 0
        || std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize) != previous_len
        || std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x2c) as *const u32) != 0
        || std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x30) as *const i32) == -1
    {
        return None;
    }
    let start = std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x20) as *const usize);
    let factor = std::ptr::read_unaligned((entity + UNIT_ACTION + 0x10) as *const usize);
    if !(1..=10_000).contains(&factor) || start > 3600 {
        return None;
    }
    let hit = start * 100 / factor;
    (hit < 3600).then_some(hit)
}
/// Delay of the entry appended by this call, if exactly one was appended.
pub(crate) unsafe fn queued_attack_delay(entity: usize, previous_len: usize) -> Option<usize> {
    let ptr = std::ptr::read_unaligned((entity + UNIT_QUEUE + 8) as *const usize);
    let cap = std::ptr::read_unaligned((entity + UNIT_QUEUE) as *const usize);
    let len = std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize);
    if ptr == 0
        || !ptr.is_multiple_of(8)
        || cap > 4096
        || len > cap
        || len != previous_len.checked_add(1)?
    {
        return None;
    }
    let delay = std::ptr::read_unaligned((ptr + previous_len * 0x38 + 0x10) as *const usize);
    (delay < 3600).then_some(delay)
}
/// Scalar copies only: action tag, its two payload words, pending-effect
/// queue length and attack cooldown (0.6.3 EntityData layout).
pub(crate) unsafe fn attack_snapshot(entity: usize) -> crate::attack_trace::Snapshot {
    crate::attack_trace::Snapshot {
        action: std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize),
        elapsed: std::ptr::read_unaligned((entity + UNIT_ACTION + 8) as *const usize),
        counter: std::ptr::read_unaligned((entity + UNIT_ACTION + 0x10) as *const usize),
        queue: std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize),
        cooldown: std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize),
    }
}

pub(crate) unsafe fn skill_hook(slot: usize, entity: usize, input: usize, events: usize) {
    let _profile = crate::perf::work(crate::perf::Work::SkillInclusive);
    let original: AttackFn = std::mem::transmute(ORIGINAL_SKILLS[slot].load(Ordering::Acquire));
    let selected = catch_unwind(AssertUnwindSafe(|| {
        SHARED.get().and_then(|shared| {
            let (key, actor) = owned_entity(shared, entity)?;
            observe_owned_abilities(shared, entity, key, actor);
            Some((shared, key, actor))
        })
    }))
    .unwrap_or(None);
    let offset = UNIT_COOLDOWNS + 8 * (slot + 1);
    let trace = selected
        .and_then(|(shared, _, _)| {
            shared
                .abilities
                .trace_point_stamp(slot)
                .filter(|_| shared.timing.permit_native_trace())
        })
        .map(|stamp| {
            let words = std::array::from_fn::<_, 3, _>(|i| {
                std::ptr::read_unaligned((input + i * 8) as *const u64)
            });
            let length = std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize);
            (stamp.id, words, length)
        });
    let before = selected.map(|_| std::ptr::read_unaligned((entity + offset) as *const usize));
    original(entity, input, events);
    if let (Some((shared, key, actor)), Some(before)) = (selected, before) {
        if catch_unwind(AssertUnwindSafe(|| {
            if let Some((trace_id, words, previous_len)) = trace {
                let ptr = std::ptr::read_unaligned((entity + UNIT_QUEUE + 8) as *const usize);
                let cap = std::ptr::read_unaligned((entity + UNIT_QUEUE) as *const usize);
                let len = std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize);
                let queued = (ptr != 0 && ptr.is_multiple_of(8) && cap <= 4096 && len <= cap && len == previous_len + 1)
                    .then(|| std::array::from_fn::<_, 3, _>(|i| std::ptr::read_unaligned((ptr + previous_len * 0x38 + 0x20 + i * 8) as *const u64)));
                shared.logger.write(&format!("ABILITY NATIVE_AIM trace_id={trace_id} slot={slot} actor={actor} input_words={words:?} queued_words={queued:?} queue_before={previous_len} queue_after={len}; queued intent, not projectile trajectory"));
            }
            let after = std::ptr::read_unaligned((entity + offset) as *const usize);
            let action = std::ptr::read_unaligned((entity + UNIT_ACTION) as *const usize);
            shared.abilities.acknowledge_native(
                key,
                actor,
                slot,
                after > before,
                action,
                &shared.logger,
            );
            observe_owned_abilities(shared, entity, key, actor);
        }))
        .is_err()
        {
            shared
                .timing
                .cancel("Native skill acknowledgement panic", &shared.logger);
        }
    }
}
pub(crate) unsafe extern "system" fn skill_q_hook(entity: usize, input: usize, events: usize) {
    crate::perf::hook(crate::perf::Hook::Skill);
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Skill);
    skill_hook(0, entity, input, events);
}
pub(crate) unsafe extern "system" fn skill_w_hook(entity: usize, input: usize, events: usize) {
    crate::perf::hook(crate::perf::Hook::Skill);
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Skill);
    skill_hook(1, entity, input, events);
}
pub(crate) unsafe extern "system" fn skill_r_hook(entity: usize, input: usize, events: usize) {
    crate::perf::hook(crate::perf::Hook::Skill);
    let _watch = crate::worker_watch::hook(crate::worker_watch::Step::Skill);
    skill_hook(2, entity, input, events);
}

pub(crate) unsafe fn finish_attack_backswing(
    shared: &Shared,
    key: crate::native_timing::MatchKey,
    actor: usize,
    entity: usize,
    events: usize,
) -> bool {
    if !can_stop_action(entity, 3)
        || std::ptr::read_unaligned((entity + UNIT_ATTACK + 0x2c) as *const u32) != 0 // BaseAttack only
        || std::ptr::read_unaligned((entity + UNIT_QUEUE + 0x10) as *const usize) != 0
    {
        return false;
    }
    // Player preference (Settings > Combat & casting > Attacks).
    if crate::settings::option("attack_cancel") != 1. {
        return false;
    }
    let elapsed = std::ptr::read_unaligned((entity + UNIT_ACTION + 8) as *const usize);
    let cooldown = std::ptr::read_unaligned((entity + UNIT_COOLDOWNS) as *const usize);
    let reason = if shared
        .abilities
        .attack_interrupt(key, actor, elapsed, cooldown)
    {
        "buffered-skill"
    } else if shared
        .abilities
        .committed_attack_start(key, actor, elapsed, cooldown)
        .is_some_and(|start| shared.movement.manual_release_after(start))
    {
        "manual-move-or-stop"
    } else {
        return false;
    };
    let notify: StopEventFn = std::mem::transmute(NOTIFY_STOP.load(Ordering::Acquire));
    notify(events, actor);
    std::ptr::write_unaligned((entity + UNIT_ACTION) as *mut usize, 0);
    shared.logger.write(&format!("ATTACK COMMITTED_INTERRUPT actor={actor} reason={reason} elapsed={elapsed} cooldown={cooldown}; hit tick passed, empty pending queue, animation released, cooldown retained"));
    true
}
