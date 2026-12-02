//! Game 0.8.0 Beta 1 (Steam beta branch, build 27076465, 2026-12-02),
//! drafted from 0.7.4 by tools/draft_version.py with a function map seeded
//! by panic locations, then reviewed by hand family by family
//! (docs/migration-0.8.0.md). `usize::MAX - n` marks an address not
//! carried and REVIEW a value not yet confirmed: both only in families
//! `ENABLED` leaves off (the verifier refuses either in one that is on).
//!
//!
//! Game 0.7.4 (its Steam update of 2026-11-25), carried from 0.7.3 by
//! tools/draft_version.py, a function map seeded by panic locations, and by
//! hand (docs/migration-0.7.4.md, 1.7.6-dev3): every family, each value read
//! again from the 0.7.4 executable. The explanations below were carried with
//! the values; addresses they name in the text may be an older version's.
//!
//! Game 0.7.3 (its Steam update of 2026-11-18), carried from 0.7.2 by
//! tools/draft_version.py, a function map seeded by panic locations, and by
//! hand (docs/migration-0.7.3.md, 1.7.5-dev6): every family, each value read
//! again from the 0.7.3 executable. The explanations below were carried with
//! the values; addresses they name in the text may be an older version's.
//!
//! Game 0.7.2: instruction anchors and the AI bridge identity the
//! registered-item reader checks before it reads (crate::native_items).
//! Carried from 0.7.1 by hand (docs/migration-0.7.2.md).
use crate::native_items::Addresses;

pub(crate) const ITEM_ANCHORS: &[(usize, &[u8])] = &[
    // Native buying/AI consumer: context +8 is the settings owner.
    (0x104233b, &[0x49, 0x8b, 0x40, 0x08]),
    (0x103a469, &[0x49, 0x8b, 0x41, 0x08]),
    // The AI bridge's player method: the settings owner at +0x878, 0.7.4 +0x818.
    (
        0x3a50ed0,
        &[
            0x48, 0x85, 0xc9, 0x74, 0x0c, 0x48, 0x8b, 0x41, 0x08, 0x48, 0x8b, 0x80, 0x78, 0x08,
            0x00, 0x00, 0xc3,
        ],
    ),
    // The AI bridge's context method reads +0x390, as on 0.7.4. The mod
    // reads neither.
    (
        0x3a51be5,
        &[
            0x48, 0x8b, 0x41, 0x10, 0x48, 0x8b, 0x00, 0x48, 0x8b, 0x80, 0x90, 0x03, 0x00, 0x00,
            0xc3,
        ],
    ),
    (
        0x103a46d,
        &[
            0x48, 0x8b, 0x40, 0x30, 0x48, 0x8b, 0x58, 0x08, 0x4c, 0x8b, 0x70, 0x10,
        ],
    ),
    // The stat getter's output: 0.7.4's guard, a panel reading +0x78 and
    // +0x90, has no 0.8.0 counterpart. Instead one item's own stat getter,
    // 0x1a86d00, 0.7.4's 0x1edd0d0 instruction for instruction, writing
    // +0x88/+0x90 and +0xfc/+0x104 of the output the mod reads.
    (
        0x1a86da4,
        &[
            0x48, 0x8b, 0x87, 0xe8, 0x00, 0x00, 0x00, 0x48, 0x89, 0x86, 0x88, 0x00, 0x00, 0x00,
            0x89, 0x96, 0x90, 0x00, 0x00, 0x00,
        ],
    ),
    (
        0x1a86e13,
        &[
            0x48, 0x8b, 0x87, 0x5c, 0x01, 0x00, 0x00, 0x48, 0x89, 0x86, 0xfc, 0x00, 0x00, 0x00,
            0x44, 0x89, 0x8e, 0x04, 0x01, 0x00, 0x00,
        ],
    ),
    (0x103a7ad, &[0xff, 0x90, 0x80, 0x00, 0x00, 0x00]),
    (0x1760200, &[0x48, 0x8d, 0x41, 0x30, 0xc3]),
    (0x3a9cc44, &[0xff, 0x53, 0x50]),
    (0x3a9ccaa, &[0x0f, 0x11, 0x46, 0x30]),
];

// Getter +0x80 borrows NEXT tiers from wrapper +0x30, as on 0.7.1.
/// The native AI bridge's table: the same 8 methods as 0.7.1's, by shape.
/// 0.8.0 Beta 1: the SDK's AiVtableV1, 0x49a2340.
pub(crate) const ITEM_BRIDGE_TABLE: usize = 0x49a2340;
/// Methods that table must hold, as (offset in the table, method).
pub(crate) const ITEM_BRIDGE_METHODS: [(usize, usize); 2] = [(8, 0x3a50ed0), (48, 0x3a51be0)];
pub(crate) const ITEMS: Addresses = Addresses {
    anchors: ITEM_ANCHORS,
    bridge_table: ITEM_BRIDGE_TABLE,
    bridge_methods: ITEM_BRIDGE_METHODS,
};
