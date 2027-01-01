//! UNIF ROM format — board-name-to-flags database and parsing helpers.
//!
//! Replaces the static `bmap[]` table formerly in `src/unif.cpp`.
//! C++ retains the name→mapper-init-function mapping; Rust owns the
//! name→hardware-flags mapping (CHR-RAM size, forced mirroring, etc.).
//!
//! P1-5 adds the board code to every entry: the iNES mapper number or the
//! UNIF-only sentinel (300..=335) the board's Init registers under when the
//! board is Rust-backed, or `UNIF_BOARD_LEGACY` (-1) for a board still on
//! the legacy C++ implementation.  This makes Rust the single owner of the
//! name → {flags, board code} map; the C++ loader (`src/unif.cpp`) prefers
//! the Rust code for a migrated board, and `mapper_unif_table_test` locks the
//! Rust code equal to the registry number for all 66 migrated names (so the
//! loader's `mapper_number` is bit-identical to what the registry alone gave).
//!
//! The table is derived from the source tree by
//! `scripts/mapper_audit/gen_unif_board_codes.py` (`--check` re-derives and
//! reports any drift against this file).

use std::ffi::{CStr, c_char};

// ------------------------------------------------------------------
// C-compatible constants
// ------------------------------------------------------------------

pub const BMCFLAG_FORCE4: i32 = 0x01;
pub const BMCFLAG_16KCHRR: i32 = 0x02;
pub const BMCFLAG_32KCHRR: i32 = 0x04;
pub const BMCFLAG_128KCHRR: i32 = 0x08;
pub const BMCFLAG_256KCHRR: i32 = 0x10;

/// Board code of a UNIF board that is not Rust-backed yet.
///
/// A migrated board's Init registers under its board code (an iNES number or
/// a UNIF-only sentinel), and the Rust table carries that code; the remaining
/// legacy boards carry this value.
pub const UNIF_BOARD_LEGACY: i32 = -1;

/// How many UNIF board names are served by a Rust-backed board (P1-5 frozen
/// baseline: 158 names = 125 Rust + 33 legacy; the number may only grow as
/// boards migrate and the C++ gate `mapper_unif_table_test` pins it).
/// P3 batch 3: worker A (origH01) 100 -> 102 (KS7012 630 + LH32 125),
/// worker D (origH11/origH12) 102 -> 118 (NTBROM 68 + 15 sachen names),
/// worker C (origH06..H10) 118 -> 121 (KS7037 633 + LH10 634 + PEC-586 257),
/// worker B (origH02..H05) 121 -> 125 (SC-127 35 + SSS-NROM-256 631 +
/// EDU2000 632 + FS304 162).
pub const UNIF_RUST_BOARD_COUNT: usize = 125;

// ------------------------------------------------------------------
// UnifBoardInfo — C-compatible layout
// ------------------------------------------------------------------

#[repr(C)]
pub struct UnifBoardInfo {
    pub name: *const c_char,
    /// Hardware flags (BMCFLAG_*).
    pub flags: i32,
    /// Board code for a Rust-backed board, or [`UNIF_BOARD_LEGACY`] (-1).
    pub board_code: i32,
}

// Safety: all name pointers point to static immutable string literals.
unsafe impl Sync for UnifBoardInfo {}

// ------------------------------------------------------------------
// Helper macro for static C strings
// ------------------------------------------------------------------

macro_rules! cstr {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const c_char
    };
}

// ------------------------------------------------------------------
// Static board database (formerly bmap[] in src/unif.cpp)
// ------------------------------------------------------------------

static UNIF_BOARDS: &[UnifBoardInfo] = &[
    UnifBoardInfo {
        name: cstr!("11160"),
        flags: 0,
        board_code: 301,
    },
    UnifBoardInfo {
        name: cstr!("12-IN-1"),
        flags: 0,
        board_code: 600,
    },
    UnifBoardInfo {
        name: cstr!("13in1JY110"),
        flags: 0,
        board_code: 609,
    },
    UnifBoardInfo {
        name: cstr!("190in1"),
        flags: 0,
        board_code: 302,
    },
    UnifBoardInfo {
        name: cstr!("22211"),
        flags: 0,
        board_code: 132,
    },
    UnifBoardInfo {
        name: cstr!("3D-BLOCK"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("411120-C"),
        flags: 0,
        board_code: 322,
    },
    UnifBoardInfo {
        name: cstr!("42in1ResetSwitch"),
        flags: 0,
        board_code: 226,
    },
    UnifBoardInfo {
        name: cstr!("43272"),
        flags: 0,
        board_code: 303,
    },
    UnifBoardInfo {
        name: cstr!("603-5052"),
        flags: 0,
        board_code: 238,
    },
    UnifBoardInfo {
        name: cstr!("64in1NoRepeat"),
        flags: 0,
        board_code: 602,
    },
    UnifBoardInfo {
        name: cstr!("70in1"),
        flags: 0,
        board_code: 606,
    },
    UnifBoardInfo {
        name: cstr!("70in1B"),
        flags: 0,
        board_code: 607,
    },
    UnifBoardInfo {
        name: cstr!("810544-C-A1"),
        flags: 0,
        board_code: 261,
    },
    UnifBoardInfo {
        name: cstr!("8157"),
        flags: 0,
        board_code: 605,
    },
    UnifBoardInfo {
        name: cstr!("8237"),
        flags: 0,
        board_code: 325,
    },
    UnifBoardInfo {
        name: cstr!("8237A"),
        flags: 0,
        board_code: 326,
    },
    UnifBoardInfo {
        name: cstr!("830118C"),
        flags: 0,
        board_code: 321,
    },
    UnifBoardInfo {
        name: cstr!("A65AS"),
        flags: 0,
        board_code: 300,
    },
    UnifBoardInfo {
        name: cstr!("AC08"),
        flags: 0,
        board_code: 601,
    },
    UnifBoardInfo {
        name: cstr!("ANROM"),
        flags: 0,
        board_code: 7,
    },
    UnifBoardInfo {
        name: cstr!("AX5705"),
        flags: 0,
        board_code: 618,
    },
    UnifBoardInfo {
        name: cstr!("BB"),
        flags: 0,
        board_code: 619,
    },
    UnifBoardInfo {
        name: cstr!("BS-5"),
        flags: 0,
        board_code: 620,
    },
    UnifBoardInfo {
        name: cstr!("CC-21"),
        flags: 0,
        board_code: 27,
    },
    UnifBoardInfo {
        name: cstr!("CITYFIGHT"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("10-24-C-A1"),
        flags: 0,
        board_code: 323,
    },
    UnifBoardInfo {
        name: cstr!("CNROM"),
        flags: 0,
        board_code: 3,
    },
    UnifBoardInfo {
        name: cstr!("CPROM"),
        flags: BMCFLAG_16KCHRR,
        board_code: 13,
    },
    UnifBoardInfo {
        name: cstr!("D1038"),
        flags: 0,
        board_code: 60,
    },
    UnifBoardInfo {
        name: cstr!("DANCE"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("DANCE2000"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("DREAMTECH01"),
        flags: 0,
        board_code: 613,
    },
    UnifBoardInfo {
        name: cstr!("EDU2000"),
        flags: 0,
        board_code: 632,
    },
    UnifBoardInfo {
        name: cstr!("EKROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("ELROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("ETROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("EWROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("FK23C"),
        flags: BMCFLAG_256KCHRR,
        board_code: 176,
    },
    UnifBoardInfo {
        name: cstr!("FK23CA"),
        flags: BMCFLAG_256KCHRR,
        board_code: 329,
    },
    UnifBoardInfo {
        name: cstr!("FS304"),
        flags: 0,
        board_code: 162,
    },
    UnifBoardInfo {
        name: cstr!("G-146"),
        flags: 0,
        board_code: 304,
    },
    UnifBoardInfo {
        name: cstr!("GK-192"),
        flags: 0,
        board_code: 58,
    },
    UnifBoardInfo {
        name: cstr!("GS-2004"),
        flags: 0,
        board_code: 622,
    },
    UnifBoardInfo {
        name: cstr!("GS-2013"),
        flags: 0,
        board_code: 623,
    },
    UnifBoardInfo {
        name: cstr!("Ghostbusters63in1"),
        flags: 0,
        board_code: 610,
    },
    UnifBoardInfo {
        name: cstr!("H2288"),
        flags: 0,
        board_code: 123,
    },
    UnifBoardInfo {
        name: cstr!("HKROM"),
        flags: 0,
        board_code: 316,
    },
    UnifBoardInfo {
        name: cstr!("KOF97"),
        flags: 0,
        board_code: 317,
    },
    UnifBoardInfo {
        name: cstr!("KONAMI-QTAI"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("KS7010"),
        flags: 0,
        board_code: 603,
    },
    UnifBoardInfo {
        name: cstr!("KS7012"),
        flags: 0,
        board_code: 630,
    },
    UnifBoardInfo {
        name: cstr!("KS7013B"),
        flags: 0,
        board_code: 604,
    },
    UnifBoardInfo {
        name: cstr!("KS7016"),
        flags: 0,
        board_code: 625,
    },
    UnifBoardInfo {
        name: cstr!("KS7017"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("KS7030"),
        flags: 0,
        board_code: 611,
    },
    UnifBoardInfo {
        name: cstr!("KS7031"),
        flags: 0,
        board_code: 626,
    },
    UnifBoardInfo {
        name: cstr!("KS7032"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("KS7037"),
        flags: 0,
        board_code: 633,
    },
    UnifBoardInfo {
        name: cstr!("KS7057"),
        flags: 0,
        board_code: 627,
    },
    UnifBoardInfo {
        name: cstr!("LE05"),
        flags: 0,
        board_code: 628,
    },
    UnifBoardInfo {
        name: cstr!("LH10"),
        flags: 0,
        board_code: 634,
    },
    UnifBoardInfo {
        name: cstr!("LH32"),
        flags: 0,
        board_code: 125,
    },
    UnifBoardInfo {
        name: cstr!("LH53"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("MALISB"),
        flags: 0,
        board_code: 306,
    },
    UnifBoardInfo {
        name: cstr!("MARIO1-MALEE2"),
        flags: 0,
        board_code: 615,
    },
    UnifBoardInfo {
        name: cstr!("MHROM"),
        flags: 0,
        board_code: 66,
    },
    UnifBoardInfo {
        name: cstr!("N625092"),
        flags: 0,
        board_code: 221,
    },
    UnifBoardInfo {
        name: cstr!("NROM"),
        flags: 0,
        board_code: 0,
    },
    UnifBoardInfo {
        name: cstr!("NROM-128"),
        flags: 0,
        board_code: 0,
    },
    UnifBoardInfo {
        name: cstr!("NROM-256"),
        flags: 0,
        board_code: 0,
    },
    UnifBoardInfo {
        name: cstr!("NTBROM"),
        flags: 0,
        board_code: 68,
    },
    UnifBoardInfo {
        name: cstr!("NTD-03"),
        flags: 0,
        board_code: 305,
    },
    UnifBoardInfo {
        name: cstr!("NovelDiamond9999999in1"),
        flags: 0,
        board_code: 614,
    },
    UnifBoardInfo {
        name: cstr!("OneBus"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("PEC-586"),
        flags: 0,
        board_code: 257,
    },
    UnifBoardInfo {
        name: cstr!("RET-CUFROM"),
        flags: BMCFLAG_32KCHRR,
        board_code: 29,
    },
    UnifBoardInfo {
        name: cstr!("RROM"),
        flags: 0,
        board_code: 0,
    },
    UnifBoardInfo {
        name: cstr!("RROM-128"),
        flags: 0,
        board_code: 0,
    },
    UnifBoardInfo {
        name: cstr!("SA-002"),
        flags: 0,
        board_code: 136,
    },
    UnifBoardInfo {
        name: cstr!("SA-0036"),
        flags: 0,
        board_code: 149,
    },
    UnifBoardInfo {
        name: cstr!("SA-0037"),
        flags: 0,
        board_code: 148,
    },
    UnifBoardInfo {
        name: cstr!("SA-009"),
        flags: 0,
        board_code: 160,
    },
    UnifBoardInfo {
        name: cstr!("SA-016-1M"),
        flags: 0,
        board_code: 146,
    },
    UnifBoardInfo {
        name: cstr!("SA-72007"),
        flags: 0,
        board_code: 145,
    },
    UnifBoardInfo {
        name: cstr!("SA-72008"),
        flags: 0,
        board_code: 133,
    },
    UnifBoardInfo {
        name: cstr!("SA-9602B"),
        flags: BMCFLAG_32KCHRR,
        board_code: 318,
    },
    UnifBoardInfo {
        name: cstr!("SA-NROM"),
        flags: 0,
        board_code: 143,
    },
    UnifBoardInfo {
        name: cstr!("SAROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SBROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SC-127"),
        flags: 0,
        board_code: 35,
    },
    UnifBoardInfo {
        name: cstr!("SCROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SEROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SGROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SHERO"),
        flags: 0,
        board_code: 319,
    },
    UnifBoardInfo {
        name: cstr!("SKROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SL12"),
        flags: 0,
        board_code: 116,
    },
    UnifBoardInfo {
        name: cstr!("SL1632"),
        flags: 0,
        board_code: 14,
    },
    UnifBoardInfo {
        name: cstr!("SL1ROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SLROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SMB2J"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SNROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SOROM"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SSS-NROM-256"),
        flags: 0,
        board_code: 631,
    },
    UnifBoardInfo {
        name: cstr!("SUNSOFT_UNROM"),
        flags: 0,
        board_code: 93,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-74LS374N"),
        flags: 0,
        board_code: 150,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-74LS374NA"),
        flags: 0,
        board_code: 243,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-8259A"),
        flags: 0,
        board_code: 141,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-8259B"),
        flags: 0,
        board_code: 138,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-8259C"),
        flags: 0,
        board_code: 139,
    },
    UnifBoardInfo {
        name: cstr!("Sachen-8259D"),
        flags: 0,
        board_code: 137,
    },
    UnifBoardInfo {
        name: cstr!("Super24in1SC03"),
        flags: 0,
        board_code: 324,
    },
    UnifBoardInfo {
        name: cstr!("SuperHIK8in1"),
        flags: 0,
        board_code: 45,
    },
    UnifBoardInfo {
        name: cstr!("Supervision16in1"),
        flags: 0,
        board_code: 53,
    },
    UnifBoardInfo {
        name: cstr!("T-227-1"),
        flags: 0,
        board_code: 328,
    },
    UnifBoardInfo {
        name: cstr!("T-230"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("T-262"),
        flags: 0,
        board_code: 629,
    },
    UnifBoardInfo {
        name: cstr!("TBROM"),
        flags: 0,
        board_code: 307,
    },
    UnifBoardInfo {
        name: cstr!("TC-U01-1.5M"),
        flags: 0,
        board_code: 147,
    },
    UnifBoardInfo {
        name: cstr!("TEK90"),
        flags: 0,
        board_code: 90,
    },
    UnifBoardInfo {
        name: cstr!("TEROM"),
        flags: 0,
        board_code: 308,
    },
    UnifBoardInfo {
        name: cstr!("TF1201"),
        flags: 0,
        board_code: 608,
    },
    UnifBoardInfo {
        name: cstr!("TFROM"),
        flags: 0,
        board_code: 309,
    },
    UnifBoardInfo {
        name: cstr!("TGROM"),
        flags: 0,
        board_code: 310,
    },
    UnifBoardInfo {
        name: cstr!("TKROM"),
        flags: 0,
        board_code: 311,
    },
    UnifBoardInfo {
        name: cstr!("TKSROM"),
        flags: 0,
        board_code: 118,
    },
    UnifBoardInfo {
        name: cstr!("TLROM"),
        flags: 0,
        board_code: 312,
    },
    UnifBoardInfo {
        name: cstr!("TLSROM"),
        flags: 0,
        board_code: 314,
    },
    UnifBoardInfo {
        name: cstr!("TQROM"),
        flags: 0,
        board_code: 315,
    },
    UnifBoardInfo {
        name: cstr!("TR1ROM"),
        flags: BMCFLAG_FORCE4,
        board_code: 309,
    },
    UnifBoardInfo {
        name: cstr!("TSROM"),
        flags: 0,
        board_code: 313,
    },
    UnifBoardInfo {
        name: cstr!("TVROM"),
        flags: BMCFLAG_FORCE4,
        board_code: 312,
    },
    UnifBoardInfo {
        name: cstr!("Transformer"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("UNROM"),
        flags: 0,
        board_code: 2,
    },
    UnifBoardInfo {
        name: cstr!("UNROM-512-8"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("UNROM-512-16"),
        flags: BMCFLAG_16KCHRR,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("UNROM-512-32"),
        flags: BMCFLAG_32KCHRR,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("UOROM"),
        flags: 0,
        board_code: 2,
    },
    UnifBoardInfo {
        name: cstr!("VRC7"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("YOKO"),
        flags: 0,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("SB-2000"),
        flags: 0,
        board_code: 616,
    },
    UnifBoardInfo {
        name: cstr!("COOLBOY"),
        flags: BMCFLAG_256KCHRR,
        board_code: 334,
    },
    UnifBoardInfo {
        name: cstr!("158B"),
        flags: 0,
        board_code: 258,
    },
    UnifBoardInfo {
        name: cstr!("DRAGONFIGHTER"),
        flags: 0,
        board_code: 331,
    },
    UnifBoardInfo {
        name: cstr!("EH8813A"),
        flags: 0,
        board_code: 621,
    },
    UnifBoardInfo {
        name: cstr!("HP898F"),
        flags: 0,
        board_code: 624,
    },
    UnifBoardInfo {
        name: cstr!("F-15"),
        flags: 0,
        board_code: 259,
    },
    UnifBoardInfo {
        name: cstr!("RT-01"),
        flags: 0,
        board_code: 612,
    },
    UnifBoardInfo {
        name: cstr!("81-01-31-C"),
        flags: 0,
        board_code: 330,
    },
    UnifBoardInfo {
        name: cstr!("8-IN-1"),
        flags: 0,
        board_code: 320,
    },
    UnifBoardInfo {
        name: cstr!("80013-B"),
        flags: 0,
        board_code: 617,
    },
    UnifBoardInfo {
        name: cstr!("HPxx"),
        flags: 0,
        board_code: 327,
    },
    UnifBoardInfo {
        name: cstr!("MINDKIDS"),
        flags: BMCFLAG_256KCHRR,
        board_code: 335,
    },
    UnifBoardInfo {
        name: cstr!("FNS"),
        flags: BMCFLAG_16KCHRR,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("BS-400R"),
        flags: 0,
        board_code: 332,
    },
    UnifBoardInfo {
        name: cstr!("BS-4040R"),
        flags: 0,
        board_code: 333,
    },
    UnifBoardInfo {
        name: cstr!("COOLGIRL"),
        flags: BMCFLAG_256KCHRR,
        board_code: -1,
    },
    UnifBoardInfo {
        name: cstr!("JC-016-2"),
        flags: 0,
        board_code: 205,
    },
];

// ------------------------------------------------------------------
// Internal helpers
// ------------------------------------------------------------------

fn lookup_board(name: &str) -> Option<&'static UnifBoardInfo> {
    UNIF_BOARDS.iter().find(|b| {
        // SAFETY: all entries use cstr! with a valid NUL-terminated literal.
        let bname = unsafe { CStr::from_ptr(b.name) };
        bname.to_str().unwrap_or("") == name
    })
}

/// Compute CHR-RAM size in KiB from board flags.
pub fn chrram_size_kb(flags: i32) -> u32 {
    if flags & BMCFLAG_16KCHRR != 0 {
        16
    } else if flags & BMCFLAG_32KCHRR != 0 {
        32
    } else if flags & BMCFLAG_128KCHRR != 0 {
        128
    } else if flags & BMCFLAG_256KCHRR != 0 {
        256
    } else {
        8
    }
}

// ------------------------------------------------------------------
// FFI
// ------------------------------------------------------------------

/// Look up a UNIF board by name.
/// Returns a pointer to a static `UnifBoardInfo` if found, or null otherwise.
/// # Safety
/// The caller must ensure that `name` is a valid, null-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_rust_unif_lookup_board(
    name: *const c_char,
) -> *const UnifBoardInfo {
    if name.is_null() {
        return std::ptr::null();
    }
    let name = unsafe { CStr::from_ptr(name) };
    let name_str = name.to_str().unwrap_or("");
    match lookup_board(name_str) {
        Some(b) => b as *const UnifBoardInfo,
        None => std::ptr::null(),
    }
}

/// Return the hardware flags for a given UNIF board name.
/// Returns -1 if the board is not found.
/// # Safety
/// The caller must ensure that `name` is a valid, null-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_rust_unif_board_flags(name: *const c_char) -> i32 {
    if name.is_null() {
        return -1;
    }
    let name = unsafe { CStr::from_ptr(name) };
    let name_str = name.to_str().unwrap_or("");
    match lookup_board(name_str) {
        Some(b) => b.flags,
        None => -1,
    }
}

/// Compute CHR-RAM size in bytes from board flags.
#[unsafe(no_mangle)]
pub extern "C" fn fceux11_rust_unif_chrram_size(flags: i32) -> u32 {
    chrram_size_kb(flags) << 10
}

// ------------------------------------------------------------------
// FFI: Complete UNIF load
// ------------------------------------------------------------------

/// PRG/CHR bank data pointer and size.
#[repr(C)]
pub struct FceuUnifBank {
    pub data: *const u8,
    pub size: u32,
}

/// Result of a complete UNIF file load.
///
/// Contains pointers into the original file buffer for PRG/CHR banks,
/// along with all parsed metadata.  The caller must keep the file buffer
/// alive for as long as it uses the data pointers.
#[repr(C)]
pub struct FceuUnifCartResult {
    /// PRG banks (PRG0-PRG31).  Unused entries have data=null, size=0.
    pub prg: [FceuUnifBank; 32],
    /// CHR banks (CHR0-CHR31).  Unused entries have data=null, size=0.
    pub chr: [FceuUnifBank; 32],
    /// Board name (null-terminated, points into file buffer).
    pub board_name: *const c_char,
    /// Board name string length (excluding null terminator).
    pub board_name_len: u32,
    /// Mirroring mode (0-4).
    pub mirroring: i32,
    /// Battery-backed RAM present.
    pub battery: bool,
    /// TV system (0=NTSC, 1=PAL, 2=Dendy).
    pub tv_system: i32,
    /// MD5 hash of all PRG+CHR data.
    pub md5: [u8; 16],
}

/// Load a UNIF ROM file from a buffer.
///
/// Parses the UNIF header and chunks, extracts PRG/CHR data pointers,
/// board name, and computes MD5 hash.  Data pointers point into the
/// original `file_data` buffer, so the caller must keep it alive.
///
/// Returns `true` on success.
///
/// # Safety
/// `file_data` must point to at least `file_len` readable bytes.
/// `out_cart` must point to a writable `FceuUnifCartResult`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_rust_unif_load(
    file_data: *const u8,
    file_len: usize,
    out_cart: *mut FceuUnifCartResult,
) -> bool {
    if file_data.is_null() || out_cart.is_null() || file_len < 32 {
        return false;
    }

    let data = unsafe { std::slice::from_raw_parts(file_data, file_len) };

    // Validate magic "UNIF"
    if &data[0..4] != b"UNIF" {
        return false;
    }

    // Read version (bytes 4-7, little-endian)
    let _version = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);

    // Initialize result
    let result = unsafe { &mut *out_cart };
    result.board_name = std::ptr::null();
    result.board_name_len = 0;
    result.mirroring = 0;
    result.battery = false;
    result.tv_system = 0;
    result.md5 = [0; 16];
    for i in 0..32 {
        result.prg[i] = FceuUnifBank { data: std::ptr::null(), size: 0 };
        result.chr[i] = FceuUnifBank { data: std::ptr::null(), size: 0 };
    }

    // Parse chunks starting at offset 0x20
    let mut offset: usize = 0x20;
    let mut md5_ctx = md5::Context::new();

    while offset + 8 <= file_len {
        // Read chunk ID (4 bytes)
        let chunk_id = &data[offset..offset + 4];
        let chunk_len = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;
        offset += 8;

        if offset + chunk_len > file_len {
            return false;
        }

        let chunk_data = &data[offset..offset + chunk_len];

        // Process chunk by ID
        if chunk_id.starts_with(b"PRG") {
            // PRG0-PRG15. The index is an **ASCII decimal digit**, exactly as
            // legacy did it (`z = uchead.ID[3] - '0'`, domain 0..15), and an
            // out-of-range index is a **hard failure** — legacy aborted the
            // load. The old code compared the raw byte against 32, which made
            // every standard `PRG0` (48) fall out of range and be dropped
            // silently, together with its MD5 contribution.
            let idx = (chunk_id[3] as i32) - ('0' as i32);
            if !(0..=15).contains(&idx) {
                return false;
            }
            let idx = idx as usize;
            result.prg[idx].data = unsafe { file_data.add(offset) };
            result.prg[idx].size = chunk_len as u32;
            md5_ctx.consume(chunk_data);
        } else if chunk_id.starts_with(b"CHR") {
            // CHR0-CHR15 — same rule as PRG.
            let idx = (chunk_id[3] as i32) - ('0' as i32);
            if !(0..=15).contains(&idx) {
                return false;
            }
            let idx = idx as usize;
            result.chr[idx].data = unsafe { file_data.add(offset) };
            result.chr[idx].size = chunk_len as u32;
            md5_ctx.consume(chunk_data);
        } else if chunk_id == b"MAPR" {
            // Board name (null-terminated string)
            if chunk_len > 0 {
                result.board_name = unsafe { file_data.add(offset) } as *const c_char;
                // Find null terminator
                let null_pos = chunk_data.iter().position(|&b| b == 0).unwrap_or(chunk_len);
                result.board_name_len = null_pos as u32;
            }
        } else if chunk_id == b"TVCI" {
            // TV system
            if chunk_len > 0 {
                result.tv_system = chunk_data[0] as i32;
            }
        } else if chunk_id == b"BATR" {
            // Battery flag
            if chunk_len > 0 {
                result.battery = chunk_data[0] != 0;
            }
        } else if chunk_id == b"MIRR" {
            // Mirroring
            if chunk_len > 0 {
                result.mirroring = chunk_data[0] as i32;
            }
        }

        offset += chunk_len;
    }

    // Compute MD5
    let md5_digest = md5_ctx.compute();
    result.md5 = md5_digest.into();

    true
}

// ------------------------------------------------------------------
// Tests
// ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn test_lookup_found() {
        unsafe {
            let name = CString::new("FK23C").unwrap();
            let info = unsafe { fceux11_rust_unif_lookup_board(name.as_ptr()) };
            assert!(!info.is_null());
            unsafe {
                assert_eq!((*info).flags, BMCFLAG_256KCHRR);
            }
        }
    }

    #[test]
    fn test_lookup_not_found() {
        unsafe {
            let name = CString::new("NONEXISTENT").unwrap();
            let info = unsafe { fceux11_rust_unif_lookup_board(name.as_ptr()) };
            assert!(info.is_null());
        }
    }

    #[test]
    fn test_board_flags() {
        unsafe {
            let name = CString::new("CPROM").unwrap();
            assert_eq!(
                unsafe { fceux11_rust_unif_board_flags(name.as_ptr()) },
                BMCFLAG_16KCHRR
            );

            let name = CString::new("NROM").unwrap();
            assert_eq!(unsafe { fceux11_rust_unif_board_flags(name.as_ptr()) }, 0);

            let name = CString::new("TR1ROM").unwrap();
            assert_eq!(
                unsafe { fceux11_rust_unif_board_flags(name.as_ptr()) },
                BMCFLAG_FORCE4
            );
        }
    }

    #[test]
    fn test_board_flags_unknown() {
        unsafe {
            let name = CString::new("UNKNOWN").unwrap();
            assert_eq!(unsafe { fceux11_rust_unif_board_flags(name.as_ptr()) }, -1);
        }
    }

    #[test]
    fn test_chrram_size() {
        unsafe {
            assert_eq!(fceux11_rust_unif_chrram_size(0), 8 * 1024);
            assert_eq!(fceux11_rust_unif_chrram_size(BMCFLAG_16KCHRR), 16 * 1024);
            assert_eq!(fceux11_rust_unif_chrram_size(BMCFLAG_32KCHRR), 32 * 1024);
            assert_eq!(fceux11_rust_unif_chrram_size(BMCFLAG_128KCHRR), 128 * 1024);
            assert_eq!(fceux11_rust_unif_chrram_size(BMCFLAG_256KCHRR), 256 * 1024);
        }
    }

    #[test]
    fn test_chrram_size_combined_flags() {
        unsafe {
            // FORCE4 combined with 256KCHRR
            let flags = BMCFLAG_FORCE4 | BMCFLAG_256KCHRR;
            assert_eq!(fceux11_rust_unif_chrram_size(flags), 256 * 1024);
        }
    }

    #[test]
    fn test_null_safety() {
        unsafe {
            assert!(unsafe { fceux11_rust_unif_lookup_board(std::ptr::null()) }.is_null());
            assert_eq!(
                unsafe { fceux11_rust_unif_board_flags(std::ptr::null()) },
                -1
            );
        }
    }

    #[test]
    fn test_all_boards_have_valid_names() {
        unsafe {
            for board in UNIF_BOARDS.iter() {
                let name = unsafe { CStr::from_ptr(board.name) };
                let s = name.to_str().expect("board name must be valid UTF-8");
                assert!(!s.is_empty(), "board name must not be empty");
            }
        }
    }

    // ------------------------------------------------------------------
    // The chunk parser (UNIF 装载器专项 P1)
    //
    // Before the专项 this function had **no test at all**: the eight tests
    // above only cover the board table. These build a real container in memory
    // and assert the *target* behaviour, so they are the R21 anchor.
    // ------------------------------------------------------------------

    /// Build a UNIF container: 32-byte header + the given chunks.
    fn container(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"UNIF");
        out.extend_from_slice(&7u32.to_le_bytes()); // version
        out.resize(0x20, 0); // the rest of the header is padding
        for (id, data) in chunks {
            out.extend_from_slice(*id);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    fn load(bytes: &[u8]) -> Option<FceuUnifCartResult> {
        let mut cart = FceuUnifCartResult {
            prg: std::array::from_fn(|_| FceuUnifBank { data: std::ptr::null(), size: 0 }),
            chr: std::array::from_fn(|_| FceuUnifBank { data: std::ptr::null(), size: 0 }),
            board_name: std::ptr::null(),
            board_name_len: 0,
            mirroring: 0,
            battery: false,
            tv_system: 0,
            md5: [0; 16],
        };
        let ok = unsafe {
            fceux11_rust_unif_load(bytes.as_ptr(), bytes.len(), &mut cart)
        };
        if ok { Some(cart) } else { None }
    }

    /// The defect this pins: a standard file names its chunks `PRG0` / `CHR0`,
    /// and the index is an **ASCII digit**. The old code compared the raw byte
    /// against 32, so every standard file parsed to an empty cart.
    #[test]
    fn a_standard_container_yields_prg_and_chr_banks() {
        let prg = vec![0xA5u8; 16384];
        let chr = vec![0x5Au8; 8192];
        let bytes = container(&[
            (b"MAPR", b"NROM\0"),
            (b"MIRR", &[0u8]),
            (b"PRG0", &prg),
            (b"CHR0", &chr),
        ]);
        let cart = load(&bytes).expect("a standard container must load");

        assert!(!cart.prg[0].data.is_null(), "PRG0 must be recognised");
        assert_eq!(cart.prg[0].size, 16384);
        assert!(!cart.chr[0].data.is_null(), "CHR0 must be recognised");
        assert_eq!(cart.chr[0].size, 8192);
        // Nothing else was invented.
        assert!(cart.prg[1].data.is_null());
        assert!(cart.chr[1].data.is_null());
    }

    /// Legacy (`uchead.ID[3] - '0'`, domain 0..15) treats an out-of-range
    /// index as a **hard failure**, not a silent drop: the load aborts.
    #[test]
    fn an_out_of_range_chunk_index_is_a_hard_failure() {
        // 'A' - '0' = 17, past the legacy domain.
        let bytes = container(&[(b"MAPR", b"NROM\0"), (b"PRGA", &[0u8; 16])]);
        assert!(
            load(&bytes).is_none(),
            "a PRG chunk past index 15 must fail the load, not be dropped"
        );
        // A byte below '0' is equally out of range.
        let bytes = container(&[(b"MAPR", b"NROM\0"), (b"CHR/", &[0u8; 16])]);
        assert!(load(&bytes).is_none(), "a CHR index below 0 must fail too");
    }

    /// The index 15 is the last legal one.
    ///
    /// ⚠️ Legacy's arithmetic is `ID[3] - '0'` with domain **0..15**, so the
    /// digits `0`-`9` cover 0..9 and the six characters right after them
    /// (`:` `;` `<` `=` `>` `?`, ASCII 58..63) cover 10..15. That quirk is
    /// reproduced on purpose — it is legacy behaviour, and "fixing" it to
    /// hex digits would reject files legacy accepted.
    #[test]
    fn index_fifteen_is_still_legal() {
        let bytes = container(&[(b"MAPR", b"NROM\0"), (b"PRG?", &[0x11u8; 2048])]);
        let cart = load(&bytes).expect("index 15 must load");
        assert_eq!(cart.prg[15].size, 2048);
    }

    /// And index 16 (the character right after `?`) is out of range.
    #[test]
    fn index_sixteen_is_out_of_range() {
        let bytes = container(&[(b"MAPR", b"NROM\0"), (b"PRG@", &[0x11u8; 2048])]);
        assert!(load(&bytes).is_none(), "index 16 must fail the load");
    }

    /// A dropped chunk also used to contribute nothing to the MD5, so a
    /// standard file hashed to the MD5 of the empty string.
    #[test]
    fn the_md5_covers_the_prg_and_chr_chunks() {
        let empty_md5: [u8; 16] = [
            0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0x00, 0xb2, 0x04, 0xe9, 0x80, 0x09, 0x98, 0xec, 0xf8,
            0x42, 0x7e,
        ];
        let bytes = container(&[
            (b"MAPR", b"NROM\0"),
            (b"PRG0", &[0x01u8; 2048]),
            (b"CHR0", &[0x02u8; 1024]),
        ]);
        let cart = load(&bytes).expect("must load");
        assert_ne!(cart.md5, empty_md5, "PRG/CHR must feed the MD5");
    }

    /// Controls: the chunks that were never affected must keep working.
    #[test]
    fn mapr_mirr_and_batr_still_parse() {
        let bytes = container(&[
            (b"MAPR", b"NROM\0"),
            (b"MIRR", &[1u8]),
            (b"BATR", &[1u8]),
        ]);
        let cart = load(&bytes).expect("must load");
        assert_eq!(cart.mirroring, 1);
        assert!(cart.battery);
        // `board_name_len` is the offset of the first NUL, so "NROM\0" is 4.
        assert_eq!(cart.board_name_len, 4);
    }

    #[test]
    fn a_truncated_chunk_is_a_hard_failure() {
        let mut bytes = container(&[(b"MAPR", b"NROM\0")]);
        // Claim a 1 KiB PRG payload but supply 4 bytes.
        bytes.extend_from_slice(b"PRG0");
        bytes.extend_from_slice(&1024u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 4]);
        assert!(load(&bytes).is_none(), "a chunk running past EOF must fail");
    }

    #[test]
    fn a_non_unif_file_is_rejected() {
        assert!(load(b"NOT_A_UNIF_FILE_AT_ALL________________").is_none());
        assert!(load(b"UNIF").is_none(), "shorter than the 32-byte header");
    }

    // ------------------------------------------------------------------
    // P1-5a: the board-code column
    // ------------------------------------------------------------------

    /// The Rust table is the complete 158-name set, every name is unique, and
    /// the Rust-covered count matches the frozen baseline (125 Rust + 33
    /// legacy).  A migration raises the count deliberately; nothing may shrink
    /// it silently (the C++ gate `mapper_unif_table_test` pins the same 125).
    #[test]
    fn test_board_table_counts_and_coverage_are_frozen() {
        assert_eq!(UNIF_BOARDS.len(), 158, "the UNIF board table has 158 names");
        let mut seen = std::collections::HashSet::new();
        let mut covered = 0usize;
        for b in UNIF_BOARDS.iter() {
            let name = unsafe { CStr::from_ptr(b.name) }.to_str().unwrap();
            assert!(seen.insert(name.to_string()), "duplicate UNIF board name {name}");
            if b.board_code >= 0 {
                covered += 1;
                // P3-3B opened the UNIF-only sentinel range 630..659; 634 is
                // the highest code allocated so far (KS7012=630, SSS-NROM-256=631,
                // EDU2000=632, KS7037=633, LH10=634).
                assert!(
                    b.board_code <= 659,
                    "{name} carries an implausible board code {}",
                    b.board_code
                );
            } else {
                assert_eq!(b.board_code, UNIF_BOARD_LEGACY, "{name} must carry the legacy marker");
            }
        }
        assert_eq!(covered, UNIF_RUST_BOARD_COUNT);
        assert_eq!(covered, 125);
        assert_eq!(UNIF_BOARDS.len() - covered, 33);
    }

    /// Spot checks of both kinds of board code: iNES numbers, UNIF-only
    /// sentinels, and the legacy marker.
    #[test]
    fn test_board_codes_have_their_expected_values() {
        let lookup_code = |name: &str| {
            let c = CString::new(name).unwrap();
            let p = unsafe { fceux11_rust_unif_lookup_board(c.as_ptr()) };
            assert!(!p.is_null(), "missing {name}");
            unsafe { (*p).board_code }
        };
        // iNES-number boards carry their mapper number.
        assert_eq!(lookup_code("NROM"), 0);
        assert_eq!(lookup_code("UNROM"), 2);
        assert_eq!(lookup_code("CNROM"), 3);
        assert_eq!(lookup_code("ANROM"), 7);
        assert_eq!(lookup_code("CPROM"), 13);
        assert_eq!(lookup_code("TKSROM"), 118);
        // UNIF-only boards carry their sentinel.
        assert_eq!(lookup_code("A65AS"), 300);
        assert_eq!(lookup_code("11160"), 301);
        assert_eq!(lookup_code("190in1"), 302);
        assert_eq!(lookup_code("MALISB"), 306);
        assert_eq!(lookup_code("KOF97"), 317);
        assert_eq!(lookup_code("COOLBOY"), 334);
        assert_eq!(lookup_code("MINDKIDS"), 335);
        // Legacy boards carry -1.
        assert_eq!(lookup_code("UNROM-512-8"), UNIF_BOARD_LEGACY);
        assert_eq!(lookup_code("VRC7"), UNIF_BOARD_LEGACY);
        // mapper 90 P2-1: TEK90 shares Mapper90_Init and moved to Rust.
        assert_eq!(lookup_code("TEK90"), 90);
        // P3 batch 3 worker A (origH01): LH32 shares the iNES 125 number;
        // KS7012 is the 630 sentinel (no iNES registration).
        assert_eq!(lookup_code("LH32"), 125);
        assert_eq!(lookup_code("KS7012"), 630);
        // P3 batch 2 worker B (origF11): 22211 shares UNL22211_Init with 132.
        assert_eq!(lookup_code("22211"), 132);
        // P3 batch 2 worker B (origF12): UNIF-only boards 8157 / 70in1 / 70in1B.
        assert_eq!(lookup_code("8157"), 605);
        assert_eq!(lookup_code("70in1"), 606);
        assert_eq!(lookup_code("70in1B"), 607);
        // P3 batch 2 worker B (origF14): UNIF-only board TF1201.
        assert_eq!(lookup_code("TF1201"), 608);
        assert_eq!(lookup_code("N625092"), 221);
        assert_eq!(lookup_code("AC08"), 601);
        assert_eq!(lookup_code("64in1NoRepeat"), 602);
        assert_eq!(lookup_code("KS7010"), 603);
        assert_eq!(lookup_code("KS7013B"), 604);
        // P3 batch 3 worker C (origH06/H07): new UNIF-only sentinel 633 / 634
        // and the iNES-number board PEC-586 -> 257.
        assert_eq!(lookup_code("KS7037"), 633);
        assert_eq!(lookup_code("LH10"), 634);
        assert_eq!(lookup_code("PEC-586"), 257);
        // P3 batch 3 worker B (origH02..origH05): SC-127 shares UNLSC127_Init
        // with iNES 35; FS304 shares UNLFS304_Init with mapper 162; SSS-NROM-256
        // and EDU2000 are UNIF-only sentinels 631 / 632.
        assert_eq!(lookup_code("SC-127"), 35);
        assert_eq!(lookup_code("SSS-NROM-256"), 631);
        assert_eq!(lookup_code("EDU2000"), 632);
        assert_eq!(lookup_code("FS304"), 162);
    }

    /// Layout lock for the C++ struct (the generated header declares the
    /// same three fields).
    #[test]
    fn test_board_info_layout_is_pinned() {
        assert_eq!(std::mem::offset_of!(UnifBoardInfo, name), 0);
        assert_eq!(std::mem::offset_of!(UnifBoardInfo, flags), 8);
        assert_eq!(std::mem::offset_of!(UnifBoardInfo, board_code), 12);
        assert_eq!(std::mem::size_of::<UnifBoardInfo>(), 16);
    }
}
