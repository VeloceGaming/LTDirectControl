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
    (0xf221db, &[0x49, 0x8b, 0x40, 0x08]),
    (0x107bab9, &[0x49, 0x8b, 0x41, 0x08]),
    (
        0x34e03a0,
        &[
            0x48, 0x85, 0xc9, 0x74, 0x0c, 0x48, 0x8b, 0x41, 0x08, 0x48, 0x8b, 0x80, 0x18, 0x08,
            0x00, 0x00, 0xc3,
        ],
    ),
    // The AI bridge's context method: 0.7.2 reads +0x390 where 0.7.1
    // read +0x1b8 (the mod reads neither).
    (
        0x34e10b5,
        &[
            0x48, 0x8b, 0x41, 0x10, 0x48, 0x8b, 0x00, 0x48, 0x8b, 0x80, 0x90, 0x03, 0x00, 0x00,
            0xc3,
        ],
    ),
    (
        0x107bac1,
        &[
            0x48, 0x8b, 0x40, 0x30, 0x48, 0x8b, 0x58, 0x08, 0x4c, 0x8b, 0x70, 0x10,
        ],
    ),
    // The stat getter (same fields as 0.7.1).
    (
        0x25adb6f,
        &[
            0x4d, 0x8b, 0x77, 0x78, 0x49, 0x8b, 0xb7, 0x90, 0x00, 0x00, 0x00,
        ],
    ),
    (0x107bcfd, &[0xff, 0x90, 0x80, 0x00, 0x00, 0x00]),
    (0x163bff0, &[0x48, 0x8d, 0x41, 0x30, 0xc3]),
    (0x34ebde4, &[0xff, 0x53, 0x50]),
    (0x34ebe4a, &[0x0f, 0x11, 0x46, 0x30]),
];

// Getter +0x80 borrows NEXT tiers from wrapper +0x30, as on 0.7.1.
/// The native AI bridge's table (the same 8 methods as 0.7.1's, by shape).
pub(crate) const ITEM_BRIDGE_TABLE: usize = 0x437c4b8;
/// Methods that table must hold, as (offset in the table, method).
pub(crate) const ITEM_BRIDGE_METHODS: [(usize, usize); 2] = [(8, 0x34e03a0), (48, 0x34e10b0)];
pub(crate) const ITEMS: Addresses = Addresses {
    anchors: ITEM_ANCHORS,
    bridge_table: ITEM_BRIDGE_TABLE,
    bridge_methods: ITEM_BRIDGE_METHODS,
};
