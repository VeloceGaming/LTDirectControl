//! Game 0.7.3 (its Steam update of 2026-11-18), carried from 0.7.2 by
//! tools/draft_version.py, a function map seeded by panic locations, and by
//! hand (docs/migration-0.7.3.md, 1.7.5-dev6): every family, each value read
//! again from the 0.7.3 executable. The explanations below were carried with
//! the values; addresses they name in the text may be an older version's.
//!
//! STAT CENSUS 40 sites: 0 filled from the census, 4 with fields re-derived from the new code, 0 not of their kind, 0 without an address
//! STAT CENSUS Collision: 10 in the executable, 10 drafted
//! STAT CENSUS FlooredCollision: 11 in the executable, 11 drafted
//! STAT CENSUS AccuracyProducer: 8 in the executable, 8 drafted
//! STAT CENSUS DodgingProducer: 1 in the executable, 1 drafted
//! STAT CENSUS reaction gates replaced at the end: 0 drafted; gate-shaped in the executable (not all read Accuracy, never filled in): none
//! STAT CENSUS reaction gates rolled in a band: 5 drafted; gate-shaped in the executable (not all read Accuracy, never filled in): 0xff6cbd, 0xff9cd2, 0xffa0f2, 0x101919c, 0x104537e
//! STAT CENSUS 1 other Dodging subtractions (neither shape; check they are not hit tests): 0x11699ec
//!
//! Game 0.7.2: where the athlete stat rules act (see `crate::athlete_rules`,
//! "Athlete stat rules" in docs/migration-0.6.5.md and
//! docs/migration-0.7.0.md). Every site replaces whole instructions that are
//! position independent; the hook replays them and then lets the rules
//! adjust registers or one frame slot. The verifier
//! (tools/verify_native_profile.py) decodes each site and checks the
//! registers and offsets written here against the executable.
//!
//! Carried from 0.7.1 on 2026-11-14 (docs/migration-0.7.2.md section 7):
//! each site read in the 0.7.2 code and its fields derived from it by
//! tools/verify_stat_sites.py. As on 0.7.1: 10 hit tests, 11 floored hit
//! tests, 1 Dodging producer, 5 band gates. The Accuracy producers changed:
//! six for projectile shots (one on 0.7.1; the value kept in a register,
//! `Output::Register`) and two for entity shots sharing one frame slot.
use crate::athlete_rules::{Caster, Dodging, Kind, Output, Register as R, Site, Source};

/// Offset of the caster's actor id inside a projectile object.
pub(crate) const STAT_PROJECTILE_CASTER: usize = 0xf8;
/// Offset of the actor id inside a champion entity.
pub(crate) const STAT_ENTITY_ID: usize = 0x5b8;
/// Offset of the per-player seed the reaction gates mix into their hash.
pub(crate) const STAT_PLAYER_SEED: usize = 0x818;
/// Offset of the derived Dodging term inside an entity (Dodging x 200).
pub(crate) const STAT_DERIVED_DODGING: usize = 0x6a0;
/// The factor of that term: 200 (the Dodging producer's `imul`).
pub(crate) const STAT_DODGING_FACTOR: usize = 0xc8;
/// Offset of a projectile's kind, the word the hit code switches on after
/// the projectile Accuracy producer (traced by `STATRULE trace`).
pub(crate) const STAT_TRACE_PROJECTILE_KIND: usize = 0x40;
/// Offset of an entity's action state, the word the code switches on before
/// the entity Accuracy producers (traced by `STATRULE trace`).
pub(crate) const STAT_TRACE_ACTION_STATE: usize = 0x300;

pub(crate) const STAT_SITES: &[Site] = &[
    // projectile gate: the inputs where the game forms 100 - Dodging, then
    // the band at the roll.
    Site {
        rva: 0x10190a1,
        bytes: &[0x41, 0xb8, 0x64, 0x00, 0x00, 0x00],
        kind: Kind::Inputs {
            accuracy: R::Rax,
            dodging: Dodging::Value(Source::Register(R::Rdi)),
            caster: Caster::Field {
                reg: R::Rbx,
                offset: STAT_PROJECTILE_CASTER,
            },
        },
    },
    Site {
        rva: 0x101919c,
        bytes: &[0x48, 0xba, 0x15, 0x7c, 0x4a, 0x7f, 0xb9, 0x79, 0x37, 0x9e],
        kind: Kind::Band {
            inputs: 0,
            seed: R::Rcx,
            low: R::R8,
            range: R::Rax,
            extra: R::R9,
        },
    },
    // big AI function, path 1: the inputs once Accuracy is final (Dodging
    // was worked out before the loop), then the band.
    Site {
        rva: 0xff9c0a,
        bytes: &[0x89, 0xd0, 0x0f, 0xaf, 0xc0],
        kind: Kind::Inputs {
            accuracy: R::Rdx,
            dodging: Dodging::Inverse(Source::Frame(0x5f8)),
            caster: Caster::Field {
                reg: R::R14,
                offset: STAT_PROJECTILE_CASTER,
            },
        },
    },
    Site {
        rva: 0xff9cd2,
        bytes: &[0x48, 0xba, 0x15, 0x7c, 0x4a, 0x7f, 0xb9, 0x79, 0x37, 0x9e],
        kind: Kind::Band {
            inputs: 2,
            seed: R::R8,
            low: R::R9,
            range: R::Rax,
            extra: R::Rcx,
        },
    },
    // big AI function, path 2: the same, the caster's id in a register.
    Site {
        rva: 0xffa01b,
        bytes: &[0x89, 0xd0, 0x0f, 0xaf, 0xc0],
        kind: Kind::Inputs {
            accuracy: R::Rdx,
            dodging: Dodging::Inverse(Source::Frame(0x5f8)),
            caster: Caster::Shifted {
                reg: R::Rsi,
                shift: 0,
            },
        },
    },
    Site {
        rva: 0xffa0f2,
        bytes: &[0x48, 0xba, 0x15, 0x7c, 0x4a, 0x7f, 0xb9, 0x79, 0x37, 0x9e],
        kind: Kind::Band {
            inputs: 4,
            seed: R::R9,
            low: R::R10,
            range: R::Rax,
            extra: R::R8,
        },
    },
    // area/casted-effect gate: the inputs where the game forms 100 -
    // Dodging, then the band.
    Site {
        rva: 0x1045284,
        bytes: &[0xba, 0x64, 0x00, 0x00, 0x00],
        kind: Kind::Inputs {
            accuracy: R::Rax,
            dodging: Dodging::Value(Source::Register(R::R14)),
            caster: Caster::Mixed {
                reg: R::Rdi,
                other: R::Rsi,
                offset: STAT_PLAYER_SEED,
                shift: 20,
            },
        },
    },
    Site {
        rva: 0x104537e,
        bytes: &[0x48, 0xba, 0x15, 0x7c, 0x4a, 0x7f, 0xb9, 0x79, 0x37, 0x9e],
        kind: Kind::Band {
            inputs: 6,
            seed: R::Rcx,
            low: R::R8,
            range: R::Rax,
            extra: R::R9,
        },
    },
    // the fifth gate (reads Accuracy since 0.6.5): the inputs before the
    // game mixes the caster's id with the seed, then the band.
    Site {
        rva: 0xff6b96,
        bytes: &[0x48, 0x8b, 0x89, 0x90, 0x03, 0x00, 0x00],
        kind: Kind::Inputs {
            accuracy: R::Rax,
            dodging: Dodging::Value(Source::Register(R::Rsi)),
            caster: Caster::Shifted {
                reg: R::R14,
                shift: 0,
            },
        },
    },
    Site {
        rva: 0xff6cbd,
        bytes: &[0x48, 0xba, 0x15, 0x7c, 0x4a, 0x7f, 0xb9, 0x79, 0x37, 0x9e],
        kind: Kind::Band {
            inputs: 8,
            seed: R::Rcx,
            low: R::R8,
            range: R::Rax,
            extra: R::R9,
        },
    },
    // Accuracy producers of projectile shots. 0.7.2 copies the Accuracy
    // computation into each projectile kind's branch (0.7.1 had one) and
    // keeps the value in rax up to a store after the site: the marker goes
    // into rax.
    Site {
        rva: 0x1861823,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    Site {
        rva: 0x18619e9,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    Site {
        rva: 0x1861a89,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    Site {
        rva: 0x1861b29,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    Site {
        rva: 0x1861bc9,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    Site {
        rva: 0x1861dd8,
        bytes: &[0x48, 0x6b, 0xc0, 0x46, 0xb9, 0x01, 0x00, 0x00, 0x00],
        kind: Kind::AccuracyProducer {
            output: Output::Register(R::Rax),
            caster: Caster::Field {
                reg: R::R15,
                offset: STAT_PROJECTILE_CASTER,
            },
            trace: STAT_TRACE_PROJECTILE_KIND,
        },
    },
    // Accuracy producers of entity shots: the value stored for the hit test
    // (both paths store the same frame slot on 0.7.2).
    Site {
        rva: 0x1e95c26,
        bytes: &[
            0x48, 0x6b, 0xc0, 0x46, 0x48, 0x89, 0x85, 0x88, 0x01, 0x00, 0x00,
        ],
        kind: Kind::AccuracyProducer {
            output: Output::Frame(0x188),
            caster: Caster::Field {
                reg: R::Rcx,
                offset: STAT_ENTITY_ID,
            },
            trace: STAT_TRACE_ACTION_STATE,
        },
    },
    Site {
        rva: 0x1e95dab,
        bytes: &[
            0x48, 0x6b, 0xc0, 0x46, 0x48, 0x89, 0x85, 0x88, 0x01, 0x00, 0x00,
        ],
        kind: Kind::AccuracyProducer {
            output: Output::Frame(0x188),
            caster: Caster::Field {
                reg: R::Rcx,
                offset: STAT_ENTITY_ID,
            },
            trace: STAT_TRACE_ACTION_STATE,
        },
    },
    // The Dodging producer of the input phase (effective Dodging x 200).
    Site {
        rva: 0x1693e0a,
        bytes: &[0x48, 0x69, 0xce, 0xc8, 0x00, 0x00, 0x00],
        kind: Kind::DodgingProducer {
            output: R::Rcx,
            entity: R::Rax,
        },
    },
    // The 10 shape-B collision consumers (clamp at zero): they add the shot's
    // Accuracy value, read from the operand named by `accuracy`, to the body
    // and subtract the target's Dodging.
    Site {
        rva: 0x1223b64,
        bytes: &[0x49, 0x2b, 0x94, 0x24, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::R12,
            accuracy: (R::Rax, 0x8),
        },
    },
    Site {
        rva: 0x1223db4,
        bytes: &[0x49, 0x2b, 0x94, 0x24, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::R12,
            accuracy: (R::Rax, 0x8),
        },
    },
    Site {
        rva: 0x184d531,
        bytes: &[0x48, 0x2b, 0x95, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::Rbp,
            accuracy: (R::Rax, 0x8),
        },
    },
    Site {
        rva: 0x184d775,
        bytes: &[0x48, 0x2b, 0x96, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::Rsi,
            accuracy: (R::Rax, 0x8),
        },
    },
    Site {
        rva: 0x184da37,
        bytes: &[0x48, 0x2b, 0x93, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::Rbx,
            accuracy: (R::Rdi, 0x8),
        },
    },
    Site {
        rva: 0x184dca6,
        bytes: &[0x49, 0x2b, 0x94, 0x24, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::R12,
            accuracy: (R::Rax, 0x8),
        },
    },
    Site {
        rva: 0x1e96522,
        bytes: &[0x49, 0x2b, 0x87, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rax,
            entity: R::R15,
            accuracy: (R::Rbp, 0x188),
        },
    },
    Site {
        rva: 0x1e96afc,
        bytes: &[0x49, 0x2b, 0x87, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rax,
            entity: R::R15,
            accuracy: (R::Rbp, 0x188),
        },
    },
    Site {
        rva: 0x1e96ca5,
        bytes: &[0x49, 0x2b, 0x94, 0x24, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::R12,
            accuracy: (R::Rdi, 0x8),
        },
    },
    Site {
        rva: 0x1e97310,
        bytes: &[0x49, 0x2b, 0x94, 0x24, 0xa0, 0x06, 0x00, 0x00],
        kind: Kind::Collision {
            output: R::Rdx,
            entity: R::R12,
            accuracy: (R::Rax, 0x8),
        },
    },
    // The 11 shape-A floors: `cmp output, 5001` right after
    // `sub output, [entity + dodging]`; the game then raises the margin to
    // 5000 (5 units) when it is lower.
    Site {
        rva: 0x12241e3,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R15,
        },
    },
    Site {
        rva: 0x122432b,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R13,
        },
    },
    Site {
        rva: 0x1224743,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R15,
        },
    },
    Site {
        rva: 0x122489b,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R13,
        },
    },
    Site {
        rva: 0x1224d95,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R12,
        },
    },
    Site {
        rva: 0x1224fc2,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R12,
        },
    },
    Site {
        rva: 0x12292b8,
        bytes: &[0x49, 0x81, 0xfe, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::R14,
            entity: R::R15,
        },
    },
    Site {
        rva: 0x1229414,
        bytes: &[0x49, 0x81, 0xfe, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::R14,
            entity: R::R13,
        },
    },
    Site {
        rva: 0x1862fc1,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::Rbx,
        },
    },
    Site {
        rva: 0x1863212,
        bytes: &[0x48, 0x81, 0xf9, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rcx,
            entity: R::R12,
        },
    },
    Site {
        rva: 0x187f460,
        bytes: &[0x48, 0x3d, 0x89, 0x13, 0x00, 0x00],
        kind: Kind::FlooredCollision {
            output: R::Rax,
            entity: R::Rdi,
        },
    },
];
