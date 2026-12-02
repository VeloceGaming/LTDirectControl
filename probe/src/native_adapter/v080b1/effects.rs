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
//! Game 0.7.2 (its Steam update of 2026-11-12). The reader family below
//! (research builds only) is not carried: `usize::MAX - n` marks an address
//! not carried (no address can have it), and no profile enables it.
//!
//! Game 0.7.1: the skill effects the preview reader recognises.
//! Not reviewed for 0.7.1: the reader family (research builds only) is off
//! on this executable, so these are never read. Each holds a distinct value
//! no apply address can have (`usize::MAX - n`), never another version's
//! address.

pub(crate) const COMBINE: usize = usize::MAX - 1;
pub(crate) const RANGE: usize = usize::MAX - 2;
pub(crate) const LINEAR: usize = usize::MAX - 3;
pub(crate) const WHIP_LINE: usize = usize::MAX - 4;
pub(crate) const DELAYED: usize = usize::MAX - 5;
pub(crate) const RANGE_PERIOD: usize = usize::MAX - 6;
pub(crate) const RUSH: usize = usize::MAX - 7;
pub(crate) const MOVE: usize = usize::MAX - 8;
pub(crate) const RANGE_PROJECTILE: usize = usize::MAX - 9;
pub(crate) const PARABOLIC: usize = usize::MAX - 10;
pub(crate) const RUSH_TIME: usize = usize::MAX - 11;
pub(crate) const SWITCH_BY_BUFF: usize = usize::MAX - 12;
pub(crate) const MOVE_TO_TARGET: usize = usize::MAX - 13;
pub(crate) const ICE_MAGE_ULT: usize = usize::MAX - 14;
pub(crate) const BARD_ULT: usize = usize::MAX - 15;
pub(crate) const EXORCIST_ULT: usize = usize::MAX - 16;
pub(crate) const DANCER_ULT: usize = usize::MAX - 17;
pub(crate) const CHAMPION_SKILL: usize = usize::MAX - 18;
pub(crate) const RUSH_TO_TARGET: usize = usize::MAX - 19;
pub(crate) const SWORDMAN_ULT: usize = usize::MAX - 20;
pub(crate) const GAMBLER_Q: usize = usize::MAX - 21;
/// Recognised effects with no area of their own: none on Beta 2 yet.
pub(crate) const NO_AREA: &[(usize, usize, &str)] = &[];
pub(crate) const RDATA_TABLE_BOUNDS: std::ops::RangeInclusive<usize> = 0..=0;
