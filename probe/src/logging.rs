//! Log detail levels. Every log line is classified by its leading tag, so the
//! level is decided here in one place and call sites stay plain
//! `logger.write(..)`. A new tag counts as Normal until it is listed below.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Install, fingerprint and release results, fail-closed shop decisions,
    /// and anything reporting a failure or panic. Always written.
    Safety = 0,
    /// Session, settings, shop and UI events used when testing a build.
    Normal = 1,
    /// Per-click, per-move and per-second traces and measurements.
    Verbose = 2,
}

/// Lines starting with one of these are always written.
const SAFETY: &[&str] = &[
    "INIT ",
    "TIMING ",
    "LOG ",
    "NATIVE install",
    "NATIVE CONFIG",
    "NATIVE RELEASE",
    "NATIVE PATCH_READBACK",
    "SHOP MODE",
    "SHOP UNEXPECTED",
    "SHOP ANCHOR",
    "SHOP HOOKS",
    "CURSOR native",
    "CURSOR window",
    "WORKER STALL",
    "WORKER RESUMED",
    "WORKER ENDED",
    // AI control and the game's speed buttons (1.5.1-dev2): entering AI
    // control, and each retake's gap (F11 at a speed above 1x).
    "SESSION AI control",
    "SESSION spectator start",
    "SPECTATOR take_control",
    "SPECTATOR drained",
];
/// Lines starting with one of these are written only at Verbose.
const VERBOSE: &[&str] = &[
    "STATRULE collision site=",
    "STATRULE gate site=",
    "ABILITY AIMING",
    "ABILITY CANCEL",
    "ABILITY CHARGES",
    "ABILITY CONFIRM",
    "ABILITY EXECUTED",
    "ABILITY NATIVE_AIM",
    "ABILITY NATIVE_METADATA",
    "ABILITY PRESS",
    "ABILITY RESULT",
    "ABILITY WAIT",
    "AIM PRESERVED",
    "ATTACK ",
    "CAMERA WHEEL",
    // Successful Q/W/R presses (the author, 2026-10-21: split by outcome);
    // denied, refused, cancelled and dropped presses stay at Normal.
    "CAST TIMING Q outcome=cast",
    "CAST TIMING W outcome=cast",
    "CAST TIMING R outcome=cast",
    "CAMERA Y",
    "CONTROL DIAGNOSTIC",
    "CURSOR HANDBACK",
    "CURSOR TRACE",
    "DISPLAY ",
    "HUD TOOLTIP",
    "INPUT TRACE",
    "KEY ",
    "MANUAL ATTACK_MOVE",
    "MANUAL CLICK",
    "MANUAL MOVE",
    "MANUAL NATIVE_STOP",
    "MANUAL input",
    "MOVEMENT STEERING ",
    "MOVEMENT TRACE",
    "NATIVE HOOK_ENTRY",
    "NATIVE ITEM_TEXT_TEXT",
    "NATIVE SPECTATOR_KEY",
    "NATIVE STACK",
    "NATIVE TOOLTIP_TEXT",
    "NATIVE TRAFFIC",
    "NAVIGATION ",
    "OUTLINE ",
    "PACING ",
    "PATCH FIELDS",
    "PERF ",
    // The pings' per-second watch, the roster re-read at each death and
    // respawn, and each AI's view of a call (1.7.13-dev4). Superseded
    // 2026-12-02: Normal, as unlisted tags are, a fifth of a Normal log.
    "PING watch",
    "PING map roster",
    "PING map owner",
    "PING view",
    "PLAYBACK ",
    "PLAYER HUD",
    "POINTER ",
    // Skill preview research (1.5.0-dev20 audit): start-up and per-match
    // diagnostics, and the research build's recording traces. The shape
    // table is written whatever the level; tools/audit_previews.py needs
    // Verbose.
    "PREVIEW BASE",
    "PREVIEW COVERAGE",
    "PREVIEW DECLARED",
    "PREVIEW FILE",
    "PREVIEW GEOMETRY",
    "PREVIEW ROSTER",
    "PREVIEW TREE",
    "PREVIEW declared_slots",
    "PURCHASE TRACE",
    "RECALL NATIVE",
    "RECALL PRESS",
    "ROSTER ",
    "SHAPE NUMBERS",
    "SHAPE RECORD",
    "SHOP HOOK PROOF",
    // Every purchase by all ten champions.
    "SHOP PURCHASE",
    "SIM ",
    // AI control: the raw playback fields on each change, and the 10 s
    // playback window (the 1.5.1-dev1 diagnostic).
    "SPECTATOR fields",
    "SPECTATOR multiplier=",
    "SPRITE PICKING",
    // The stats panel's raw numbers every 10 s (an investigation, backlog item 5).
    "STATS own raw",
    "TEAM STATUS",
];

pub fn level_of(line: &str) -> Level {
    if SAFETY.iter().any(|p| line.starts_with(p))
        || ["panic", "failed", "failure"].iter().any(|w| {
            line.as_bytes()
                .windows(w.len())
                .any(|part| part.eq_ignore_ascii_case(w.as_bytes()))
        })
    {
        Level::Safety
    } else if VERBOSE.iter().any(|p| line.starts_with(p)) {
        Level::Verbose
    } else {
        Level::Normal
    }
}

/// The chosen level (Settings › Interface › Debug › Log detail).
// Tests see every line (they assert on traces).
static CHOSEN: AtomicU8 = AtomicU8::new(if cfg!(test) {
    Level::Verbose as u8
} else {
    Level::Normal as u8
});
pub fn set(setting: f64) {
    let level = match setting.round() as i64 {
        0 => Level::Safety,
        2 => Level::Verbose,
        _ => Level::Normal,
    };
    CHOSEN.store(level as u8, Ordering::Relaxed);
}
pub fn enabled(line: &str) -> bool {
    if line.starts_with("PERF ") && crate::perf::capture_enabled() {
        return true;
    }
    level_of(line) as u8 <= CHOSEN.load(Ordering::Relaxed)
}
pub fn verbose() -> bool {
    CHOSEN.load(Ordering::Relaxed) >= Level::Verbose as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every first word a log line in `probe/src` starts with, reviewed for
    /// its level (1.7.13-dev4). A few are not log tags (texts, tests).
    const REVIEWED: &[&str] = &[
        "ABILITY",
        "ACQUISITION",
        "AIM",
        "ATTACK",
        "BATTLEFIELD",
        "BUILDS",
        "CAMERA",
        "CAST",
        "CHAMPION_ONLY",
        "CHEAT",
        "CLIENT",
        "CONTROL",
        "CONTROLS",
        "CURSOR",
        "DECK",
        "DISPLAY",
        "DRAW",
        "EMOTE",
        "EXP",
        "FINAL",
        "GOLD",
        "HUD",
        "INIT",
        "INPUT",
        "INVENTORY",
        "KEY",
        "LANGUAGE",
        "LEVEL",
        "LOG",
        "MANUAL",
        "MAP",
        "MATCH",
        "MINIMAP",
        "MOVEMENT",
        "NATIVE",
        "NAVIGATION",
        "OUTLINE",
        "PACING",
        "PANIC",
        "PATCH",
        "PERF",
        "PING",
        "PLAYBACK",
        "PLAYER",
        "PNG",
        "POINTER",
        "PRACTICE",
        "PREVIEW",
        "PURCHASE",
        "RATING",
        "RECALL",
        "RESULT",
        "RIP",
        "ROSTER",
        "SCORE",
        "SCREEN",
        "SDK",
        "SERIES",
        "SESSION",
        "SETTINGS",
        "SHAPE",
        "SHOP",
        "SIGNAL",
        "SIM",
        // Normal: once per controlled champion (1.7.14-dev4 diagnostic).
        "SKILL",
        "SOMETHING",
        "SOUND",
        "SPECTATOR",
        "SPRITE",
        "STATE",
        "STATRULE",
        "STATS",
        "STRATEGY",
        "TAB",
        "TEAM",
        "TIMING",
        "UPGRADE",
        "VISION",
        "WORKER",
        "YOUR",
    ];
    /// A new kind of log line gets a level on purpose: a first word nobody
    /// reviewed fails here. Add it to `SAFETY` or `VERBOSE` (or leave it at
    /// Normal), then to `REVIEWED`. New lines under a reviewed word are not
    /// caught.
    #[test]
    fn every_log_tag_was_given_a_level_on_purpose() {
        let pattern = |text: &str| {
            let mut found = Vec::new();
            let bytes = text.as_bytes();
            for (i, _) in text.match_indices('"') {
                let rest = &bytes[i + 1..];
                let word: Vec<u8> = rest
                    .iter()
                    .copied()
                    .take_while(|b| b.is_ascii_uppercase() || *b == b'_')
                    .collect();
                let next = rest.get(word.len() + 1).copied().unwrap_or(0);
                if word.len() >= 3
                    && word[0].is_ascii_uppercase()
                    && rest.get(word.len()) == Some(&b' ')
                    && (next.is_ascii_alphabetic() || next == b'{')
                {
                    found.push(String::from_utf8(word).unwrap());
                }
            }
            found
        };
        let mut unknown = std::collections::BTreeSet::new();
        let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for word in pattern(&text) {
                        if !REVIEWED.contains(&word.as_str()) {
                            unknown.insert(word);
                        }
                    }
                }
            }
        }
        assert!(
            unknown.is_empty(),
            "log tags with no level chosen: {unknown:?}"
        );
    }
    #[test]
    fn lines_are_classified_by_their_tag_and_failures_always_pass() {
        assert_eq!(level_of("NATIVE RELEASE reason=F12"), Level::Safety);
        // AI control and the speed buttons (1.5.1-dev2): entry and the
        // retake gap at every level, the field and window lines at Verbose.
        for line in [
            "SESSION AI control; same match/player retained; the game's speed buttons are followed; F11 reclaims control at 1x",
            "SESSION spectator start; no preparation hold; the game's speed buttons are followed; F11 takes control at 1x",
            "SPECTATOR take_control multiplier=3 lead 3 -> 1 queue=1",
            "SPECTATOR drained lead 3 -> 1 queue=1 after 1 frames",
        ] {
            assert_eq!(level_of(line), Level::Safety, "{line}");
        }
        for line in [
            "SPECTATOR fields sync=0 mode=0 speed=3 paused=0 multiplier=3 lead=3",
            "SPECTATOR multiplier=3.00 ticks_per_frame=3.00 queue=2.00 worker_wait_pct=92 frames=600 window_s=10.0 lead=3 frame_lead=1",
        ] {
            assert_eq!(level_of(line), Level::Verbose, "{line}");
        }
        assert_eq!(level_of("SESSION Pause"), Level::Normal);
        assert_eq!(level_of("SHOP MODE first decision"), Level::Safety);
        assert_eq!(level_of("MANUAL CLICK player=2"), Level::Verbose);
        assert_eq!(level_of("MOVEMENT STEERING actor=20"), Level::Verbose);
        // A rejection warning is not the per-step steering trace.
        assert_eq!(level_of("MOVEMENT STEERING_REJECT actor=20"), Level::Normal);
        assert_eq!(level_of("SHOP STATE queue=[]"), Level::Normal);
        assert_eq!(level_of("SHOP UI spawn failed"), Level::Safety);
        assert_eq!(level_of("Worker adapter panic"), Level::Safety);
        assert_eq!(level_of("SOMETHING NEW from a modder"), Level::Normal);
        // The 1.5.0-dev20 audit: per-press, per-purchase and research traces
        // are Verbose; refusals and once-per-match preview lines stay Normal.
        for line in [
            "CAST TIMING Q outcome=cast target=cursor",
            "CAST TIMING R outcome=cast press_action=2",
            "ABILITY CANCEL R reason=newer-skill",
            "SHOP PURCHASE tick=3 player=0",
            "STATS own raw attack=100",
            "PREVIEW FILE champion=amazon",
            "PREVIEW TREE viewed=false",
            "SHAPE NUMBERS champion=amazon",
            "PATCH FIELDS champion=amazon",
            // Each reaction gate's per-shot line; the first-fire line stays Normal.
            "STATRULE gate site=0xfa1d2c caster=3 A=80 D=30",
            "PING watch n=7 t=720 up=1 enemies=3 | 0 hp=80",
            "PING map roster player=0 side=0 lane=0 entity=18 controlled=no",
            "PING map owner team=1 index=2 entity=25",
            "PING view n=7 t=11 side=1 index=2",
        ] {
            assert_eq!(level_of(line), Level::Verbose, "{line}");
        }
        for line in [
            "ABILITY REJECTED W reason=native-consumer-did-not-spend-cooldown",
            "CAST TIMING W outcome=denied reason=on-cooldown",
            "CAST TIMING W outcome=refused reason=native-consumer-did-not-spend-cooldown",
            "CAST TIMING Q outcome=cancelled reason=right-click",
            "PREVIEW NAMES champion=hammerer slot=W read 1 of 1",
            "PREVIEW TABLE champions=96",
            "PREVIEW COMPARE champion=hammerer slot=W",
            "SHOP STATE queue=[]",
            "STATRULE installed sites=35 at the title screen",
            "STATRULE gate: first reaction of athlete 3 gated at 12 ticks (game 9)",
            "PING n=4 slot=defend_here pit=Serpen",
            "PING call n=11 team=0 brain=0 t=17305 committed pit=serpen",
            "PING walk n=24 to=0 end why=enemy ticks=147",
        ] {
            assert_eq!(level_of(line), Level::Normal, "{line}");
        }
    }
}
