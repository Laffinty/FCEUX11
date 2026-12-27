//! MMC3 family state machine — all 41 Init boards (P2 pilot boards + P3/P4).
//!
//! Plan: docs/plans/FCEUX11-mmc3族-Rust迁移与框架扩容-构建计划-2026-12-17.md
//! (§四 P2/P3/P4). Everything that decides mapping state lives here: the
//! 9-byte register core (DRegBuf / MMC3_cmd / A000B / A001B / IRQ state /
//! kt_extra), the per-board EXPREGS / TKSMIR / cmdin extensions, the wrap
//! functions (pwrap / cwrap / mwrap), the IRQ counter, every board write
//! handler and event hook, and the power / reset / resync bodies. The C++
//! bridge (src/mapper_mmc3_rust.cpp) only forwards writes/events, holds the
//! engine hooks, registers cells and applies the returned plan ops.
//!
//! State storage (P1-b cells):
//!   KTEX (1) · REGS (8) · CMD (1) · A000 (1) · A001 (1) · IRQR (1) ·
//!   IRQC (1) · IRQL (1) · IRQA (1) + per-board extras (CHRR / EXPR / CMDI /
//!   PPUC). The generic cells are always the first nine entries, in that
//!   order, matching GenMMC3_Init's AddExState order (WRAM is registered by
//!   the bridge before the cells table).
//!
//! EXPREGS is legacy's 8-byte global register file, but the boards only
//! register part of it as the "EXPR" savestate chunk:
//!   * M12 saves 2 bytes but uses index 2 (language bit);
//!   * M45 saves 5 bytes but uses index 5 (multi-cart lock counter);
//!   * GN45 saves 1 byte but uses index 2 (write-mode latch);
//!   * M196 registers no EXPR at all while still using indices 0..1.
//! The EXPR cell is therefore allocated with capacity 8 and an exposed length
//! equal to the legacy AddExState length (StateCells::add_view): the savestate
//! length matches legacy byte-for-byte while both Rust and the C++ read
//! handlers address the full 8-byte backing store. Boards with no EXPR cell
//! keep the same 8-byte store in a local boxed buffer.
//!
//! Process-level leakage (Q5 = a): mmc3opts (1 byte, bit0 = WRAM, bit1 =
//! battery) and isRevB (int, default 1; mapper 12 and 114 Init set it to 0)
//! live in the process-global cells from state_cells.rs. They are OR-ed at
//! init and never cleared, exactly like the legacy statics; legacy C++ aliases
//! the same addresses.

pub mod profiles;

use core::cell::UnsafeCell;

use crate::core::MapperError;
use crate::events::{
    EVENT_HBLANK, EVENT_PPU_CHR_READ, HOOK_HB_KICKMASTER, HOOK_HB_NORMAL, HOOK_HB_PALSTARWARS,
};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_ANULL, HANDLER_CART_BR, HANDLER_CART_BW,
    HANDLER_MMC3_CMD_WRITE, HANDLER_MMC3_GN45_WRITE0, HANDLER_MMC3_GN45_WRITE1,
    HANDLER_MMC3_IRQ_WRITE, HANDLER_MMC3_KT008_WRITE, HANDLER_MMC3_M114_EX_WRITE,
    HANDLER_MMC3_M114_WRITE, HANDLER_MMC3_M115_READ, HANDLER_MMC3_M115_WRITE,
    HANDLER_MMC3_M12_READ, HANDLER_MMC3_M12_WRITE, HANDLER_MMC3_M134_WRITE,
    HANDLER_MMC3_6035052_WRITE, HANDLER_MMC3_6035052_READ, HANDLER_MMC3_A9746_WRITE,
    HANDLER_MMC3_KOF97_CMD_WRITE, HANDLER_MMC3_KOF97_IRQ_WRITE,
    HANDLER_MMC3_158B_PROT_WRITE, HANDLER_MMC3_158B_PROT_READ, HANDLER_MMC3_189_WRITE,
    HANDLER_MMC3_208_WRITE, HANDLER_MMC3_208_PROT_WRITE, HANDLER_MMC3_F15_WRITE,
    HANDLER_MMC3_H2288_LO_WRITE, HANDLER_MMC3_H2288_HI_WRITE,
    HANDLER_MMC3_SA9602B_WRITE, HANDLER_MMC3_SHERO_WRITE, HANDLER_MMC3_SHERO_READ,
    HANDLER_MMC3_SL1632_WRITE, HANDLER_MMC3_8IN1_WRITE, HANDLER_MMC3_830118C_WRITE,
    HANDLER_MMC3_M121_WRITE, HANDLER_MMC3_M121_LO_WRITE, HANDLER_MMC3_M187_LO_WRITE,
    HANDLER_MMC3_M187_8000_WRITE, HANDLER_MMC3_M187_8001_WRITE, HANDLER_MMC3_M199_WRITE,
    HANDLER_MMC3_M121_READ, HANDLER_MMC3_M187_READ,
    HANDLER_MMC3_411120C_WRITE, HANDLER_MMC3_1024CA1_WRITE, HANDLER_MMC3_SUPER24_WRITE,
    HANDLER_MMC3_8237_WRITE, HANDLER_MMC3_8237_EX_WRITE,
    HANDLER_MMC3_HPXX_WRITE, HANDLER_MMC3_HPXX_HI_WRITE, HANDLER_MMC3_HPXX_READ,
    HANDLER_MMC3_T2271_LO_WRITE, HANDLER_MMC3_T2271_READ,
    HANDLER_MMC3_FK23C_WRITE, HANDLER_MMC3_FK23C_HI_WRITE,
    HANDLER_MMC3_BMC810131C_WRITE, HANDLER_MMC3_BMW8544_WRITE, HANDLER_MMC3_BMW8544_READ,
    HANDLER_MMC3_BS4XXXR_LO_WRITE, HANDLER_MMC3_BS4XXXR_HI_WRITE,
    HANDLER_MMC3_AA6023_WRAM_WRITE, HANDLER_MMC3_AA6023_WRITE, HANDLER_MMC3_AA6023_FLASH_WRITE,
    HANDLER_MMC3_M196_WRITE, HANDLER_MMC3_M196_WRITE_LO, HANDLER_MMC3_M205_WRITE,
    HANDLER_MMC3_M249_WRITE, HANDLER_MMC3_M250_IRQ_WRITE, HANDLER_MMC3_M250_WRITE,
    HANDLER_MMC3_M254_WRAM_READ, HANDLER_MMC3_M254_WRITE, HANDLER_MMC3_M37_WRITE,
    HANDLER_MMC3_M406_CMD_WRITE, HANDLER_MMC3_M406_IRQ_WRITE, HANDLER_MMC3_M44_WRITE,
    HANDLER_MMC3_M45_READ, HANDLER_MMC3_M45_WRITE, HANDLER_MMC3_M47_WRITE,
    HANDLER_MMC3_M49_WRITE, HANDLER_MMC3_M52_WRITE, HANDLER_MMC3_MMC6_READ,
    HANDLER_MMC3_MMC6_WRITE, HANDLER_MMC3_UNLMALISB_WRITE,
};
use crate::state::encode_snapshot;
use crate::state_cells::{isrevb_ptr, mmc3opts_ptr, StateCells};

/// UNIF-only MMC3 boards have no iNES mapper number. They are registered
/// through UnifMapperEntryRegister under sentinel ids 306..=316 (300/301 were
/// the datalatch UNIF-only pair, 302..=305 the addrlatch four).
pub const BOARD_UNL_MALISB: u32 = 306;
pub const BOARD_TBROM: u32 = 307;
pub const BOARD_TEROM: u32 = 308;
pub const BOARD_TFROM: u32 = 309;
pub const BOARD_TGROM: u32 = 310;
pub const BOARD_TKROM: u32 = 311;
pub const BOARD_TLROM: u32 = 312;
pub const BOARD_TSROM: u32 = 313;
pub const BOARD_TLSROM: u32 = 314;
pub const BOARD_TQROM: u32 = 315;
pub const BOARD_HKROM: u32 = 316;

/// KOF97 has no iNES mapper number (UNIF board name only), so it takes the
/// next free sentinel after the 306..=316 block the MMC3 family already
/// uses (the external plan's D4 note: 302..=305 are the addrlatch pair).
pub const BOARD_KOF97: u32 = 317;

// External plan P2b: SA-9602B and SHERO are UNIF-only, so they take the
// next free sentinels (317 is KOF97's).
pub const BOARD_SA9602B: u32 = 318;
pub const BOARD_SHEROES: u32 = 319;

// External plan P3 (group 3): 8-IN-1 and 830118C are UNIF-only.
pub const BOARD_8IN1: u32 = 320;
pub const BOARD_830118C: u32 = 321;

// External plan P3b2: four UNIF-only boards.
pub const BOARD_411120C: u32 = 322;
pub const BOARD_1024CA1: u32 = 323;
pub const BOARD_SUPER24: u32 = 324;
pub const BOARD_8237: u32 = 325;
pub const BOARD_8237A: u32 = 326;

// External plan P3c: hp10xx (UNIF HPxx) is UNIF-only.
pub const BOARD_HPXX: u32 = 327;

// External plan P3c-2: FK23C keeps its iNES number (176); FK23CA and
// T-227-1 are UNIF-only and take the next free sentinels.
pub const BOARD_FK23C: u32 = 176;
pub const BOARD_T2271: u32 = 328;
pub const BOARD_FK23CA: u32 = 329;

// External plan P3d-1: both boards are UNIF-only.
pub const BOARD_BMC810131C: u32 = 330;
pub const BOARD_BMW8544: u32 = 331;

// External plan P3d-2a: bs4xxxr (both UNIF-only).
pub const BOARD_BS400R: u32 = 332;
pub const BOARD_BS4040R: u32 = 333;

// External plan P3d-2b: COOLBOY/MINDKIDS are UNIF-only; AA6023 keeps 268.
pub const BOARD_COOLBOY: u32 = 334;
pub const BOARD_MINDKIDS: u32 = 335;
pub const BOARD_AA6023: u32 = 268;

/// Every board identity the MMC3 family owns after P3.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Board {
    M4,
    M12,
    M37,
    M44,
    M45,
    M47,
    M49,
    M52,
    M76,
    M74,
    M114,
    M115,
    M118,
    M119,
    M134,
    M165,
    M191,
    M192,
    M194,
    M195,
    M196,
    UnlMaliSb,
    M197,
    M198,
    M205,
    Gn45_361,
    Gn45_366,
    M245,
    M249,
    M250,
    M254,
    M406,
    Tbrom,
    Terom,
    Tfrom,
    Tgrom,
    Tkrom,
    Tlrom,
    Tsrom,
    Tlsrom,
    Tqrom,
    Hkrom,
    /// External MMC3-derived boards (external plan P1): 603-5052 (iNES 238,
    /// UNIF "603-5052"), a9746 (iNES 219) and KOF97 (UNIF-only sentinel).
    Unl6035052,
    UnlA9746,
    UnlKof97,
    /// External plan P2 (group 2, one wrap override): 158B (iNES 258),
    /// 189 (iNES 189), 208 (iNES 208) and F-15 (iNES 259).
    Unl158B,
    M189,
    M208,
    BmcF15,
    /// External plan P2b: h2288 (iNES 123) and SL-1632 (iNES 14) keep their
    /// iNES numbers; SA-9602B and SHERO are UNIF-only (sentinels).
    M123,
    M14,
    UnlSa9602b,
    UnlSheroes,
    /// External plan P3 (group 3): UNIF-only boards.
    Unl8in1,
    Unl830118C,
    /// External plan P3b (group 3): 121, 187 and 199 keep their iNES numbers.
    M121,
    M187,
    M199,
    /// External plan P3b2: UNIF-only boards.
    Unl411120c,
    Unl1024ca1,
    UnlSuper24,
    Unl8237,
    Unl8237A,
    /// External plan P3c: UNIF-only board.
    UnlHpxx,
    /// External plan P3c-2: FK23C (iNES 176), FK23CA (UNIF-only) and T-227-1
    /// (UNIF-only).
    BmcFk23c,
    BmcFk23ca,
    UnlT2271,
    /// External plan P3d-1: et-4320 (UNIF "81-01-31-C") and BMW8544
    /// (UNIF "DRAGONFIGHTER").
    UnlBmc810131c,
    UnlBmw8544,
    /// External plan P3d-2a: BS-400R (offset 1) and BS-4040R (offset 6).
    UnlBs400r,
    UnlBs4040r,
    /// External plan P3d-2b: COOLBOY / MINDKIDS / AA6023.
    BmcCoolboy,
    BmcMindkids,
    M268,
}

impl Board {
    pub fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            4 => Board::M4,
            12 => Board::M12,
            37 => Board::M37,
            44 => Board::M44,
            45 => Board::M45,
            47 => Board::M47,
            49 => Board::M49,
            52 => Board::M52,
            76 => Board::M76,
            74 => Board::M74,
            114 => Board::M114,
            115 => Board::M115,
            118 => Board::M118,
            119 => Board::M119,
            134 => Board::M134,
            165 => Board::M165,
            191 => Board::M191,
            192 => Board::M192,
            194 => Board::M194,
            195 => Board::M195,
            196 => Board::M196,
            BOARD_UNL_MALISB => Board::UnlMaliSb,
            197 => Board::M197,
            198 => Board::M198,
            205 => Board::M205,
            361 => Board::Gn45_361,
            366 => Board::Gn45_366,
            245 => Board::M245,
            249 => Board::M249,
            250 => Board::M250,
            254 => Board::M254,
            406 => Board::M406,
            BOARD_TBROM => Board::Tbrom,
            BOARD_TEROM => Board::Terom,
            BOARD_TFROM => Board::Tfrom,
            BOARD_TGROM => Board::Tgrom,
            BOARD_TKROM => Board::Tkrom,
            BOARD_TLROM => Board::Tlrom,
            BOARD_TSROM => Board::Tsrom,
            BOARD_TLSROM => Board::Tlsrom,
            BOARD_TQROM => Board::Tqrom,
            BOARD_HKROM => Board::Hkrom,
            238 => Board::Unl6035052,
            219 => Board::UnlA9746,
            BOARD_KOF97 => Board::UnlKof97,
            258 => Board::Unl158B,
            189 => Board::M189,
            208 => Board::M208,
            259 => Board::BmcF15,
            123 => Board::M123,
            14 => Board::M14,
            BOARD_SA9602B => Board::UnlSa9602b,
            BOARD_SHEROES => Board::UnlSheroes,
            BOARD_8IN1 => Board::Unl8in1,
            BOARD_830118C => Board::Unl830118C,
            121 => Board::M121,
            187 => Board::M187,
            199 => Board::M199,
            BOARD_411120C => Board::Unl411120c,
            BOARD_1024CA1 => Board::Unl1024ca1,
            BOARD_SUPER24 => Board::UnlSuper24,
            BOARD_8237 => Board::Unl8237,
            BOARD_8237A => Board::Unl8237A,
            BOARD_HPXX => Board::UnlHpxx,
            BOARD_FK23C => Board::BmcFk23c,
            BOARD_T2271 => Board::UnlT2271,
            BOARD_FK23CA => Board::BmcFk23ca,
            BOARD_BMC810131C => Board::UnlBmc810131c,
            BOARD_BMW8544 => Board::UnlBmw8544,
            BOARD_BS400R => Board::UnlBs400r,
            BOARD_BS4040R => Board::UnlBs4040r,
            BOARD_COOLBOY => Board::BmcCoolboy,
            BOARD_MINDKIDS => Board::BmcMindkids,
            BOARD_AA6023 => Board::M268,
            _ => return None,
        })
    }

    pub const fn code(self) -> u32 {
        match self {
            Board::M4 => 4,
            Board::M12 => 12,
            Board::M37 => 37,
            Board::M44 => 44,
            Board::M45 => 45,
            Board::M47 => 47,
            Board::M49 => 49,
            Board::M52 => 52,
            Board::M76 => 76,
            Board::M74 => 74,
            Board::M114 => 114,
            Board::M115 => 115,
            Board::M118 => 118,
            Board::M119 => 119,
            Board::M134 => 134,
            Board::M165 => 165,
            Board::M191 => 191,
            Board::M192 => 192,
            Board::M194 => 194,
            Board::M195 => 195,
            Board::M196 => 196,
            Board::UnlMaliSb => BOARD_UNL_MALISB,
            Board::M197 => 197,
            Board::M198 => 198,
            Board::M205 => 205,
            Board::Gn45_361 => 361,
            Board::Gn45_366 => 366,
            Board::M245 => 245,
            Board::M249 => 249,
            Board::M250 => 250,
            Board::M254 => 254,
            Board::M406 => 406,
            Board::Tbrom => BOARD_TBROM,
            Board::Terom => BOARD_TEROM,
            Board::Tfrom => BOARD_TFROM,
            Board::Tgrom => BOARD_TGROM,
            Board::Tkrom => BOARD_TKROM,
            Board::Tlrom => BOARD_TLROM,
            Board::Tsrom => BOARD_TSROM,
            Board::Tlsrom => BOARD_TLSROM,
            Board::Tqrom => BOARD_TQROM,
            Board::Hkrom => BOARD_HKROM,
            Board::Unl6035052 => 238,
            Board::UnlA9746 => 219,
            Board::UnlKof97 => BOARD_KOF97,
            Board::Unl158B => 258,
            Board::M189 => 189,
            Board::M208 => 208,
            Board::BmcF15 => 259,
            Board::M123 => 123,
            Board::M14 => 14,
            Board::UnlSa9602b => BOARD_SA9602B,
            Board::UnlSheroes => BOARD_SHEROES,
            Board::Unl8in1 => BOARD_8IN1,
            Board::Unl830118C => BOARD_830118C,
            Board::M121 => 121,
            Board::M187 => 187,
            Board::M199 => 199,
            Board::Unl411120c => BOARD_411120C,
            Board::Unl1024ca1 => BOARD_1024CA1,
            Board::UnlSuper24 => BOARD_SUPER24,
            Board::Unl8237 => BOARD_8237,
            Board::Unl8237A => BOARD_8237A,
            Board::UnlHpxx => BOARD_HPXX,
            Board::BmcFk23c => BOARD_FK23C,
            Board::BmcFk23ca => BOARD_FK23CA,
            Board::UnlT2271 => BOARD_T2271,
            Board::UnlBmc810131c => BOARD_BMC810131C,
            Board::UnlBmw8544 => BOARD_BMW8544,
            Board::UnlBs400r => BOARD_BS400R,
            Board::UnlBs4040r => BOARD_BS4040R,
            Board::BmcCoolboy => BOARD_COOLBOY,
            Board::BmcMindkids => BOARD_MINDKIDS,
            Board::M268 => BOARD_AA6023,
        }
    }

    const fn state_len(self) -> usize {
        match self {
            Board::M4 => 17,
            _ => 16,
        }
    }

    const fn is_tks(self) -> bool {
        matches!(self, Board::M118 | Board::Tlsrom)
    }
}

/// Whether the ABI spec's board is one of this module's boards.
pub fn owns_board(board: u32) -> bool {
    Board::from_code(board).is_some()
}

/// The list of all owned board codes (used by unit tests / the P3 guard).
pub const ALL_BOARD_CODES: &[u32] = &[
    4, 12, 37, 44, 45, 47, 49, 52, 76, 74, 114, 115, 118, 119, 134, 165, 191, 192, 194, 195,
    196, BOARD_UNL_MALISB, 197, 198, 205, 361, 366, 245, 249, 250, 254, 406, BOARD_TBROM,
    BOARD_TEROM, BOARD_TFROM, BOARD_TGROM, BOARD_TKROM, BOARD_TLROM, BOARD_TSROM, BOARD_TLSROM,
    BOARD_TQROM, BOARD_HKROM, 238, 219, BOARD_KOF97, 258, 189, 208, 259, 123, 14,
    BOARD_SA9602B, BOARD_SHEROES, BOARD_8IN1, BOARD_830118C, 121, 187, 199,
    BOARD_411120C, BOARD_1024CA1, BOARD_SUPER24, BOARD_8237, BOARD_8237A, BOARD_HPXX,
    BOARD_FK23C, BOARD_T2271, BOARD_FK23CA, BOARD_BMC810131C, BOARD_BMW8544,
    BOARD_BS400R, BOARD_BS4040R, BOARD_COOLBOY, BOARD_MINDKIDS, BOARD_AA6023,
];

/// Legacy Mapper114's command permutation table (also exported by mmc3.cpp
/// for external board h2288.cpp; this is the family-private copy).
const M114_PERM: [u8; 8] = [0, 3, 1, 5, 6, 7, 2, 4];

/// Mapper 208's protection xor table (the legacy `lut[256]`).
const M208_LUT: [u8; 256] = [
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x49, 0x19, 0x09, 0x59, 0x49, 0x19, 0x09,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x51, 0x41, 0x11, 0x01, 0x51, 0x41, 0x11, 0x01,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x49, 0x19, 0x09, 0x59, 0x49, 0x19, 0x09,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x51, 0x41, 0x11, 0x01, 0x51, 0x41, 0x11, 0x01,
    0x00, 0x10, 0x40, 0x50, 0x00, 0x10, 0x40, 0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x08, 0x18, 0x48, 0x58, 0x08, 0x18, 0x48, 0x58, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x10, 0x40, 0x50, 0x00, 0x10, 0x40, 0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x08, 0x18, 0x48, 0x58, 0x08, 0x18, 0x48, 0x58, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x58, 0x48, 0x18, 0x08, 0x58, 0x48, 0x18, 0x08,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x50, 0x40, 0x10, 0x00, 0x50, 0x40, 0x10, 0x00,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x58, 0x48, 0x18, 0x08, 0x58, 0x48, 0x18, 0x08,
    0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x50, 0x40, 0x10, 0x00, 0x50, 0x40, 0x10, 0x00,
    0x01, 0x11, 0x41, 0x51, 0x01, 0x11, 0x41, 0x51, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x09, 0x19, 0x49, 0x59, 0x09, 0x19, 0x49, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x11, 0x41, 0x51, 0x01, 0x11, 0x41, 0x51, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x09, 0x19, 0x49, 0x59, 0x09, 0x19, 0x49, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Family view of the ABI spec.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Mmc3Spec {
    pub board: u32,
    pub mapper_number: u32,
    pub mirror: u32,
    pub battery: u8,
    pub crc32: u32,
    pub wram_size_hdr: i32,
    pub bat_wram_hdr: i32,
    pub wram_kb: u32,
    pub unif_chrram: u8,
    pub split_prg_chip: u8,
    pub split_chr_chip: u8,
    /// Actual PRG chip 0 size in 16 KiB banks (coolboy's Flash buffer size /
    /// chip_offset; from the engine's SetupCartPRGMapping, not GenMMC3_Init).
    pub prg_banks_16k: u32,
    /// CartInfo::submapper (AA6023's CommonInit argument).
    pub submapper: u8,
    /// GenMMC3_Init's chr argument in KiB (coolboy's flag89 SetupCartCHRMapping).
    pub chr_kb: u32,
}

/// CRC32 -> GameHBIRQHook variant (legacy GenMMC3_Init:394-401).
pub const fn hook_variant_for_crc(crc: u32) -> u8 {
    match crc {
        0x5104833e | 0x5a6860f1 | 0xae280e20 => HOOK_HB_KICKMASTER,
        0xfcd772eb => HOOK_HB_PALSTARWARS,
        _ => HOOK_HB_NORMAL,
    }
}

const LOW_G_MAN_CRC_A: u32 = 0x93991433;
const LOW_G_MAN_CRC_B: u32 = 0xaf65aa84;

const HBLANK_EXTRA_SCANLINE_KICKMASTER: u32 = 238;
const HBLANK_EXTRA_SCANLINE_PALSTARWARS: u32 = 240;

/// MI_0 = MirrorMode::Mode0 = 2 (cart.h:158); setmirror(MI_0 + n).
const MI_0: u32 = 2;

/// MMC3 state machine for every migrated board.
pub struct Mmc3 {
    board: Board,
    board_code: u32,
    spec: Mmc3Spec,
    cells: StateCells,
    // Pointers into the StateCells buffers (stable for the context lifetime).
    ktex: *mut u8,
    regs: *mut u8,
    cmd: *mut u8,
    a000: *mut u8,
    a001: *mut u8,
    irqr: *mut u8,
    irqc: *mut u8,
    irql: *mut u8,
    irqa: *mut u8,
    /// Full 8-byte EXPREGS backing store: either the EXPR cell's backing
    /// buffer (capacity 8, exposed length = legacy AddExState length) or a
    /// local boxed buffer for boards that register no EXPR chunk.
    expr: *mut u8,
    expr_len: usize,
    _expr_local: Box<[u8]>,
    cmdin: *mut u8,
    chrr: *mut u8,
    ppuc: *mut u8,
    /// External plan P2b: SHERO's DIPSW byte and SL-1632's named state
    /// bytes (CHRC / PRG0 / PRG1 / BRK / MIRR / SWAP).
    dipsw: *mut u8,
    chrc: *mut u8,
    p0: *mut u8,
    p1: *mut u8,
    bbrk: *mut u8,
    mirr: *mut u8,
    swap: *mut u8,
    /// Legacy's runtime-only TKSMIR[8] (never saved in a savestate).
    tksmir: UnsafeCell<[u8; 8]>,
    /// External plan P3b2: runtime-only board byte (411120-c reset flag;
    /// never saved in a savestate -- the legacy's was a file-static).
    reset_flag: UnsafeCell<u8>,
    /// External plan P3b2: super24 three state bytes (tag BIG2).
    big2: *mut u8,
    /// External plan P3c: hp10xx's UCHR, DPSW and LOCK bytes.
    unromchr: *mut u8,
    dpsw: *mut u8,
    lock: *mut u8,
    /// External plan P3c-2: fk23c's PRG mask from the game database
    /// (MasterRomInfoParams["bonus"], default 1 -> 0x3F).
    prg_mask: u8,
    /// External plan P3d-1: et-4320's PPU_CHRBus runtime byte (the legacy
    /// file-static; never saved in a savestate, unlike M118/TLSROM's PPUC).
    ppu_bus_rt: UnsafeCell<u8>,
    /// External plan P3d-2a: bs4xxxr's second 8 KiB WRAM cell (tag WRAM,
    /// registered after the generic cells) and its runtime pointer byte.
    wram2: *mut u8,
    bs_pointer: UnsafeCell<u8>,
    /// External plan P3d-2b: coolboy's five Flash state cells (only when
    /// battery-backed), its Flash buffer length, runtime shadow banks and
    /// the runtime flag (the legacy static flash_save = info->battery).
    flst: *mut u8,
    flba: *mut u8,
    flbv: *mut u8,
    cfim: *mut u8,
    flash: *mut u8,
    flash_len: usize,
    flash_save: bool,
    flash_bank: UnsafeCell<[u32; 4]>,
    wram: Option<Box<[u8]>>,
    wram_len: u32,
    battery: bool,
    hook_variant: u8,
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer passed here came from a StateCells buffer (or
    // the boxed local EXPREGS buffer) owned by the same Mmc3 and never freed
    // before it; cell buffers never move once allocated.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn add_expr_cell(cells: &mut StateCells, len: usize) -> Result<*mut u8, MapperError> {
    cells
        .add_view(b"EXPR\0", len, 8)
        .map_err(|_| MapperError::BadSpec)
}

impl Mmc3 {
    pub fn new(spec: Mmc3Spec) -> Result<Self, MapperError> {
        let board = Board::from_code(spec.board).ok_or(MapperError::BadSpec)?;
        Self::with_profile(board, spec)
    }

    fn with_profile(board: Board, spec: Mmc3Spec) -> Result<Self, MapperError> {
        // Mapper4_Init: Low-G-Man gets ws = 0 (no WRAM), overriding the
        // nominal 8 KiB.
        let low_g_man = board == Board::M4
            && (spec.crc32 == LOW_G_MAN_CRC_A || spec.crc32 == LOW_G_MAN_CRC_B);
        let wram_kb = if low_g_man { 0 } else { spec.wram_kb };
        // The C++ bridge passes the *effective* GenMMC3_Init battery argument
        // (info->battery for boards whose Init forwards it, 0 otherwise).
        let battery = spec.battery != 0;

        // GenMMC3_Init: the process-level flags are only ever OR-ed; mapper 12
        // and 114 additionally force isRevB = 0 in their Init.
        // SAFETY: single-threaded emulator path; process cells are the Q5=a
        // shared addresses.
        unsafe {
            let opts = mmc3opts_ptr();
            if wram_kb > 0 {
                *opts |= 1;
            }
            if battery {
                *opts |= 2;
            }
            // SA-9602B sets the battery bit itself (mmc3opts |= 2) instead
            // of passing a battery argument to GenMMC3_Init.
            if board == Board::UnlSa9602b {
                *opts |= 2;
            }
            if matches!(board, Board::M12 | Board::M114) {
                *(isrevb_ptr() as *mut i32) = 0;
            }
        }

        let mut cells = StateCells::new();
        let ktex = add_cell(&mut cells, b"KTEX\0", 1)?;
        let regs = add_cell(&mut cells, b"REGS\0", 8)?;
        let cmd = add_cell(&mut cells, b"CMD\0", 1)?;
        let a000 = add_cell(&mut cells, b"A000\0", 1)?;
        let a001 = add_cell(&mut cells, b"A001\0", 1)?;
        let irqr = add_cell(&mut cells, b"IRQR\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        let irql = add_cell(&mut cells, b"IRQL\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;

        let mut expr: *mut u8 = core::ptr::null_mut();
        let mut expr_len = 0usize;
        let mut cmdin: *mut u8 = core::ptr::null_mut();
        let mut chrr: *mut u8 = core::ptr::null_mut();
        let mut ppuc: *mut u8 = core::ptr::null_mut();
        let mut dipsw: *mut u8 = core::ptr::null_mut();
        let mut chrc: *mut u8 = core::ptr::null_mut();
        let mut p0: *mut u8 = core::ptr::null_mut();
        let mut p1: *mut u8 = core::ptr::null_mut();
        let mut bbrk: *mut u8 = core::ptr::null_mut();
        let mut mirr: *mut u8 = core::ptr::null_mut();
        let mut swap: *mut u8 = core::ptr::null_mut();
        let mut big2: *mut u8 = core::ptr::null_mut();
        let mut unromchr: *mut u8 = core::ptr::null_mut();
        let mut dpsw: *mut u8 = core::ptr::null_mut();
        let mut lock: *mut u8 = core::ptr::null_mut();
        let mut wram2: *mut u8 = core::ptr::null_mut();
        let mut flst: *mut u8 = core::ptr::null_mut();
        let mut flba: *mut u8 = core::ptr::null_mut();
        let mut flbv: *mut u8 = core::ptr::null_mut();
        let mut cfim: *mut u8 = core::ptr::null_mut();
        let mut flash: *mut u8 = core::ptr::null_mut();
        let mut flash_len = 0usize;

        // Board extras, in legacy AddExState order.
        match board {
            Board::M12 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            Board::M37 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M44 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M45 => {
                expr = add_expr_cell(&mut cells, 5)?;
                expr_len = 5;
            }
            Board::M47 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M49 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M52 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            Board::M74 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 2048)?;
            }
            Board::M114 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
                cmdin = add_cell(&mut cells, b"CMDI\0", 1)?;
            }
            Board::M115 => {
                expr = add_expr_cell(&mut cells, 3)?;
                expr_len = 3;
            }
            Board::M118 | Board::Tlsrom => {
                ppuc = add_cell(&mut cells, b"PPUC\0", 1)?;
            }
            Board::M119 | Board::Tqrom => {
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
            }
            Board::M134 => {
                expr = add_expr_cell(&mut cells, 4)?;
                expr_len = 4;
            }
            Board::M165 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 4096)?;
                expr = add_expr_cell(&mut cells, 4)?;
                expr_len = 4;
            }
            Board::M191 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 2048)?;
            }
            Board::M192 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 4096)?;
            }
            Board::M194 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 2048)?;
            }
            Board::M195 => {
                chrr = add_cell(&mut cells, b"CHRR\0", 4096)?;
            }
            Board::M205 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            // External MMC3-derived boards (external plan P1): 603-5052 and
            // a9746 both register "EXPR" with six bytes
            // (AddExState(EXPREGS, 6, 0, "EXPR")).
            Board::Unl6035052 | Board::UnlA9746 => {
                expr = add_expr_cell(&mut cells, 6)?;
                expr_len = 6;
            }
            // External plan P2 (group 2).
            Board::Unl158B => {
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
            }
            Board::M189 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            Board::M208 => {
                expr = add_expr_cell(&mut cells, 6)?;
                expr_len = 6;
            }
            Board::BmcF15 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            // External plan P2b.
            Board::M123 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            Board::UnlSa9602b => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            Board::UnlSheroes => {
                expr = add_expr_cell(&mut cells, 4)?;
                expr_len = 4;
                dipsw = add_cell(&mut cells, b"DIPSW\0", 1)?;
                // The board's 8 KiB CHR-RAM (legacy allocated it itself and
                // mapped it at chip 0x10).
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
            }
            Board::Unl8in1 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::Unl830118C => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            // External plan P3b.
            Board::M121 => {
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
            }
            Board::M187 => {
                expr = add_expr_cell(&mut cells, 3)?;
                expr_len = 3;
            }
            // External plan P3b2.
            Board::UnlHpxx => {
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
                unromchr = add_cell(&mut cells, b"UCHR\0", 1)?;
                dpsw = add_cell(&mut cells, b"DPSW\0", 1)?;
                lock = add_cell(&mut cells, b"LOCK\0", 1)?;
            }
            // External plan P3c-2.
            Board::BmcFk23c => {
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
                unromchr = add_cell(&mut cells, b"UCHR\0", 1)?;
                dpsw = add_cell(&mut cells, b"DPSW\0", 1)?;
            }
            Board::BmcFk23ca => {
                // The legacy registers its own 8 KiB CHR-RAM as "CRAM"
                // before EXPR / UCHR / DPSW.
                chrr = add_cell(&mut cells, b"CRAM\0", 8192)?;
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
                unromchr = add_cell(&mut cells, b"UCHR\0", 1)?;
                dpsw = add_cell(&mut cells, b"DPSW\0", 1)?;
            }
            Board::UnlT2271 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            // External plan P3d-1.
            Board::UnlBmc810131c => {
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::UnlBmw8544 => {
                expr = add_expr_cell(&mut cells, 3)?;
                expr_len = 3;
            }
            // External plan P3d-2a: the board's own WRAM is registered after
            // the generic cells (the kernel's WRAM is the bridge's first
            // WRAM); both chunks are named "WRAM".
            Board::UnlBs400r | Board::UnlBs4040r => {
                wram2 = add_cell(&mut cells, b"WRAM\0", 8192)?;
                expr = add_expr_cell(&mut cells, 8)?;
                expr_len = 8;
            }
            // External plan P3d-2b.
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                expr = add_expr_cell(&mut cells, 4)?;
                expr_len = 4;
                if battery {
                    flst = add_cell(&mut cells, b"FLST\0", 1)?;
                    flba = add_cell(&mut cells, b"FLBA\0", 20)?;
                    flbv = add_cell(&mut cells, b"FLBV\0", 10)?;
                    cfim = add_cell(&mut cells, b"CFIM\0", 1)?;
                    let flen = spec.prg_banks_16k as usize * 16384;
                    flash_len = if flen > 0 { flen } else { 16384 };
                    flash = add_cell(&mut cells, b"FLAS\0", flash_len)?;
                }
            }
            Board::Unl411120c => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::Unl1024ca1 => {
                // CHRR first, then EXPR (the legacy registration order).
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::UnlSuper24 => {
                // CHRR first, then the state chunk under the tag BIG2.
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
                big2 = add_cell(&mut cells, b"BIG2\0", 3)?;
            }
            Board::Unl8237 | Board::Unl8237A => {
                expr = add_expr_cell(&mut cells, 3)?;
                expr_len = 3;
                // The legacy also registers its (unused) cmdin byte.
                cmdin = add_cell(&mut cells, b"CMDI\0", 1)?;
            }
            Board::M199 => {
                // The legacy registers the 8 KiB CHR-RAM chunk first, then EXPR.
                chrr = add_cell(&mut cells, b"CHRR\0", 8192)?;
                expr = add_expr_cell(&mut cells, 4)?;
                expr_len = 4;
            }
            Board::M14 => {
                // SL-1632's six named chunks, in the legacy SFORMAT order.
                chrc = add_cell(&mut cells, b"CHRC\0", 8)?;
                p0 = add_cell(&mut cells, b"PRG0\0", 1)?;
                p1 = add_cell(&mut cells, b"PRG1\0", 1)?;
                bbrk = add_cell(&mut cells, b"BRK\0", 1)?;
                mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
                swap = add_cell(&mut cells, b"SWAP\0", 1)?;
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M245 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M249 => {
                expr = add_expr_cell(&mut cells, 1)?;
                expr_len = 1;
            }
            Board::M254 => {
                expr = add_expr_cell(&mut cells, 2)?;
                expr_len = 2;
            }
            _ => {}
        }

        let expr_local: Box<[u8]> = if expr.is_null() {
            // M196 uses EXPREGS[0..1] without registering an EXPR chunk.
            let b = vec![0u8; 8].into_boxed_slice();
            expr = b.as_ptr() as *mut u8;
            b
        } else {
            Vec::new().into_boxed_slice()
        };

        let wram_len = wram_kb * 1024;
        let wram = if wram_len > 0 {
            Some(vec![0u8; wram_len as usize].into_boxed_slice())
        } else {
            None
        };

        Ok(Self {
            board,
            board_code: spec.board,
            spec,
            cells,
            ktex,
            regs,
            cmd,
            a000,
            a001,
            irqr,
            irqc,
            irql,
            irqa,
            expr,
            expr_len,
            _expr_local: expr_local,
            cmdin,
            chrr,
            ppuc,
            dipsw,
            chrc,
            p0,
            p1,
            bbrk,
            mirr,
            swap,
            tksmir: UnsafeCell::new([0u8; 8]),
            reset_flag: UnsafeCell::new(if board == Board::UnlT2271 { 0x07 } else { 0 }),
            big2,
            unromchr,
            dpsw,
            lock,
            prg_mask: 0x3F,
            ppu_bus_rt: UnsafeCell::new(0),
            wram2,
            bs_pointer: UnsafeCell::new(0),
            flst,
            flba,
            flbv,
            cfim,
            flash,
            flash_len,
            flash_save: battery,
            flash_bank: UnsafeCell::new([0; 4]),
            wram,
            wram_len,
            battery,
            hook_variant: hook_variant_for_crc(spec.crc32),
        })
    }

    // ---- state accessors (all go through the shared cell buffers) --------

    fn kt_extra(&self) -> u8 {
        rd(self.ktex)
    }
    fn set_kt_extra(&self, v: u8) {
        wr(self.ktex, v);
    }
    fn dreg(&self, i: u8) -> u8 {
        // SAFETY: i is always masked to 0..7 by the callers.
        unsafe { *self.regs.add((i & 7) as usize) }
    }
    fn set_dreg(&self, i: u8, v: u8) {
        unsafe { *self.regs.add((i & 7) as usize) = v }
    }
    fn cmd(&self) -> u8 {
        rd(self.cmd)
    }
    fn set_cmd(&self, v: u8) {
        wr(self.cmd, v);
    }
    fn a000(&self) -> u8 {
        rd(self.a000)
    }
    fn set_a000(&self, v: u8) {
        wr(self.a000, v);
    }
    fn a001(&self) -> u8 {
        rd(self.a001)
    }
    fn set_a001(&self, v: u8) {
        wr(self.a001, v);
    }
    fn irqr(&self) -> u8 {
        rd(self.irqr)
    }
    fn set_irqr(&self, v: u8) {
        wr(self.irqr, v);
    }
    fn irqc(&self) -> u8 {
        rd(self.irqc)
    }
    fn set_irqc(&self, v: u8) {
        wr(self.irqc, v);
    }
    fn irql(&self) -> u8 {
        rd(self.irql)
    }
    fn set_irql(&self, v: u8) {
        wr(self.irql, v);
    }
    fn irqa(&self) -> u8 {
        rd(self.irqa)
    }
    fn set_irqa(&self, v: u8) {
        wr(self.irqa, v);
    }

    fn expr_at(&self, i: usize) -> u8 {
        // SAFETY: the backing store is 8 bytes (EXPR cell capacity 8, or the
        // local boxed buffer); i is masked to 0..7.
        unsafe { *self.expr.add(i & 7) }
    }
    fn set_expr_at(&self, i: usize, v: u8) {
        // SAFETY: same as expr_at().
        unsafe { *self.expr.add(i & 7) = v }
    }
    fn expr0(&self) -> u8 {
        self.expr_at(0)
    }
    fn set_expr0(&self, v: u8) {
        self.set_expr_at(0, v);
    }

    fn cmdin(&self) -> u8 {
        if self.cmdin.is_null() {
            0
        } else {
            rd(self.cmdin)
        }
    }
    fn set_cmdin(&self, v: u8) {
        if !self.cmdin.is_null() {
            wr(self.cmdin, v);
        }
    }

    fn ppuchrbus(&self) -> u8 {
        if self.ppuc.is_null() {
            0
        } else {
            rd(self.ppuc)
        }
    }
    fn set_ppuchrbus(&self, v: u8) {
        if !self.ppuc.is_null() {
            wr(self.ppuc, v);
        }
    }

    // ---- external plan P3c accessors --------------------------------------

    fn unromchr(&self) -> u8 {
        if self.unromchr.is_null() { 0 } else { rd(self.unromchr) }
    }
    fn set_unromchr(&self, v: u8) {
        if !self.unromchr.is_null() { wr(self.unromchr, v); }
    }
    fn dpsw(&self) -> u8 {
        if self.dpsw.is_null() { 0 } else { rd(self.dpsw) }
    }
    fn set_dpsw(&self, v: u8) {
        if !self.dpsw.is_null() { wr(self.dpsw, v); }
    }
    fn lock(&self) -> u8 {
        if self.lock.is_null() { 0 } else { rd(self.lock) }
    }
    fn set_lock(&self, v: u8) {
        if !self.lock.is_null() { wr(self.lock, v); }
    }

    // ---- external plan P3b2 accessors -------------------------------------

    fn reset_flag(&self) -> u8 {
        // SAFETY: single-threaded per context.
        unsafe { *self.reset_flag.get() }
    }
    fn set_reset_flag(&self, v: u8) {
        // SAFETY: single-threaded per context.
        unsafe { *self.reset_flag.get() = v; }
    }

    /// et-4320's runtime-only PPU_CHRBus byte.
    fn rt_ppubus(&self) -> u8 {
        // SAFETY: single-threaded per context.
        unsafe { *self.ppu_bus_rt.get() }
    }
    fn set_rt_ppubus(&self, v: u8) {
        // SAFETY: single-threaded per context.
        unsafe { *self.ppu_bus_rt.get() = v; }
    }

    /// bs4xxxr's runtime pointer byte (never saved).
    fn bs_pointer(&self) -> u8 {
        // SAFETY: single-threaded per context.
        unsafe { *self.bs_pointer.get() }
    }
    fn set_bs_pointer(&self, v: u8) {
        // SAFETY: single-threaded per context.
        unsafe { *self.bs_pointer.get() = v; }
    }
    /// Write one byte of bs4xxxr's second (board) WRAM cell.
    fn wram2_write(&self, off: usize, v: u8) {
        if !self.wram2.is_null() && off < 8192 {
            // SAFETY: the WRAM cell holds 8192 bytes owned by this context.
            unsafe { *self.wram2.add(off) = v; }
        }
    }
    fn wram2_byte(&self, off: usize) -> u8 {
        if self.wram2.is_null() || off >= 8192 {
            0
        } else {
            // SAFETY: same as wram2_write().
            unsafe { *self.wram2.add(off) }
        }
    }

    // ---- external plan P3d-2b (coolboy) helpers ---------------------------

    fn coolboy_submap(&self) -> u32 {
        match self.board {
            Board::BmcCoolboy => 0,
            Board::BmcMindkids => 1,
            Board::M268 => self.spec.submapper as u32,
            _ => 0,
        }
    }
    fn coolboy_regs_base(&self) -> u32 {
        match self.coolboy_submap() {
            2 => 0x7000,
            0 | 4 | 6 | 8 => 0x6000,
            1 | 3 | 5 | 7 | 9 => 0x5000,
            _ => 0,
        }
    }
    fn flash_state(&self) -> u8 {
        if self.flst.is_null() { 0 } else { rd(self.flst) }
    }
    fn set_flash_state(&self, v: u8) {
        if !self.flst.is_null() { wr(self.flst, v); }
    }
    fn cfi_mode(&self) -> u8 {
        if self.cfim.is_null() { 0 } else { rd(self.cfim) }
    }
    fn set_cfi_mode(&self, v: u8) {
        if !self.cfim.is_null() { wr(self.cfim, v); }
    }
    fn flash_buf_a(&self, i: usize) -> u16 {
        if self.flba.is_null() { return 0; }
        let i = i % 10;
        // SAFETY: FLBA holds 10 little-endian u16 values.
        unsafe {
            let p = self.flba.add(i * 2);
            (*p as u16) | ((*p.add(1) as u16) << 8)
        }
    }
    fn set_flash_buf_a(&self, i: usize, v: u16) {
        if self.flba.is_null() { return; }
        let i = i % 10;
        // SAFETY: same as flash_buf_a().
        unsafe {
            let p = self.flba.add(i * 2);
            *p = (v & 0xFF) as u8;
            *p.add(1) = (v >> 8) as u8;
        }
    }
    fn flash_buf_v(&self, i: usize) -> u8 {
        if self.flbv.is_null() { 0 } else { unsafe { *self.flbv.add(i % 10) } }
    }
    fn set_flash_buf_v(&self, i: usize, v: u8) {
        if !self.flbv.is_null() { unsafe { *self.flbv.add(i % 10) = v; } }
    }
    fn flash_byte(&self, off: usize) -> u8 {
        if self.flash.is_null() || self.flash_len == 0 { return 0; }
        // SAFETY: index is reduced modulo the cell length.
        unsafe { *self.flash.add(off % self.flash_len) }
    }
    fn set_flash_byte(&self, off: usize, v: u8) {
        if self.flash.is_null() || self.flash_len == 0 { return; }
        // SAFETY: same as flash_byte().
        unsafe { *self.flash.add(off % self.flash_len) = v; }
    }
    fn flash_bank(&self, w: usize) -> u32 {
        // SAFETY: single-threaded per context.
        unsafe { (*self.flash_bank.get())[w & 3] }
    }
    fn set_flash_bank(&self, w: usize, v: u32) {
        // SAFETY: single-threaded per context.
        unsafe { (*self.flash_bank.get())[w & 3] = v; }
    }
    fn flash_offset(&self, addr: u32) -> usize {
        if self.flash_len == 0 { return 0; }
        let w = ((addr >> 13) & 3) as usize;
        let off = self.flash_bank(w) as usize * 8192 + ((addr as usize) & 0x1FFF);
        off % self.flash_len
    }

    /// super24 three state bytes (the state chunk under the tag BIG2).
    fn big2(&self, i: usize) -> u8 {
        if self.big2.is_null() {
            0
        } else {
            // SAFETY: the BIG2 cell holds 3 bytes.
            unsafe { *self.big2.add(i % 3) }
        }
    }
    fn set_big2(&self, i: usize, v: u8) {
        if !self.big2.is_null() {
            // SAFETY: the BIG2 cell holds 3 bytes.
            unsafe { *self.big2.add(i % 3) = v; }
        }
    }

    /// CartBW: a plain WRAM byte write (1024CA1 falls back to it).
    fn cart_bw(&self, addr: u32, val: u8) {
        if addr >= 0x6000 {
            let off = (addr - 0x6000) as usize;
            if let Some(w) = &self.wram {
                if off < w.len() {
                    // SAFETY: the WRAM box is owned by this state and the
                    // access is a single byte inside its bounds.
                    unsafe { *(w.as_ptr().add(off) as *mut u8) = val; }
                }
            }
        }
    }

    // ---- external plan P2b accessors --------------------------------------

    /// SHERO's DIPSW byte (the value its read handler answers with).
    fn dipsw(&self) -> u8 {
        if self.dipsw.is_null() {
            0
        } else {
            rd(self.dipsw)
        }
    }
    fn set_dipsw(&self, v: u8) {
        if !self.dipsw.is_null() {
            wr(self.dipsw, v);
        }
    }

    /// SL-1632's named state bytes.
    fn sl_chrc(&self, i: usize) -> u8 {
        if self.chrc.is_null() {
            0
        } else {
            // SAFETY: the CHRC cell holds 8 bytes and i is masked to 0..7.
            unsafe { *self.chrc.add(i & 7) }
        }
    }
    fn set_sl_chrc(&self, i: usize, v: u8) {
        if !self.chrc.is_null() {
            // SAFETY: the CHRC cell holds 8 bytes and i is masked to 0..7.
            unsafe { *self.chrc.add(i & 7) = v; }
        }
    }
    fn sl_prg0(&self) -> u8 {
        if self.p0.is_null() {
            0
        } else {
            rd(self.p0)
        }
    }
    fn set_sl_prg0(&self, v: u8) {
        if !self.p0.is_null() {
            wr(self.p0, v);
        }
    }
    fn sl_prg1(&self) -> u8 {
        if self.p1.is_null() {
            0
        } else {
            rd(self.p1)
        }
    }
    fn set_sl_prg1(&self, v: u8) {
        if !self.p1.is_null() {
            wr(self.p1, v);
        }
    }
    fn sl_bbrk(&self) -> u8 {
        if self.bbrk.is_null() {
            0
        } else {
            rd(self.bbrk)
        }
    }
    fn set_sl_bbrk(&self, v: u8) {
        if !self.bbrk.is_null() {
            wr(self.bbrk, v);
        }
    }
    fn sl_mirr(&self) -> u8 {
        if self.mirr.is_null() {
            0
        } else {
            rd(self.mirr)
        }
    }
    fn set_sl_mirr(&self, v: u8) {
        if !self.mirr.is_null() {
            wr(self.mirr, v);
        }
    }

    fn tksmir_get(&self, i: usize) -> u8 {
        // SAFETY: single-threaded emulator path; [u8; 8] with masked index.
        unsafe { (*self.tksmir.get())[i & 7] }
    }
    fn tksmir_set(&self, i: usize, v: u8) {
        // SAFETY: same as tksmir_get().
        unsafe { (*self.tksmir.get())[i & 7] = v }
    }

    fn wram_write(&mut self, off: usize, v: u8) {
        if let Some(w) = self.wram.as_mut() {
            if off < w.len() {
                w[off] = v;
            }
        }
    }

    // ---- process-level cells (Q5 = a) -------------------------------------

    fn mmc3_options(&self) -> u8 {
        // SAFETY: process-global cell, stable for the whole process.
        unsafe { *mmc3opts_ptr() }
    }

    fn is_revb(&self) -> i32 {
        // SAFETY: process-global cell, 4-byte int, initial 1.
        unsafe { *(isrevb_ptr() as *const i32) }
    }

    // ---- public metadata for dispatch / bridge ----------------------------

    pub fn state_len(&self) -> usize {
        self.board.state_len()
    }

    pub fn wram_ptr(&mut self) -> *mut u8 {
        match self.wram.as_mut() {
            Some(b) => b.as_mut_ptr(),
            None => core::ptr::null_mut(),
        }
    }

    pub fn wram_len(&self) -> u32 {
        self.wram_len
    }

    pub fn wram_enabled(&self) -> bool {
        self.wram.is_some()
    }

    pub fn has_battery(&self) -> bool {
        self.battery
    }

    pub fn mapper_number(&self) -> u32 {
        // MapperStrategyA body / MapperInit read the Cart mapper number; the
        // MMC3 bridge reports the board's own number (the UNIF sentinel for
        // UNIF-only boards).
        self.board_code
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn hook_variant(&self) -> u8 {
        self.hook_variant
    }

    pub fn chrr_ptr(&self) -> *mut u8 {
        self.chrr
    }

    pub fn expr_ptr(&self) -> *mut u8 {
        self.expr
    }

    pub fn expr_len(&self) -> usize {
        self.expr_len
    }

    pub fn board(&self) -> Board {
        self.board
    }

    /// External plan P3c-2: t-227-1's runtime-only reset flag (never a
    /// savestate cell).
    pub fn runtime_reset_flag(&self) -> u8 {
        self.reset_flag()
    }

    /// External plan P3c-2: fk23c's PRG mask from the game database.
    pub fn set_prg_mask(&mut self, v: u8) {
        self.prg_mask = v;
    }

    // ---- wrap functions ----------------------------------------------------

    fn pwrap(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        let bank: u32 = match self.board {
            Board::M134 => ((v & 0x1F) as u32) | (((self.expr0() & 2) as u32) << 4),
            Board::M37 => {
                let e0 = self.expr0();
                let mut vv = if e0 != 2 { v & 0x07 } else { v & 0x0F } as u32;
                vv |= (e0 as u32) << 3;
                vv
            }
            Board::M44 => {
                let e0 = self.expr0() as u32;
                let mut nv = v as u32;
                if e0 >= 6 {
                    nv &= 0x1F;
                } else {
                    nv &= 0x0F;
                }
                nv |= e0 << 4;
                nv
            }
            Board::M45 => {
                let e1 = self.expr_at(1) as u32;
                let e2 = self.expr_at(2) as u32;
                let e3 = self.expr_at(3) as u32;
                let mut mv = (v as u32) & ((e3 & 0x3F) ^ 0x3F);
                mv |= e1;
                if self.spec.unif_chrram != 0 {
                    mv |= (e2 & 0x40) << 2;
                }
                mv
            }
            Board::M47 => {
                let e0 = self.expr0();
                ((v & 0x0F) as u32) | ((e0 as u32) << 4)
            }
            Board::M49 => {
                let e0 = self.expr0() as u32;
                if (e0 & 1) != 0 {
                    ((v & 0x0F) as u32) | ((e0 & 0xC0) >> 2)
                } else {
                    return emit(plan, OpKind::SetPrg32, 0, 0x8000, (e0 >> 4) & 3);
                }
            }
            Board::M52 => {
                let e0 = self.expr0() as u32;
                let mask = 0x1Fu32 ^ ((e0 & 8) << 1);
                let bank = ((e0 & 6) | (((e0 >> 3) & e0) & 1)) << 4;
                bank | ((v as u32) & mask)
            }
            Board::M114 => {
                let e0 = self.expr0();
                if (e0 & 0x80) != 0 {
                    let bank = (e0 & 0x0F) as u32;
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                }
                (v & 0x3F) as u32
            }
            Board::M115 => {
                let e0 = self.expr0();
                if (e0 & 0x80) != 0 {
                    let low = (e0 & 0x0F) as u32;
                    if (e0 & 0x20) != 0 {
                        return emit(plan, OpKind::SetPrg32, 0, 0x8000, low >> 1);
                    }
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, low)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, low);
                }
                v as u32
            }
            Board::M196 => {
                if self.expr0() != 0 {
                    return emit(plan, OpKind::SetPrg32, 0, 0x8000, self.expr_at(1) as u32);
                }
                v as u32
            }
            Board::UnlMaliSb => {
                ((v & 3) as u32) | (((v & 8) >> 1) as u32) | (((v & 4) << 1) as u32)
            }
            Board::M198 => {
                if v >= 0x50 {
                    (v & 0x4F) as u32
                } else {
                    v as u32
                }
            }
            Board::M205 => {
                let e0 = self.expr0();
                let bank = if (e0 & 0x02) != 0 { v & 0x0F } else { v & 0x1F };
                if self.spec.split_prg_chip != 0 {
                    let chip = if (e0 & 3) != 0 { e0.wrapping_sub(1) } else { 0 };
                    emit(plan, OpKind::SetPrg8r, chip, a, bank as u32)?;
                    return Ok(());
                }
                ((e0 as u32) << 4) | bank as u32
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                ((v & 0x0F) as u32) | (self.expr0() as u32)
            }
            Board::M245 => ((v & 0x3F) as u32) | (((self.expr0() & 2) as u32) << 5),
            Board::M249 => self.m249_prg_bank(v),
            // External plan P2 (group 2): each board replaces the PRG wrap.
            Board::Unl158B => {
                let e0 = self.expr0();
                if (e0 & 0x80) != 0 {
                    let bank = (e0 & 7) as u32;
                    if (e0 & 0x20) != 0 {
                        // 32 KiB mode.
                        return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1);
                    }
                    // 16 KiB mode: two windows, so the arm leaves the match.
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                }
                (v & 0x0F) as u32
            }
            Board::M189 => {
                return emit(plan, OpKind::SetPrg32, 0, 0x8000, (self.expr0() & 7) as u32)
            }
            Board::M208 => {
                return emit(plan, OpKind::SetPrg32, 0, 0x8000, self.expr_at(5) as u32)
            }
            Board::BmcF15 => {
                let e0 = self.expr0() as u32;
                let bank = e0 & 0x0F;
                let mode = (e0 & 8) >> 3;
                let mask = !mode;
                emit(plan, OpKind::SetPrg16, 0, 0x8000, bank & mask)?;
                return emit(plan, OpKind::SetPrg16, 0, 0xC000, (bank & mask) | mode);
            }
            // External plan P2b.
            Board::M123 => {
                let e0 = self.expr0();
                if (e0 & 0x40) != 0 {
                    let bank = ((e0 & 5) | ((e0 & 8) >> 2) | ((e0 & 0x20) >> 2)) as u32;
                    if (e0 & 2) != 0 {
                        return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1);
                    }
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                }
                (v & 0x3F) as u32
            }
            // External plan P3c.
            Board::UnlHpxx => {
                let e0 = self.expr_at(0);
                let e1 = self.expr_at(1);
                if (e0 & 4) != 0 {
                    if (e0 & 0x0F) == 4 {
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, (e1 & 0x1F) as u32)?;
                        return emit(plan, OpKind::SetPrg16, 0, 0xC000, (e1 & 0x1F) as u32);
                    }
                    return emit(plan, OpKind::SetPrg32, 0, 0x8000, ((e1 & 0x1F) >> 1) as u32);
                }
                let (base, mask): (u32, u32) = if (e0 & 2) != 0 {
                    ((e1 & 0x18) as u32, 0x0F)
                } else {
                    ((e1 & 0x10) as u32, 0x1F)
                };
                emit(plan, OpKind::SetPrg8, 0, a, ((v as u32) & mask) | (base << 1))?;
                return emit(plan, OpKind::SetPrg8r, 0x10, 0x6000, (self.a001() & 3) as u32);
            }
            // External plan P3c-2.
            Board::UnlT2271 => {
                let e0 = self.expr0();
                let mut va: u32 = (v & 0x3F) as u32;
                if (e0 & 0x20) != 0 {
                    va &= 0x1F;
                    va |= 0x40;
                    va |= ((e0 & 0x10) as u32) << 1;
                } else {
                    va &= 0x0F;
                    va |= ((e0 & 0x18) as u32) << 1;
                }
                match e0 & 3 {
                    0 => {}
                    2 => {
                        let v2 = (va & 0xFD) | (((e0 & 4) >> 1) as u32);
                        if a < 0xC000 {
                            emit(plan, OpKind::SetPrg16, 0, 0x8000, v2 >> 1)?;
                            return emit(plan, OpKind::SetPrg16, 0, 0xC000, v2 >> 1);
                        }
                        return Ok(());
                    }
                    _ => {
                        // Modes 1 and 3.
                        if a < 0xC000 {
                            return emit(plan, OpKind::SetPrg32, 0, 0x8000, va >> 2);
                        }
                        return Ok(());
                    }
                }
                return emit(plan, OpKind::SetPrg8, 0, a, va);
            }
            Board::BmcFk23c | Board::BmcFk23ca => {
                let e0 = self.expr_at(0);
                let e1 = self.expr_at(1);
                match e0 & 7 {
                    4 => {
                        emit(plan, OpKind::SetPrg32, 0, 0x8000, (e1 >> 1) as u32)?;
                    }
                    3 => {
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, e1 as u32)?;
                        emit(plan, OpKind::SetPrg16, 0, 0xC000, e1 as u32)?;
                    }
                    _ => {
                        if (e0 & 3) != 0 {
                            let blocksize = 6u32 - ((e0 & 3) as u32);
                            let mask = (1u32 << blocksize) - 1;
                            emit(
                                plan,
                                OpKind::SetPrg8,
                                0,
                                a,
                                ((v as u32) & mask) | ((e1 as u32) << 1),
                            )?;
                        } else {
                            emit(
                                plan,
                                OpKind::SetPrg8,
                                0,
                                a,
                                (v as u32) & (self.prg_mask as u32),
                            )?;
                        }
                        if (self.expr_at(3) & 2) != 0 {
                            emit(plan, OpKind::SetPrg8, 0, 0xC000, self.expr_at(4) as u32)?;
                            emit(plan, OpKind::SetPrg8, 0, 0xE000, self.expr_at(5) as u32)?;
                        }
                    }
                }
                return emit(plan, OpKind::SetPrg8r, 0x10, 0x6000, (self.a001() & 3) as u32);
            }
            // External plan P3d-1.
            Board::UnlBmc810131c => {
                let e0 = self.expr0();
                let mask = if (e0 & 8) != 0 { 0x1F } else { 0x0F };
                return emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    a,
                    ((v as u32) & mask) | (((e0 & 7) as u32) << 4),
                );
            }
            Board::UnlBmw8544 => {
                let bank = if a == 0x8000 {
                    (self.expr0() & 0x1F) as u32
                } else {
                    v as u32
                };
                return emit(plan, OpKind::SetPrg8, 0, a, bank);
            }
            Board::UnlBs400r | Board::UnlBs4040r => {
                let e0 = self.expr0();
                let e3 = self.expr_at(3);
                if (e3 & 0x10) != 0 {
                    let or = ((e0 & 7) as u32) << 4;
                    let bank0 = self.bs4_bank(0) as u32;
                    let bank1 = self.bs4_bank(1) as u32;
                    const MASK: u32 = 0x0F;
                    if (e3 & 2) == 0 {
                        emit(plan, OpKind::SetPrg8, 0, 0x8000, (bank0 & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xA000, (bank1 & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xC000, (bank0 & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xE000, (bank1 & MASK) | or)?;
                    } else {
                        emit(plan, OpKind::SetPrg8, 0, 0x8000, (bank0 & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xA000, (bank1 & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xC000, ((bank0 | 2) & MASK) | or)?;
                        emit(plan, OpKind::SetPrg8, 0, 0xE000, ((bank1 | 2) & MASK) | or)?;
                    }
                } else {
                    let offset = if self.board == Board::UnlBs400r { 1u32 } else { 6u32 };
                    let prg_and = if (((e0 as u32) >> offset) & 1) != 0 { 0x0F } else { 0x1F };
                    let prg_or = ((e0 & 7) as u32) << 4;
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        a,
                        ((v as u32) & prg_and) | prg_or,
                    )?;
                }
                return emit(plan, OpKind::SetPrg8r, 0x10, 0x6000, 0);
            }
            // External plan P3d-2b.
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                let e0 = self.expr_at(0);
                let mut e1 = self.expr_at(1);
                let e2 = self.expr_at(2);
                let e3 = self.expr_at(3);
                let sub = self.coolboy_submap();
                let flag23 = sub == 2 || sub == 3;
                let flag45 = sub == 4 || sub == 5;
                let flag67 = sub == 6 || sub == 7;
                if flag23 {
                    e1 = (e1 & 0b1110_0101)
                        | ((e1 & 0b0000_1000) << 1)
                        | ((e1 & 0b0000_0010) << 2)
                        | (((e1 ^ 0b0001_0000) & 0b0001_0000) >> 3);
                }
                let mut ce0 = e0;
                if flag45 {
                    e1 = (e1 & 0b1110_0011)
                        | ((ce0 & 0b0010_0000) >> 3)
                        | (ce0 & 0b0001_0000);
                    ce0 &= 0b1100_1111;
                }
                let e1u = e1 as u32;
                let ce0u = ce0 as u32;
                let mask = ((0x3Fu32 | (e1u & 0x40) | ((e1u & 0x20) << 2))
                    ^ ((ce0u & 0x40) >> 2))
                    ^ ((e1u & 0x80) >> 2);
                let base = (ce0u & 7)
                    | ((e1u & 0x10) >> 1)
                    | ((e1u & 0x0C) << 2)
                    | ((ce0u & 0x30) << 2);
                if self.flash_save && self.cfi_mode() != 0 {
                    // setprg32r(CFI_CHIP, 0x8000, 0): four 8 KiB banks.
                    for w in 0..4u32 {
                        emit(plan, OpKind::SetPrg8r, 0x11, 0x8000 + (w << 13), w)?;
                    }
                    return Ok(());
                }
                let chip: u8 = if !self.flash_save { 0 } else { 0x12 };
                let chip_offset = if flag67 && (e0 & 8) != 0 {
                    self.spec.prg_banks_16k
                } else {
                    0
                };
                let mut vv = v as u32;
                if (e3 & 0x40) != 0 && vv >= 0xFE && (self.cmd() & 0x40) == 0 {
                    match a & 0xE000 {
                        0xC000 | 0xE000 => vv = 0,
                        _ => {}
                    }
                }
                let bank = if (e3 & 0x10) == 0 {
                    (((base << 4) & (!mask)) | (vv & mask)).wrapping_add(chip_offset)
                } else {
                    let mask2 = mask & 0xF0;
                    let emask = if (e1 & 0b10) != 0 {
                        ((e3 as u32) & 0x0C) | ((a & 0x4000) >> 13)
                    } else {
                        (e3 as u32) & 0x0E
                    };
                    (((base << 4) & (!mask2))
                        | (vv & mask2)
                        | emask
                        | ((a & 0x2000) >> 13))
                        .wrapping_add(chip_offset)
                };
                if chip == 0x12 {
                    let banks = (self.flash_len / 8192) as u32;
                    let m = if banks > 0 { banks - 1 } else { 0 };
                    self.set_flash_bank(((a >> 13) & 3) as usize, bank & m);
                }
                return emit(plan, OpKind::SetPrg8r, chip, a, bank);
            }
            // External plan P3b2.
            Board::Unl411120c => {
                let e0 = self.expr0();
                if (e0 & (8 | self.reset_flag())) != 0 {
                    return emit(plan, OpKind::SetPrg32, 0, 0x8000, (((e0 >> 4) & 3) as u32) | 0x0C);
                }
                (v & 0x0F) as u32 | (((e0 & 3) as u32) << 4)
            }
            Board::Unl1024ca1 => {
                let e0 = self.expr0();
                if ((e0 >> 3) & 1) != 0 {
                    return emit(plan, OpKind::SetPrg8, 0, a, (v & 0x1F) as u32 | (((e0 & 7) as u32) << 4));
                }
                (v & 0x0F) as u32 | (((e0 & 7) as u32) << 4)
            }
            Board::UnlSuper24 => {
                const MASKO8: [u32; 8] = [63, 31, 15, 1, 3, 0, 0, 0];
                let e0 = self.big2(0) as u32;
                let nv = ((v as u32) & MASKO8[(e0 & 7) as usize]) | ((self.big2(1) as u32) << 1);
                return emit(plan, OpKind::SetPrg8r, ((nv >> 6) & 0xF) as u8, a, nv);
            }
            Board::Unl8237 | Board::Unl8237A => {
                let a8237 = self.board == Board::Unl8237A;
                let e0 = self.expr_at(0) as u32;
                let e1 = self.expr_at(1) as u32;
                let e1_8 = if a8237 { (e1 & 8) << 3 } else { 0 };
                let e1_8w = if a8237 { (e1 & 8) << 4 } else { 0 };
                if (e0 & 0x40) != 0 {
                    let sbank = e1 & 0x10;
                    if (e0 & 0x80) != 0 {
                        let bank = ((e1 & 3) << 4) | e1_8 | (e0 & 0x7) | (sbank >> 1);
                        if (e0 & 0x20) != 0 {
                            return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1);
                        }
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                        return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                    }
                    return emit(plan, OpKind::SetPrg8, 0, a, ((e1 & 3) << 5) | e1_8w | ((v & 0x0F) as u32) | sbank);
                }
                if (e0 & 0x80) != 0 {
                    let bank = ((e1 & 3) << 4) | e1_8 | (e0 & 0x0F);
                    if (e0 & 0x20) != 0 {
                        return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1);
                    }
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                }
                ((e1 & 3) << 5) | e1_8w | ((v & 0x1F) as u32)
            }
            // External plan P3b.
            Board::M121 => {
                let add = (((self.expr_at(3) & 0x80) as u32) >> 2);
                if (self.expr_at(5) & 0x3F) != 0 {
                    emit(plan, OpKind::SetPrg8, 0, a, (v & 0x1F) as u32 | add)?;
                    emit(plan, OpKind::SetPrg8, 0, 0xE000, self.expr_at(0) as u32 | add)?;
                    emit(plan, OpKind::SetPrg8, 0, 0xC000, self.expr_at(1) as u32 | add)?;
                    return emit(plan, OpKind::SetPrg8, 0, 0xA000, self.expr_at(2) as u32 | add);
                }
                (v & 0x1F) as u32 | add
            }
            Board::M187 => {
                let e0 = self.expr_at(0);
                if (e0 & 0x80) != 0 {
                    let bank = (e0 & 0x1F) as u32;
                    if (e0 & 0x20) != 0 {
                        if (e0 & 0x40) != 0 {
                            return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 2);
                        }
                        return emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1);
                    }
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    return emit(plan, OpKind::SetPrg16, 0, 0xC000, bank);
                }
                (v & 0x3F) as u32
            }
            Board::M199 => {
                let e0 = self.expr_at(0) as u32;
                let e1 = self.expr_at(1) as u32;
                emit(plan, OpKind::SetPrg8, 0, a, v as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, e0)?;
                return emit(plan, OpKind::SetPrg8, 0, 0xE000, e1);
            }
            // External plan P3 (group 3).
            Board::Unl8in1 => {
                if (self.expr0() & 0x10) != 0 {
                    // MMC3 mode.
                    let bank = (((self.expr0() & 0x0C) as u32) << 2) | (v & 0x0F) as u32;
                    return emit(plan, OpKind::SetPrg8, 0, a, bank);
                }
                return emit(plan, OpKind::SetPrg32, 0, 0x8000, (self.expr0() & 0x0F) as u32);
            }
            Board::Unl830118C => {
                let e0 = self.expr0() as u32;
                if (e0 & 0x0C) == 0x0C {
                    if a == 0x8000 {
                        emit(plan, OpKind::SetPrg8, 0, a, (v & 0x0F) as u32 | ((e0 & 0x0C) << 2))?;
                        return emit(plan, OpKind::SetPrg8, 0, 0xC000, (v & 0x0F) as u32 | 0x32);
                    } else if a == 0xA000 {
                        emit(plan, OpKind::SetPrg8, 0, a, (v & 0x0F) as u32 | ((e0 & 0x0C) << 2))?;
                        return emit(plan, OpKind::SetPrg8, 0, 0xE000, (v & 0x0F) as u32 | 0x32);
                    }
                    // No other window is touched in this mode.
                    return Ok(());
                }
                // The default path: the caller emits the 8 KiB window.
                (v & 0x0F) as u32 | ((e0 & 0x0C) << 2)
            }
            Board::UnlSa9602b => {
                // setprg8r(EXPREGS[1], A, V & 0x3F), then the two fixed
                // windows (the legacy passes ~1 / ~0, which the engine masks).
                emit(plan, OpKind::SetPrg8r, self.expr_at(1), a, (v & 0x3F) as u32)?;
                if (self.cmd() & 0x40) != 0 {
                    emit(plan, OpKind::SetPrg8r, 0, 0x8000, 0xFE)?;
                } else {
                    emit(plan, OpKind::SetPrg8r, 0, 0xC000, 0xFE)?;
                }
                return emit(plan, OpKind::SetPrg8r, 0, 0xE000, 0xFF);
            }
            _ => ((v & 0x7F) as u32) | (((self.kt_extra() & 4) as u32) << 4),
        };
        emit(plan, OpKind::SetPrg8, 0, a, bank)
    }

    fn m249_prg_bank(&self, v: u8) -> u32 {
        if (self.expr0() & 0x02) != 0 {
            let vv = v as u32;
            if v < 0x20 {
                (vv & 1) | ((vv >> 3) & 2) | ((vv >> 1) & 4) | ((vv << 2) & 8)
                    | ((vv << 2) & 0x10)
            } else {
                let w = (v - 0x20) as u32;
                (w & 3) | ((w >> 1) & 4) | ((w >> 4) & 8) | ((w >> 2) & 0x10)
                    | ((w << 3) & 0x20) | ((w << 2) & 0xC0)
            }
        } else {
            v as u32
        }
    }

    fn m249_chr_bank(&self, v: u8) -> u32 {
        if (self.expr0() & 0x02) != 0 {
            let vv = v as u32;
            (vv & 3) | ((vv >> 1) & 4) | ((vv >> 4) & 8) | ((vv >> 2) & 0x10)
                | ((vv << 3) & 0x20) | ((vv << 2) & 0xC0)
        } else {
            v as u32
        }
    }

    fn cwrap(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        match self.board {
            Board::M4 => emit(plan, OpKind::SetChr1, 0, a, v as u32),
            Board::M134 => {
                let val = ((v as u32) & 0xFF) | (((self.expr0() & 0x20) as u32) << 3);
                emit(plan, OpKind::SetChr1, 0, a, val)
            }
            Board::M165 => {
                // M165CWM: ignores A and V; re-runs the PPU-mode CHR writes
                // selected by MMC3_cmd's low 3 bits.
                let low = self.cmd() & 7;
                if low == 0 || low == 2 {
                    self.m165_ppu_fd(plan)?;
                }
                if low == 1 || low == 4 {
                    self.m165_ppu_fe(plan)?;
                }
                Ok(())
            }
            Board::M12 => {
                let hi = ((a & 0x1000) >> 12) as usize;
                let bank = ((self.expr_at(hi) as u32) << 8) + v as u32;
                emit(plan, OpKind::SetChr1, 0, a, bank)
            }
            Board::M37 => {
                let e0 = self.expr0() as u32;
                let nv = ((v & 0x7F) as u32) | (e0 << 6);
                emit(plan, OpKind::SetChr1, 0, a, nv)
            }
            Board::M44 => {
                let e0 = self.expr0();
                let mut nv = v as u32;
                if e0 < 6 {
                    nv &= 0x7F;
                }
                nv |= (e0 as u32) << 7;
                emit(plan, OpKind::SetChr1, 0, a, nv)
            }
            Board::M45 => {
                if self.spec.unif_chrram != 0 {
                    return emit(plan, OpKind::SetChr1, 0, a, v as u32);
                }
                let e0 = self.expr0() as u32;
                let e2 = self.expr_at(2) as u32;
                let mut nv = v as u32;
                if (e2 & 8) != 0 {
                    nv &= (1u32 << ((e2 & 7) + 1)) - 1;
                } else if e2 != 0 {
                    nv = 0;
                }
                nv |= e0 | ((e2 & 0xF0) << 4);
                emit(plan, OpKind::SetChr1, 0, a, nv)
            }
            Board::M47 => {
                let e0 = self.expr0() as u32;
                let nv = ((v & 0x7F) as u32) | (e0 << 7);
                emit(plan, OpKind::SetChr1, 0, a, nv)
            }
            Board::M49 => {
                let e0 = self.expr0() as u32;
                let nv = ((v & 0x7F) as u32) | ((e0 & 0xC0) << 1);
                emit(plan, OpKind::SetChr1, 0, a, nv)
            }
            Board::M52 => {
                let e0 = self.expr0() as u32;
                let mask = 0xFFu32 ^ ((e0 & 0x40) << 1);
                let bank = (((e0 >> 4) & 2) | (e0 & 4) | (((e0 >> 6) & (e0 >> 4)) & 1)) << 7;
                emit(plan, OpKind::SetChr1, 0, a, bank | ((v as u32) & mask))
            }
            Board::M74 => {
                let chip = if v == 8 || v == 9 { 0x10 } else { 0 };
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)
            }
            Board::M76 => {
                if a >= 0x1000 {
                    emit(plan, OpKind::SetChr2, 0, (a & 0xC00) << 1, v as u32)
                } else {
                    Ok(())
                }
            }
            Board::M115 => {
                let bank = (v as u32) | (((self.expr_at(1) & 1) as u32) << 8);
                emit(plan, OpKind::SetChr1, 0, a, bank)
            }
            Board::M119 | Board::Tqrom => {
                let chip = (v & 0x40) >> 2;
                emit(plan, OpKind::SetChr1r, chip, a, (v & 0x3F) as u32)
            }
            Board::M191 => {
                let chip = (v & 0x80) >> 3;
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)
            }
            Board::M192 => {
                let chip = if (8..=0x0B).contains(&v) { 0x10 } else { 0 };
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)
            }
            Board::M194 => {
                let chip = if v <= 1 { 0x10 } else { 0 };
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)
            }
            Board::M195 => {
                let chip = if v <= 3 { 0x10 } else { 0 };
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)
            }
            Board::M197 => {
                if a == 0x0000 {
                    emit(plan, OpKind::SetChr4, 0, 0x0000, (v >> 1) as u32)
                } else if a == 0x1000 {
                    emit(plan, OpKind::SetChr2, 0, 0x1000, v as u32)
                } else if a == 0x1400 {
                    emit(plan, OpKind::SetChr2, 0, 0x1800, v as u32)
                } else {
                    Ok(())
                }
            }
            Board::M205 => {
                let e0 = self.expr0();
                let bank = if (e0 & 0x02) != 0 { v & 0x7F } else { v & 0xFF };
                if self.spec.split_chr_chip != 0 {
                    let chip = if (e0 & 3) != 0 { e0.wrapping_sub(1) } else { 0 };
                    return emit(plan, OpKind::SetChr1r, chip, a, bank as u32);
                }
                emit(plan, OpKind::SetChr1, 0, a, ((e0 as u32) << 7) | bank as u32)
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                let bank = ((v & 0x7F) as u32) | ((self.expr0() as u32) << 3);
                emit(plan, OpKind::SetChr1, 0, a, bank)
            }
            Board::M245 => {
                if self.spec.unif_chrram == 0 {
                    emit(plan, OpKind::SetChr1, 0, a, (v & 7) as u32)?;
                }
                self.set_expr_at(0, v);
                self.fix_prg(plan, self.cmd() as i32)
            }
            Board::M249 => emit(plan, OpKind::SetChr1, 0, a, self.m249_chr_bank(v)),
            // External plan P2b.
            Board::UnlSheroes => {
                let e0 = self.expr0() as u32;
                if (e0 & 0x40) != 0 {
                    // The whole CHR window becomes the board's CHR-RAM.
                    return emit(plan, OpKind::SetChr8r, 0x10, 0, 0);
                }
                let extra = if a < 0x800 {
                    (e0 & 8) << 5
                } else if a < 0x1000 {
                    (e0 & 4) << 6
                } else if a < 0x1800 {
                    (e0 & 1) << 8
                } else {
                    (e0 & 2) << 7
                };
                emit(plan, OpKind::SetChr1, 0, a, (v as u32) | extra)
            }
            // External plan P3c.
            Board::UnlHpxx => {
                let e0 = self.expr_at(0);
                if (e0 & 4) != 0 {
                    let e2 = self.expr_at(2);
                    let u = self.unromchr();
                    let val = match e0 & 3 {
                        0 | 1 => (e2 & 0x3F) as u32,
                        2 => ((e2 & 0x3E) | (u & 1)) as u32,
                        _ => ((e2 & 0x3C) | (u & 3)) as u32,
                    };
                    return emit(plan, OpKind::SetChr8, 0, 0, val);
                }
                let (base, mask): (u32, u32) = if (e0 & 1) != 0 {
                    ((self.expr_at(2) & 0x30) as u32, 0x7F)
                } else {
                    ((self.expr_at(2) & 0x20) as u32, 0xFF)
                };
                emit(plan, OpKind::SetChr1, 0, a, ((v as u32) & mask) | (base << 3))
            }
            // External plan P3c-2.
            Board::UnlT2271 => {
                let e0 = self.expr0();
                let mut va: u32 = v as u32;
                if (e0 & 0x20) != 0 {
                    va |= 0x200;
                    va |= ((e0 & 0x10) as u32) << 4;
                } else {
                    va &= 0x7F;
                    va |= ((e0 & 0x18) as u32) << 4;
                }
                emit(plan, OpKind::SetChr1, 0, a, va)
            }
            Board::BmcFk23c | Board::BmcFk23ca => {
                let e0 = self.expr_at(0);
                if (e0 & 0x40) != 0 {
                    return emit(
                        plan,
                        OpKind::SetChr8,
                        0,
                        0,
                        (self.expr_at(2) | self.unromchr()) as u32,
                    );
                }
                if (e0 & 0x20) != 0 {
                    return emit(plan, OpKind::SetChr1r, 0x10, a, v as u32);
                }
                let base = ((self.expr_at(2) & 0x7F) as u32) << 3;
                if (self.expr_at(3) & 2) != 0 {
                    let fixed = ((self.cmd() & 0x80) as u32) << 5;
                    emit(plan, OpKind::SetChr1, 0, a, (v as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0000, (self.dreg(0) as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0400, (self.expr_at(6) as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0800, (self.dreg(1) as u32) | base)?;
                    return emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0C00, (self.expr_at(7) as u32) | base);
                }
                emit(plan, OpKind::SetChr1, 0, a, (v as u32) | base)
            }
            // External plan P3d-1.
            Board::UnlBmc810131c => {
                let e0 = self.expr_at(0);
                if (e0 & 0x10) != 0 {
                    emit(plan, OpKind::SetChr1r, 0x10, a, v as u32)?;
                } else if (e0 & 0x20) != 0 && (e0 & 8) != 0 {
                    emit(
                        plan,
                        OpKind::SetChr1,
                        0,
                        a,
                        (v as u32) | (((e0 & 7) as u32) << 7),
                    )?;
                } else {
                    emit(
                        plan,
                        OpKind::SetChr1,
                        0,
                        a,
                        ((v & 0x7F) as u32) | (((e0 & 7) as u32) << 7),
                    )?;
                }
                let idx = ((a >> 10) & 7) as usize;
                self.tksmir_set(idx, v >> 7);
                if (e0 & 8) != 0 && self.rt_ppubus() == idx as u8 {
                    emit(plan, OpKind::SetMirror, 0, MI_0 + ((v >> 7) as u32), 0)?;
                }
                Ok(())
            }
            Board::UnlBmw8544 => {
                if a == 0x0000 {
                    emit(
                        plan,
                        OpKind::SetChr2,
                        0,
                        0x0000,
                        ((v >> 1) ^ self.expr_at(1)) as u32,
                    )
                } else if a == 0x0800 {
                    let val = ((v >> 1) as u32) | (((self.expr_at(2) & 0x40) as u32) << 1);
                    emit(plan, OpKind::SetChr2, 0, 0x0800, val)
                } else if a == 0x1000 {
                    emit(
                        plan,
                        OpKind::SetChr4,
                        0,
                        0x1000,
                        (self.expr_at(2) & 0x3F) as u32,
                    )
                } else {
                    Ok(())
                }
            }
            Board::UnlBs400r | Board::UnlBs4040r => {
                let e0 = self.expr_at(0);
                if (self.expr_at(3) & 0x10) != 0 {
                    let bank = (self.expr_at(2) & 0x0F) as u32;
                    let chr_or = (((e0 >> 3) & 7) as u32) << 4;
                    emit(plan, OpKind::SetChr8, 0, 0, bank | chr_or)
                } else {
                    let chr_or = (((e0 >> 3) & 7) as u32) << 7;
                    emit(plan, OpKind::SetChr1, 0, a, (v as u32) | chr_or)
                }
            }
            // External plan P3d-2b.
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                let e0 = self.expr_at(0);
                let e2 = self.expr_at(2);
                let e3 = self.expr_at(3);
                let sub = self.coolboy_submap();
                if sub == 8 || sub == 9 {
                    let writable = if (e0 & 0x10) != 0 { 0u32 } else { 1u32 };
                    emit(
                        plan,
                        OpKind::SetChrMappingWritable,
                        0,
                        self.spec.chr_kb * 1024,
                        writable,
                    )?;
                }
                let mask = 0xFFu32 ^ ((e0 & 0x80) as u32);
                let mut vv = v;
                if (e3 & 0x10) != 0 {
                    if (e3 & 0x40) != 0 {
                        let cbase = (((self.cmd() & 0x80) as u32) << 5) ^ a;
                        if cbase == 0x0400 || cbase == 0x0C00 {
                            vv &= 0x7F;
                        }
                    }
                    let val = ((vv as u32 & 0x80) & mask)
                        | ((((e0 & 0x08) as u32) << 4) & (!mask))
                        | (((e2 & 0x0F) as u32) << 3)
                        | ((a >> 10) & 7)
                        | (((e0 as u32) & 0x30) << 4);
                    emit(plan, OpKind::SetChr1, 0, a, val)
                } else {
                    if (e3 & 0x40) != 0 {
                        let cbase = (((self.cmd() & 0x80) as u32) << 5) ^ a;
                        match cbase {
                            0x0000 => vv = self.dreg(0),
                            0x0800 => vv = self.dreg(1),
                            0x0400 | 0x0C00 => vv = 0,
                            _ => {}
                        }
                    }
                    let val = ((vv as u32) & mask)
                        | ((((e0 & 0x08) as u32) << 4) & (!mask))
                        | (((e0 as u32) & 0x30) << 4);
                    emit(plan, OpKind::SetChr1, 0, a, val)
                }
            }
            // External plan P3b2.
            Board::Unl411120c => {
                emit(plan, OpKind::SetChr1, 0, a, (v as u32) | (((self.expr0() & 3) as u32) << 7))
            }
            Board::Unl1024ca1 => {
                let e0 = self.expr0();
                if ((e0 >> 4) & 1) != 0 {
                    return emit(plan, OpKind::SetChr1r, 0x10, a, v as u32);
                }
                if ((e0 >> 5) & 1) != 0 && ((e0 >> 3) & 1) != 0 {
                    return emit(plan, OpKind::SetChr1, 0, a, (v as u32) | (((e0 & 7) as u32) << 7));
                }
                emit(plan, OpKind::SetChr1, 0, a, ((v & 0x7F) as u32) | (((e0 & 7) as u32) << 7))
            }
            Board::UnlSuper24 => {
                if (self.big2(0) & 0x20) != 0 {
                    return emit(plan, OpKind::SetChr1r, 0x10, a, v as u32);
                }
                let nv = (v as u32) | ((self.big2(2) as u32) << 3);
                return emit(plan, OpKind::SetChr1r, ((nv >> 9) & 0xF) as u8, a, nv);
            }
            Board::Unl8237 | Board::Unl8237A => {
                let a8237 = self.board == Board::Unl8237A;
                let e0 = self.expr_at(0) as u32;
                let e1 = self.expr_at(1) as u32;
                let base = if a8237 { (e1 & 0x0E) << 7 } else { (e1 & 0x0C) << 6 };
                let val = if (e0 & 0x40) != 0 {
                    base | ((v as u32) & 0x7F) | ((e1 & 0x20) << 2)
                } else {
                    base | (v as u32)
                };
                emit(plan, OpKind::SetChr1, 0, a, val)
            }
            // External plan P3b.
            Board::M121 => {
                // The legacy checks PRGsize[0] == CHRsize[0] for the A9713
                // multigame extension; this board's Init fixes 128 KiB PRG
                // and 256 KiB CHR, so that branch can never be taken here.
                if (a & 0x1000) == (((self.cmd() & 0x80) as u32) << 5) {
                    return emit(plan, OpKind::SetChr1, 0, a, (v as u32) | 0x100);
                }
                emit(plan, OpKind::SetChr1, 0, a, v as u32)
            }
            Board::M187 => {
                if (a & 0x1000) == (((self.cmd() & 0x80) as u32) << 5) {
                    return emit(plan, OpKind::SetChr1, 0, a, (v as u32) | 0x100);
                }
                emit(plan, OpKind::SetChr1, 0, a, v as u32)
            }
            Board::M199 => {
                let chip = if (v as u32) < 8 { 0x10u8 } else { 0x00u8 };
                emit(plan, OpKind::SetChr1r, chip, a, v as u32)?;
                return self.m199_fixed_chr(plan);
            }
            // External plan P3 (group 3).
            Board::Unl8in1 => emit(
                plan,
                OpKind::SetChr1,
                0,
                a,
                (((self.expr0() & 0x0C) as u32) << 5) | (v & 0x7F) as u32,
            ),
            Board::Unl830118C => emit(
                plan,
                OpKind::SetChr1,
                0,
                a,
                (v & 0x7F) as u32 | (((self.expr0() & 0x0C) as u32) << 5),
            ),
            Board::M14 => {
                // SL-1632's CHR wrap: eight fixed windows, the base taken
                // from the command register and the page bits from BRK.
                let cbase = ((self.cmd() & 0x80) as u32) << 5;
                let bbrk = self.sl_bbrk() as u32;
                let page0 = (bbrk & 0x08) << 5;
                let page1 = (bbrk & 0x20) << 3;
                let page2 = (bbrk & 0x80) << 1;
                let d0 = self.dreg(0) as u32;
                let d1 = self.dreg(1) as u32;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x0000, page0 | (d0 & 0xFE))?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x0400, page0 | d0 | 1)?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x0800, page0 | (d1 & 0xFE))?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x0C00, page0 | d1 | 1)?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x1000, page1 | self.dreg(2) as u32)?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x1400, page1 | self.dreg(3) as u32)?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x1800, page2 | self.dreg(4) as u32)?;
                emit(plan, OpKind::SetChr1, 0, cbase ^ 0x1c00, page2 | self.dreg(5) as u32)?;
                Ok(())
            }
            Board::M118 | Board::Tlsrom => self.tks_wrap(plan, a, v),
            _ => emit(plan, OpKind::SetChr1, 0, a, v as u32),
        }
    }

    fn tks_wrap(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        let idx = (a >> 10) as usize;
        self.tksmir_set(idx, v >> 7);
        emit(plan, OpKind::SetChr1, 0, a, (v & 0x7F) as u32)?;
        if self.ppuchrbus() == (a >> 10) as u8 {
            emit(plan, OpKind::SetMirror, 0, MI_0 + (v >> 7) as u32, 0)?;
        }
        Ok(())
    }

    fn mwrap(&self, plan: &mut Plan, v: u8) -> Result<(), MapperError> {
        self.set_a000(v);
        if self.board.is_tks() {
            // GENNOMWRAP: state only, no mirror write.
            return Ok(());
        }
        if self.board == Board::UnlHpxx {
            // hp10xx: in the UOROM mode the mirror comes from unromchr,
            // otherwise it latches A000B first.
            if (self.expr_at(0) & 4) != 0 {
                return emit(plan, OpKind::SetMirror, 0, (((self.unromchr() >> 2) & 1) ^ 1) as u32, 0);
            }
            self.set_a000(v);
            return emit(plan, OpKind::SetMirror, 0, ((self.a000() & 1) ^ 1) as u32, 0);
        }
        if self.board == Board::M199 {
            // 199's wrap takes the raw two-bit mode (V, H, 0, 1).
            return emit(plan, OpKind::SetMirror, 0, (v & 3) as u32, 0);
        }
        emit(plan, OpKind::SetMirror, 0, ((v & 1) ^ 1) as u32, 0)
    }

    fn m165_cw(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        if v == 0 {
            emit(plan, OpKind::SetChr4r, 0x10, a, 0)
        } else {
            emit(plan, OpKind::SetChr4, 0, a, (v >> 2) as u32)
        }
    }

    fn m165_ppu_fd(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr0() == 0xFD {
            self.m165_cw(plan, 0x0000, self.dreg(0))?;
            self.m165_cw(plan, 0x1000, self.dreg(2))?;
        }
        Ok(())
    }

    fn m165_ppu_fe(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr0() == 0xFE {
            self.m165_cw(plan, 0x0000, self.dreg(1))?;
            self.m165_cw(plan, 0x1000, self.dreg(4))?;
        }
        Ok(())
    }

    fn fix_prg(&self, plan: &mut Plan, v: i32) -> Result<(), MapperError> {
        if (v & 0x40) != 0 {
            self.pwrap(plan, 0xC000, self.dreg(6))?;
            self.pwrap(plan, 0x8000, (!1i32) as u8)?;
        } else {
            self.pwrap(plan, 0x8000, self.dreg(6))?;
            self.pwrap(plan, 0xC000, (!1i32) as u8)?;
        }
        self.pwrap(plan, 0xA000, self.dreg(7))?;
        self.pwrap(plan, 0xE000, (!0i32) as u8)?;
        Ok(())
    }

    fn chr_fix_values(&self) -> [u8; 8] {
        [
            self.dreg(0) & !1u8,
            self.dreg(0) | 1,
            self.dreg(1) & !1u8,
            self.dreg(1) | 1,
            self.dreg(2),
            self.dreg(3),
            self.dreg(4),
            self.dreg(5),
        ]
    }

    const CHR_FIX_OFFSETS: [u32; 8] = [
        0x0000, 0x0400, 0x0800, 0x0C00, 0x1000, 0x1400, 0x1800, 0x1C00,
    ];

    fn fix_chr(&self, plan: &mut Plan, v: i32) -> Result<(), MapperError> {
        let cbase = ((v & 0x80) as u32) << 5;
        let vals = self.chr_fix_values();

        if self.board == Board::M245 {
            // Legacy M245CW sets EXPREGS[0]=V and calls FixMMC3PRG(cmd) on
            // every cwrap call. All eight calls rewrite the same four PRG
            // windows; only the last (EXPREGS[0]=DRegBuf[5]) survives. Emit
            // the eight CHR ops and one final fix_prg to stay inside the
            // 32-op plan (the intermediate mapping writes are unobservable).
            for (i, val) in vals.iter().enumerate() {
                if self.spec.unif_chrram == 0 {
                    emit(
                        plan,
                        OpKind::SetChr1,
                        0,
                        cbase ^ Self::CHR_FIX_OFFSETS[i],
                        (*val & 7) as u32,
                    )?;
                }
                self.set_expr_at(0, *val);
            }
            self.fix_prg(plan, self.cmd() as i32)?;
            let a000 = self.a000();
            return self.mwrap(plan, a000);
        }

        if self.board == Board::M199 {
            // 199's CHR wrap re-writes four fixed windows on every call and
            // its first window follows (A, V): the eight calls FixMMC3CHR
            // makes would need 40 ops, over the 32-op budget.  The four
            // fixed windows are identical each time (and they overwrite the
            // first four variable windows), so emit the variable windows
            // 4..7 once each and then the fixed four -- 8 ops in total.
            for (i, val) in vals.iter().enumerate() {
                if i < 4 {
                    continue;
                }
                let chip = if (*val as u32) < 8 { 0x10u8 } else { 0x00u8 };
                emit(
                    plan,
                    OpKind::SetChr1r,
                    chip,
                    cbase ^ Self::CHR_FIX_OFFSETS[i],
                    *val as u32,
                )?;
            }
            self.m199_fixed_chr(plan)?;
            let a000 = self.a000();
            return self.mwrap(plan, a000);
        }

        if self.board == Board::M14 {
            // SL-1632's CHR wrap ignores the address it is handed, so the
            // eight calls FixMMC3CHR makes produce the same eight ops.
            // Emitting them once keeps the plan inside the 32-op budget;
            // the intermediate mapping writes are unobservable (the same
            // argument mapper 245 uses).
            self.cwrap(plan, 0, 0)?;
            let a000 = self.a000();
            return self.mwrap(plan, a000);
        }

        if self.board == Board::BmcFk23c || self.board == Board::BmcFk23ca {
            let e0 = self.expr_at(0);
            if (e0 & 0x40) != 0 {
                // Every cwrap call maps the whole window to E2 | unromchr:
                // one op is the final state of the eight calls.
                emit(
                    plan,
                    OpKind::SetChr8,
                    0,
                    0,
                    (self.expr_at(2) | self.unromchr()) as u32,
                )?;
            } else if (e0 & 0x20) != 0 {
                for (i, val) in vals.iter().enumerate() {
                    emit(
                        plan,
                        OpKind::SetChr1r,
                        0x10,
                        cbase ^ Self::CHR_FIX_OFFSETS[i],
                        *val as u32,
                    )?;
                }
            } else {
                let base = ((self.expr_at(2) & 0x7F) as u32) << 3;
                if (self.expr_at(3) & 2) != 0 {
                    // The legacy cwrap writes the variable window at A
                    // (cbase-based) and four fixed windows at MMC3_cmd's
                    // cbase.  When the command's bit 7 is mid-change
                    // (cmd_write calls FixMMC3CHR with the new V before
                    // MMC3_cmd is updated) the two halves are disjoint and
                    // the fixed windows overwrite the opposite half; emit
                    // only the surviving variable half plus the four fixed
                    // windows (8 ops instead of 40).
                    let fixed = ((self.cmd() & 0x80) as u32) << 5;
                    let first = if fixed == cbase { 4 } else { 0 };
                    for (i, val) in vals.iter().enumerate().skip(first).take(4) {
                        emit(
                            plan,
                            OpKind::SetChr1,
                            0,
                            cbase ^ Self::CHR_FIX_OFFSETS[i],
                            (*val as u32) | base,
                        )?;
                    }
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0000, (self.dreg(0) as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0400, (self.expr_at(6) as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0800, (self.dreg(1) as u32) | base)?;
                    emit(plan, OpKind::SetChr1, 0, fixed ^ 0x0C00, (self.expr_at(7) as u32) | base)?;
                } else {
                    for (i, val) in vals.iter().enumerate() {
                        emit(
                            plan,
                            OpKind::SetChr1,
                            0,
                            cbase ^ Self::CHR_FIX_OFFSETS[i],
                            (*val as u32) | base,
                        )?;
                    }
                }
            }
            let a000 = self.a000();
            return self.mwrap(plan, a000);
        }

        for (i, val) in vals.iter().enumerate() {
            self.cwrap(plan, cbase ^ Self::CHR_FIX_OFFSETS[i], *val)?;
        }
        let a000 = self.a000();
        self.mwrap(plan, a000)?;
        Ok(())
    }

    // ---- power / reset / resync -------------------------------------------

    fn mmc3_reg_reset(&self, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_irqc(0);
        self.set_irql(0);
        self.set_irqa(0);
        self.set_cmd(0);
        for (i, v) in [0u8, 2, 4, 5, 6, 7, 0, 1].iter().enumerate() {
            self.set_dreg(i as u8, *v);
        }
        self.set_kt_extra(0);
        self.fix_prg(plan, 0)?;
        self.fix_chr(plan, 0)?;
        Ok(())
    }

    fn gen_power(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.spec.unif_chrram != 0 {
            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        }
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_CMD_WRITE,
            0x8000,
            0xBFFF,
        )?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_IRQ_WRITE,
            0xC000,
            0xFFFF,
        )?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_KT008_WRITE,
            0x5000,
            0x5FFF,
        )?;
        self.set_a001(0);
        self.set_a000(0);
        emit(plan, OpKind::SetMirror, 0, 1, 0)?;

        if (self.mmc3_options() & 1) != 0 {
            let wram_size = self.wram_len;
            if wram_size == 1024 {
                // HKROM / MMC6 1 KiB WRAM window at $7000-$7FFF.
                emit(plan, OpKind::CheatRam, 0, 1, 0x7000)?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_MMC6_READ,
                    0x7000,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_MMC6_WRITE,
                    0x7000,
                    0x7FFF,
                )?;
            } else {
                if wram_size > 0 {
                    emit(plan, OpKind::CheatRam, 0, wram_size >> 10, 0x6000)?;
                }
                let end = 0x6000u32.wrapping_add(wram_size.wrapping_sub(1) & 0x1fff);
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, end)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, end)?;
                emit(plan, OpKind::SetPrg8r, 0x10, 0x6000, 0)?;
            }
        }
        self.mmc3_reg_reset(plan)?;
        Ok(())
    }

    fn m195_power_extra(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg4r, 0x10, 0x5000, 2)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x5000, 0x5FFF)?;
        Ok(())
    }

    /// Power phase for every board.
    pub fn power_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            Board::M4 => {
                self.gen_power(plan)?;
                let hack_m4 = self.spec.mirror as i32;
                self.set_a000(((hack_m4 ^ 1) & 1) as u8);
                emit(plan, OpKind::SetMirror, 0, self.spec.mirror, 0)?;
            }
            Board::M165 => {
                self.set_expr0(0xFD);
                self.gen_power(plan)?;
            }
            Board::M134 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M134_WRITE,
                    0x6001,
                    0x6001,
                )?;
            }
            Board::M12 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.set_expr_at(2, 1);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M12_WRITE,
                    0x4100,
                    0x5FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_M12_READ,
                    0x4100,
                    0x5FFF,
                )?;
            }
            Board::M37 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M37_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
            }
            Board::M44 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M44_WRITE,
                    0xA000,
                    0xBFFF,
                )?;
            }
            Board::M45 => {
                self.gen_power(plan)?;
                for i in 0..6 {
                    self.set_expr_at(i, 0);
                }
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M45_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_M45_READ,
                    0x5000,
                    0x5FFF,
                )?;
            }
            Board::M47 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M47_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
            }
            Board::M49 => {
                // M49Power calls M49Reset() before GenMMC3Power(); the first
                // reset's mapping ops are overwritten by GenMMC3Power's own
                // MMC3RegReset (and would exceed MAX_PLAN_OPS). Keep the only
                // surviving part, EXPREGS[0] = 0, in legacy order.
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M49_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_ANULL, 0x6000, 0x7FFF)?;
            }
            Board::M52 => {
                // M52Power calls M52Reset() before GenMMC3Power(); as for
                // M49 only the EXPREGS seed survives.
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M52_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
            }
            Board::M114 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M114_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M114_EX_WRITE,
                    0x5000,
                    0x7FFF,
                )?;
            }
            Board::M115 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M115_WRITE,
                    0x4100,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_M115_READ,
                    0x5000,
                    0x5FFF,
                )?;
            }
            Board::M195 | Board::M198 => {
                self.gen_power(plan)?;
                self.m195_power_extra(plan)?;
            }
            Board::M196 => {
                self.gen_power(plan)?;
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M196_WRITE_LO,
                    0x6000,
                    0x6FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M196_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Board::UnlMaliSb => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_UNLMALISB_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Board::M205 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M205_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_GN45_WRITE0,
                    0x6000,
                    0x6FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_GN45_WRITE1,
                    0x7000,
                    0x7FFF,
                )?;
            }
            Board::M245 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
            }
            Board::M249 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M249_WRITE,
                    0x5000,
                    0x5000,
                )?;
            }
            Board::M250 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M250_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M250_IRQ_WRITE,
                    0xC000,
                    0xFFFF,
                )?;
            }
            Board::M254 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M254_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_M254_WRAM_READ,
                    0x6000,
                    0x7FFF,
                )?;
            }
            Board::M406 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M406_CMD_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M406_IRQ_WRITE,
                    0xC000,
                    0xFFFF,
                )?;
            }
            // External plan P2 (group 2).
            Board::Unl158B => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_158B_PROT_WRITE,
                    0x5000,
                    0x5FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_158B_PROT_READ,
                    0x5000,
                    0x5FFF,
                )?;
            }
            Board::M189 => {
                // M189Power clears EXPREGS[0..1] before the kernel's power.
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_189_WRITE,
                    0x4120,
                    0x7FFF,
                )?;
            }
            Board::M208 => {
                // M208Power sets EXPREGS[5] = 3 before the kernel's power.
                self.set_expr_at(5, 3);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_208_WRITE,
                    0x4800,
                    0x4FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_208_WRITE,
                    0x6800,
                    0x6FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_208_PROT_WRITE,
                    0x5000,
                    0x5FFF,
                )?;
                // Legacy also calls SetReadHandler(0x5800, 0x5FFF, ...) -- an
                // INVERTED range, so the engine installs nothing.  The read
                // path is therefore not installed here either.
            }
            Board::BmcF15 => {
                self.gen_power(plan)?;
                // Legacy installs this same window twice; one is enough.
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_F15_WRITE,
                    0x6000,
                    0x7FFF,
                )?;
            }
            // External MMC3-derived boards (external plan P1).
            Board::Unl6035052 => {
                // UNL6035052Power: GenMMC3Power, then the board's own write
                // and read window over $4020-$7FFF.  That window REPLACES the
                // kernel's KT-008 hack window ($5000-$5FFF), because legacy
                // installs it after GenMMC3Power; the same order is kept.
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_6035052_WRITE,
                    0x4020,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_6035052_READ,
                    0x4020,
                    0x7FFF,
                )?;
            }
            Board::UnlA9746 => {
                // UNLA9746Power: GenMMC3Power, then the board's own write
                // window over $8000-$BFFF.  It REPLACES the kernel's MMC3
                // command window: this board never calls MMC3_CMDWrite.
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_A9746_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
            }
            Board::UnlKof97 => {
                // UNLKOF97Power: GenMMC3Power, then the board's own command
                // window over $8000-$A000 and its own IRQ window over
                // $C000-$F000.  The rest of the kernel's windows stay:
                // $A000-$BFFF is still MMC3_CMDWrite and $F000-$FFFF is
                // still MMC3_IRQWrite.
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_KOF97_CMD_WRITE,
                    0x8000,
                    0xA000,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_KOF97_IRQ_WRITE,
                    0xC000,
                    0xF000,
                )?;
            }
            // External plan P3c.
            Board::UnlHpxx => {
                // The legacy runs GenMMC3Power, clears its registers and
                // re-runs both fixes: the final state equals the fixes with
                // the registers cleared, and the intermediate fixes are
                // overwritten.  Clearing first keeps the plan inside the
                // 32-op budget (the duplicate fixes would be 16 more ops).
                self.set_dpsw(0);
                self.set_lock(0);
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.set_expr_at(2, 0);
                self.set_expr_at(3, 0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_MMC3_HPXX_READ, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_HPXX_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_HPXX_HI_WRITE, 0x8000, 0xFFFF)?;
            }
            // External plan P3c-2.
            Board::BmcFk23c | Board::BmcFk23ca => {
                // The legacy runs GenMMC3Power, seeds its registers, then
                // re-runs FixPRG/FixCHR (the second pass overwrites the
                // first): seeding first keeps the plan inside the 32-op
                // budget with the same final state.  unromchr is not
                // touched by Power, matching the legacy static.
                self.set_dpsw(0);
                for i in 0..4 {
                    self.set_expr_at(i, 0);
                }
                for i in 4..8 {
                    self.set_expr_at(i, 0xFF);
                }
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_FK23C_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_FK23C_HI_WRITE, 0x8000, 0xFFFF)?;
            }
            Board::UnlT2271 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_T2271_LO_WRITE, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_MMC3_T2271_READ, 0x8000, 0xFFFF)?;
            }
            // External plan P3d-1.
            Board::UnlBmc810131c => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_BMC810131C_WRITE, 0x6000, 0x7FFF)?;
            }
            Board::UnlBmw8544 => {
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_BMW8544_WRITE, 0x6000, 0x6FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_MMC3_BMW8544_READ, 0x6000, 0x6FFF)?;
            }
            Board::UnlBs400r | Board::UnlBs4040r => {
                for i in 0..6 {
                    self.set_expr_at(i, 0);
                }
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_BS4XXXR_LO_WRITE, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_BS4XXXR_HI_WRITE, 0x8000, 0x9FFF)?;
            }
            // External plan P3d-2b.
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                for i in 0..4 {
                    self.set_expr_at(i, 0);
                }
                self.gen_power(plan)?;
                let rb = self.coolboy_regs_base();
                if rb != 0x5000 {
                    emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x5000, 0x5FFF)?;
                }
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_AA6023_WRAM_WRITE, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_AA6023_WRITE, rb, rb + 0x0FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_AA6023_FLASH_WRITE, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            }
            // External plan P3b2.
            Board::Unl411120c => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_411120C_WRITE, 0x6000, 0x7FFF)?;
            }
            Board::Unl1024ca1 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_1024CA1_WRITE, 0x6000, 0x7FFF)?;
            }
            Board::UnlSuper24 => {
                self.set_big2(0, 0x24);
                self.set_big2(1, 159);
                self.set_big2(2, 0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_SUPER24_WRITE, 0x5000, 0x7FFF)?;
            }
            Board::Unl8237 | Board::Unl8237A => {
                self.set_expr_at(0, 0);
                self.set_expr_at(2, 0);
                self.set_expr_at(1, 3);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_8237_WRITE, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_8237_EX_WRITE, 0x5000, 0x7FFF)?;
            }
            // External plan P3b.
            Board::M121 => {
                self.set_expr_at(3, 0x80);
                self.set_expr_at(5, 0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_MMC3_M121_READ, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M121_LO_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M121_WRITE, 0x8000, 0x9FFF)?;
            }
            Board::M187 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_MMC3_M187_READ, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M187_LO_WRITE, 0x5000, 0x6FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M187_8000_WRITE, 0x8000, 0x8000)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M187_8001_WRITE, 0x8001, 0x8001)?;
            }
            Board::M199 => {
                self.set_expr_at(0, 0xFE);
                self.set_expr_at(1, 0xFF);
                self.set_expr_at(2, 1);
                self.set_expr_at(3, 3);
                self.gen_power(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_MMC3_M199_WRITE, 0x8000, 0xFFFF)?;
            }
            // External plan P3 (group 3).
            Board::Unl8in1 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_8IN1_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Board::Unl830118C => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_830118C_WRITE,
                    0x6800,
                    0x68FF,
                )?;
            }
            // External plan P2b.
            Board::M123 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_H2288_LO_WRITE,
                    0x5000,
                    0x5FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_H2288_HI_WRITE,
                    0x8000,
                    0x9FFF,
                )?;
            }
            Board::UnlSa9602b => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_SA9602B_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
            }
            Board::UnlSheroes => {
                self.set_dipsw(0);
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_SHERO_WRITE,
                    0x4100,
                    0x4100,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_MMC3_SHERO_READ,
                    0x4100,
                    0x4100,
                )?;
            }
            Board::M14 => {
                self.gen_power(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_SL1632_WRITE,
                    0x4100,
                    0xFFFF,
                )?;
            }
            // GenMMC3Power-only boards: M74/M76/M118/M119/M191/M192/M194/
            // M197/UNIF TBROM..HKROM (TLSROM's hooks are installed by the
            // bridge; its cwrap/mwrap are in this state machine).
            _ => {
                self.gen_power(plan)?;
            }
        }
        Ok(())
    }

    /// Reset phase.
    pub fn reset_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            Board::M12 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                let v = self.expr_at(2) ^ 1;
                self.set_expr_at(2, v);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M37 => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M45 => {
                for i in 0..5 {
                    self.set_expr_at(i, 0);
                }
                let v = self.expr_at(5).wrapping_add(1) & 7;
                self.set_expr_at(5, v);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M49 => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M52 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M114 => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M134 => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::M205 => {
                self.set_expr0(0);
                let v = self.expr_at(1) ^ 2;
                self.set_expr_at(1, v);
                self.mmc3_reg_reset(plan)?;
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                self.set_expr_at(0, 0);
                self.set_expr_at(2, 0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::UnlHpxx => {
                let d = (self.dpsw() + 1) & 0x0F;
                self.set_dpsw(d);
                self.set_lock(0);
                self.set_expr_at(0, 0);
                self.set_expr_at(1, 0);
                self.set_expr_at(2, 0);
                self.set_expr_at(3, 0);
                // MMC3RegReset already runs both fixes; the legacy's
                // explicit repeats are the same ops again (32-op budget).
                self.mmc3_reg_reset(plan)?;
            }
            // External plan P3c-2.
            Board::BmcFk23c | Board::BmcFk23ca => {
                let d = (self.dpsw() + 1) & 7;
                self.set_dpsw(d);
                for i in 0..4 {
                    self.set_expr_at(i, 0);
                }
                for i in 4..8 {
                    self.set_expr_at(i, 0xFF);
                }
                // MMC3RegReset runs both fixes; the legacy's explicit
                // repeats after it are the same ops again.
                self.mmc3_reg_reset(plan)?;
            }
            Board::UnlT2271 => {
                self.set_expr0(0);
                let f = (self.reset_flag() + 1) & 0x0F;
                self.set_reset_flag(f);
                self.mmc3_reg_reset(plan)?;
            }
            Board::UnlBmc810131c => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                for i in 0..4 {
                    self.set_expr_at(i, 0);
                }
                if self.flash_save {
                    self.set_flash_state(0);
                    self.set_cfi_mode(0);
                }
                self.mmc3_reg_reset(plan)?;
            }
            Board::Unl411120c => {
                // 411120-c clears its register and toggles its run-time flag.
                self.set_expr0(0);
                let f = self.reset_flag() ^ 4;
                self.set_reset_flag(f);
                self.mmc3_reg_reset(plan)?;
            }
            Board::Unl1024ca1 => {
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::UnlSuper24 => {
                self.set_big2(0, 0x24);
                self.set_big2(1, 159);
                self.set_big2(2, 0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::Unl830118C => {
                // 830118C clears its register before the kernel's reset.
                self.set_expr0(0);
                self.mmc3_reg_reset(plan)?;
            }
            Board::UnlSheroes => {
                // SHERO's Reset toggles the byte its read handler answers
                // with (tekker ^= 0xFF).
                self.mmc3_reg_reset(plan)?;
                let v = self.dipsw() ^ 0xFF;
                self.set_dipsw(v);
            }
            _ => {
                self.mmc3_reg_reset(plan)?;
            }
        }
        Ok(())
    }

    /// GameStateRestore phase (GenMMC3Restore): FixPRG(cmd); FixCHR(cmd).
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        let cmd = self.cmd() as i32;
        if self.board == Board::M14 {
            // SL-1632 installs its own GameStateRestore: in the "BRK" mode it
            // re-runs the kernel's fixes, otherwise it re-applies its own
            // mapping.
            if (self.sl_bbrk() & 2) != 0 {
                self.fix_prg(plan, cmd)?;
                self.fix_chr(plan, cmd)?;
            } else {
                self.sl_sync(plan)?;
            }
            return Ok(());
        }
        self.fix_prg(plan, cmd)?;
        self.fix_chr(plan, cmd)?;
        Ok(())
    }

    /// SL-1632's Sync(): its own PRG, CHR and mirror mapping.
    fn sl_sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.sl_prg0() as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.sl_prg1() as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, 0xFE)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, 0xFF)?;
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                self.sl_chrc(i) as u32,
            )?;
        }
        emit(plan, OpKind::SetMirror, 0, (self.sl_mirr() as u32) ^ 1, 0)
    }

    // ---- write handlers ----------------------------------------------------

    fn cmd_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0x8000 => {
                let old = self.cmd();
                if (val & 0x40) != (old & 0x40) {
                    self.fix_prg(plan, val as i32)?;
                }
                if (val & 0x80) != (old & 0x80) {
                    self.fix_chr(plan, val as i32)?;
                }
                self.set_cmd(val);
            }
            0x8001 => {
                let cmd = self.cmd();
                let cbase = ((cmd & 0x80) as u32) << 5;
                self.set_dreg(cmd & 7, val);
                match cmd & 7 {
                    0 => {
                        self.cwrap(plan, cbase ^ 0x000, val & !1u8)?;
                        self.cwrap(plan, cbase ^ 0x400, val | 1)?;
                    }
                    1 => {
                        self.cwrap(plan, cbase ^ 0x800, val & !1u8)?;
                        self.cwrap(plan, cbase ^ 0xC00, val | 1)?;
                    }
                    2 => self.cwrap(plan, cbase ^ 0x1000, val)?,
                    3 => self.cwrap(plan, cbase ^ 0x1400, val)?,
                    4 => self.cwrap(plan, cbase ^ 0x1800, val)?,
                    5 => self.cwrap(plan, cbase ^ 0x1C00, val)?,
                    6 => {
                        if (cmd & 0x40) != 0 {
                            self.pwrap(plan, 0xC000, val)?;
                        } else {
                            self.pwrap(plan, 0x8000, val)?;
                        }
                    }
                    7 => self.pwrap(plan, 0xA000, val)?,
                    _ => {}
                }
            }
            0xA000 => self.mwrap(plan, val)?,
            0xA001 => self.set_a001(val),
            _ => {}
        }
        Ok(())
    }

    fn irq_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0xC000 => self.set_irql(val),
            0xC001 => self.set_irqr(1),
            0xE000 => {
                emit(plan, OpKind::IrqEnd, 1, 0, 0)?;
                self.set_irqa(0);
            }
            0xE001 => self.set_irqa(1),
            _ => {}
        }
        Ok(())
    }

    fn kt008_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 3) == 0 {
            self.set_kt_extra(if val == 0x27 { 0 } else { val });
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    fn m134_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val);
        self.fix_chr(plan, self.cmd() as i32)?;
        self.fix_prg(plan, self.cmd() as i32)?;
        Ok(())
    }

    fn m12_write(&self, val: u8) {
        self.set_expr_at(0, val & 1);
        self.set_expr_at(1, (val & 0x10) >> 4);
    }

    fn m37_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0((val & 6) >> 1);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn m44_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 1) != 0 {
            self.set_expr0(val & 7);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.cmd_write(addr, val, plan)
        }
    }

    fn m45_write(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.expr_at(3) & 0x40) != 0 {
            self.wram_write((addr - 0x6000) as usize, val);
            return Ok(());
        }
        let idx = self.expr_at(4);
        self.set_expr_at(idx as usize, val);
        self.set_expr_at(4, (idx + 1) & 3);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn m47_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val & 1);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn m49_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.a001() & 0x80) != 0 {
            self.set_expr0(val);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    fn m52_write(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr_at(1) != 0 {
            self.wram_write((addr - 0x6000) as usize, val);
            return Ok(());
        }
        self.set_expr_at(1, val & 0x80);
        self.set_expr_at(0, val);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn m114_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0x8001 => {
                self.cmd_write(0xA000, val, plan)?;
            }
            0xA000 => {
                let perm = M114_PERM[(val & 7) as usize];
                self.cmd_write(0x8000, (val & 0xC0) | perm, plan)?;
                self.set_cmdin(1);
            }
            0xC000 => {
                if self.cmdin() != 0 {
                    self.cmd_write(0x8001, val, plan)?;
                    self.set_cmdin(0);
                }
            }
            0xA001 => self.set_irql(val),
            0xC001 => self.set_irqr(1),
            0xE000 => {
                emit(plan, OpKind::IrqEnd, 1, 0, 0)?;
                self.set_irqa(0);
            }
            0xE001 => self.set_irqa(1),
            _ => {}
        }
        Ok(())
    }

    fn m114_ex_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr <= 0x7FFF {
            self.set_expr0(val);
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    fn m115_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr == 0x5080 {
            self.set_expr_at(2, val);
        } else if addr == 0x6000 {
            self.set_expr0(val);
        } else if addr == 0x6001 {
            self.set_expr_at(1, val);
        }
        self.fix_prg(plan, self.cmd() as i32)
    }

    fn m196_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr >= 0xC000 {
            let a = (addr & 0xFFFE) | ((addr >> 2) & 1) | ((addr >> 3) & 1);
            self.irq_write(a, val, plan)
        } else {
            let a = (addr & 0xFFFE) | ((addr >> 2) & 1) | ((addr >> 3) & 1) | ((addr >> 1) & 1);
            self.cmd_write(a, val, plan)
        }
    }

    fn m196_write_lo(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(1);
        self.set_expr_at(1, (val & 0x0F) | (val >> 4));
        self.fix_prg(plan, self.cmd() as i32)
    }

    fn unlmali_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr >= 0xC000 {
            let a = (addr & 0xFFFE) | ((addr >> 2) & 1) | ((addr >> 3) & 1);
            self.irq_write(a, val, plan)
        } else {
            let a = (addr & 0xFFFE) | ((addr >> 3) & 1);
            self.cmd_write(a, val, plan)
        }
    }

    fn m205_write(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let _ = addr;
        self.set_expr0(val & 3);
        if (val & 1) != 0 {
            let v = self.expr0() | self.expr_at(1);
            self.set_expr0(v);
        }
        // Legacy calls CartBW(A,V) here. Mapper 205's Init allocates no WRAM
        // and maps no PRG-RAM page, so the engine's CartBW is a no-op for
        // this board (its guard requires PRGIsRAM and a non-null page).
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn gn45_write0(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr_at(2) == 0 {
            self.set_expr0((addr & 0x30) as u8);
            self.set_expr_at(2, (addr & 0x80) as u8);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.wram_write((addr - 0x6000) as usize, val);
            Ok(())
        }
    }

    fn gn45_write1(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr_at(2) == 0 {
            self.set_expr0(val & 0x30);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.wram_write((addr - 0x6000) as usize, val);
            Ok(())
        }
    }

    fn m249_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn m250_write(&self, addr: u32, plan: &mut Plan) -> Result<(), MapperError> {
        let a = (addr & 0xE000) | ((addr & 0x400) >> 10);
        self.cmd_write(a, (addr & 0xFF) as u8, plan)
    }

    fn m250_irq_write(&self, addr: u32, plan: &mut Plan) -> Result<(), MapperError> {
        let a = (addr & 0xE000) | ((addr & 0x400) >> 10);
        self.irq_write(a, (addr & 0xFF) as u8, plan)
    }

    fn m254_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr {
            0x8000 => self.set_expr0(0xFF),
            0xA001 => self.set_expr_at(1, val),
            _ => {}
        }
        self.cmd_write(addr, val, plan)
    }

    fn m406_cmd_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let a = (addr & 0xFFFE) | ((addr & 2) >> 1);
        self.cmd_write(a, val, plan)
    }

    fn m406_irq_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let a = (addr & 0xFFFE) | ((addr & 2) >> 1);
        self.irq_write(a, val, plan)
    }

    // ---- external MMC3-derived board handlers (external plan P1) ---------

    /// UNL6035052ProtWrite: EXPREGS[0] = lut[V & 3], lut = {0,2,2,3}.
    /// The register is what the board's read handler answers with, so it is
    /// the board's only observable state.
    fn e6035052_write(&self, val: u8) {
        const LUT: [u8; 4] = [0x00, 0x02, 0x02, 0x03];
        self.set_expr0(LUT[(val & 3) as usize]);
    }

    /// UNLA9746Write: the board's own command decoder. It never calls
    /// MMC3_CMDWrite -- the PRG and CHR banks are set directly.
    fn a9746_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE003 {
            0x8000 => {
                self.set_expr_at(1, val);
                self.set_expr0(0);
            }
            0x8002 => {
                self.set_expr0(val);
                self.set_expr_at(1, 0);
            }
            0x8001 => {
                let bits_rev = ((val & 0x20) >> 5)
                    | ((val & 0x10) >> 3)
                    | ((val & 0x08) >> 1)
                    | ((val & 0x04) << 1);
                match self.expr0() {
                    0x26 => emit(plan, OpKind::SetPrg8, 0, 0x8000, bits_rev as u32)?,
                    0x25 => emit(plan, OpKind::SetPrg8, 0, 0xA000, bits_rev as u32)?,
                    0x24 => emit(plan, OpKind::SetPrg8, 0, 0xC000, bits_rev as u32)?,
                    0x23 => emit(plan, OpKind::SetPrg8, 0, 0xE000, bits_rev as u32)?,
                    _ => {}
                }
                let chr_base = self.expr_at(2) as u32;
                let half = (val >> 1) as u32;
                match self.expr_at(1) {
                    0x0a | 0x08 | 0x0c | 0x0e | 0x10 | 0x12 | 0x14 | 0x16 | 0x18 | 0x1a
                    | 0x1c | 0x1e => {
                        self.set_expr_at(2, val.wrapping_shl(4));
                    }
                    0x09 => emit(plan, OpKind::SetChr1, 0, 0x0000, chr_base | half)?,
                    0x0b => emit(plan, OpKind::SetChr1, 0, 0x0400, chr_base | half | 1)?,
                    0x0d => emit(plan, OpKind::SetChr1, 0, 0x0800, chr_base | half)?,
                    0x0f => emit(plan, OpKind::SetChr1, 0, 0x0c00, chr_base | half | 1)?,
                    0x11 => emit(plan, OpKind::SetChr1, 0, 0x1000, chr_base | half)?,
                    0x15 => emit(plan, OpKind::SetChr1, 0, 0x1400, chr_base | half)?,
                    0x19 => emit(plan, OpKind::SetChr1, 0, 0x1800, chr_base | half)?,
                    0x1d => emit(plan, OpKind::SetChr1, 0, 0x1c00, chr_base | half | 1)?,
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// KOF97's value permutation, used by both of its write handlers:
    /// V = (V & 0xD8) | ((V & 0x20) >> 4) | ((V & 4) << 3) | ((V & 2) >> 1)
    /// | ((V & 1) << 2).
    fn kof97_value(val: u8) -> u8 {
        (val & 0xD8)
            | ((val & 0x20) >> 4)
            | ((val & 4) << 3)
            | ((val & 2) >> 1)
            | ((val & 1) << 2)
    }

    /// UNLKOF97CMDWrite: permute the value, fold $9000 onto $8001, then the
    /// kernel's MMC3 command handler.
    fn kof97_cmd_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let v = Self::kof97_value(val);
        let a = if addr == 0x9000 { 0x8001 } else { addr };
        self.cmd_write(a, v, plan)
    }

    /// UNLKOF97IRQWrite: permute the value, fold $D000 onto $C001 and $F000
    /// onto $E001, then the kernel's MMC3 IRQ handler.
    fn kof97_irq_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let v = Self::kof97_value(val);
        let a = match addr {
            0xD000 => 0xC001,
            0xF000 => 0xE001,
            _ => addr,
        };
        self.irq_write(a, v, plan)
    }

    // ---- external plan P2 (group 2) handlers ------------------------------

    /// 158B's protection write: EXPREGS[A & 7] = V, and a write to index 0
    /// re-runs the PRG fix.  Legacy also printed "UNK PROT WRITE" for
    /// index 7 -- a debug line, not a mapping decision, so it is dropped
    /// (registered in the plan).
    fn m158b_prot_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr_at((addr & 7) as usize, val);
        if (addr & 7) == 0 {
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    /// 189's write: EXPREGS[0] = V | (V >> 4), then the PRG fix.
    fn m189_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val | (val >> 4));
        self.fix_prg(plan, self.cmd() as i32)
    }

    /// 208's write: EXPREGS[5] = (V & 1) | ((V >> 3) & 2), then the PRG fix.
    fn m208_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr_at(5, (val & 1) | ((val >> 3) & 2));
        self.fix_prg(plan, self.cmd() as i32)
    }

    /// 208's protection write: below $5800 it stores the xor key, above it
    /// it stores V ^ lut[EXPREGS[4]] into EXPREGS[A & 3].
    fn m208_prot_write(&self, addr: u32, val: u8) {
        if addr <= 0x57FF {
            self.set_expr_at(4, val);
        } else {
            let key = self.expr_at(4) as usize;
            let stored = val ^ M208_LUT[key];
            self.set_expr_at((addr & 3) as usize, stored);
        }
    }

    /// F-15's write: only A001 bit 7 enables the $6000-$7FFF area.
    fn f15_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.a001() & 0x80) != 0 {
            self.set_expr0(val & 0x0F);
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    // ---- external plan P2b handlers --------------------------------------

    /// h2288's low write ($5000-$5FFF): only $5800-$5FFF act.
    fn h2288_lo_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 0x800) != 0 {
            if (addr & 1) != 0 {
                self.set_expr_at(1, val);
            } else {
                self.set_expr0(val);
            }
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    /// h2288's high write ($8000-$9FFF): the permuted command write.
    fn h2288_hi_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0x8001 {
            0x8000 => {
                let v = (val & 0xC0) | M114_PERM[(val & 7) as usize];
                self.cmd_write(0x8000, v, plan)
            }
            0x8001 => self.cmd_write(0x8001, val, plan),
            _ => Ok(()),
        }
    }

    /// SA-9602B's write ($8000-$BFFF): its own latch, then the kernel's
    /// command write.
    fn sa9602b_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0x8000 => self.set_expr0(val),
            0x8001 => {
                if (self.expr0() & 7) < 6 {
                    self.set_expr_at(1, val >> 6);
                    self.fix_prg(plan, self.cmd() as i32)?;
                }
            }
            _ => {}
        }
        self.cmd_write(addr, val, plan)
    }

    /// SL-1632's write ($4100-$FFFF).
    fn sl1632_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr == 0xA131 {
            self.set_sl_bbrk(val);
        }
        if (self.sl_bbrk() & 2) != 0 {
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)?;
            if addr < 0xC000 {
                self.cmd_write(addr, val, plan)
            } else {
                self.irq_write(addr, val, plan)
            }
        } else {
            if (0xB000..=0xE003).contains(&addr) {
                let ind = ((((addr & 2) | (addr >> 10)) >> 1) + 2) & 7;
                let sar = (addr & 1) << 2;
                let old = self.sl_chrc(ind as usize);
                let new = (old & (0xF0 >> sar)) | ((val & 0x0F) << sar);
                self.set_sl_chrc(ind as usize, new);
            } else {
                match addr & 0xF003 {
                    0x8000 => self.set_sl_prg0(val),
                    0xA000 => self.set_sl_prg1(val),
                    0x9000 => self.set_sl_mirr(val & 1),
                    _ => {}
                }
            }
            self.sl_sync(plan)
        }
    }

    // ---- external plan P3 (group 3) handlers ------------------------------

    /// 8-IN-1's write window covers $8000-$FFFF: a write with bit 12 set
    /// latches the board's register, everything else goes to the kernel's
    /// command / IRQ handlers.
    fn m8in1_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 0x1000) != 0 {
            self.set_expr0(val);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)?;
            Ok(())
        } else if addr < 0xC000 {
            self.cmd_write(addr, val, plan)
        } else {
            self.irq_write(addr, val, plan)
        }
    }

    /// 830118C's low write window ($6800-$68FF) latches its register.
    fn m830118c_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val);
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    /// 199's four fixed CHR windows (they do not follow (A, V)).
    fn m199_fixed_chr(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let d0 = self.dreg(0) as u32;
        let d1 = self.dreg(1) as u32;
        let e2 = self.expr_at(2) as u32;
        let e3 = self.expr_at(3) as u32;
        let chip = |val: u32| if val < 8 { 0x10u8 } else { 0x00u8 };
        emit(plan, OpKind::SetChr1r, chip(d0), 0x0000, d0)?;
        emit(plan, OpKind::SetChr1r, chip(e2), 0x0400, e2)?;
        emit(plan, OpKind::SetChr1r, chip(d1), 0x0800, d1)?;
        emit(plan, OpKind::SetChr1r, chip(e3), 0x0C00, e3)
    }

    // ---- external plan P3c handlers --------------------------------------

    /// hp10xx's high write ($8000-$FFFF): in the UOROM mode it is just the
    /// CHR latch; otherwise the kernel command / IRQ write plus the fixes.
    fn hpxx_hi_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.expr_at(0) & 4) != 0 {
            self.set_unromchr(val);
            return self.fix_chr(plan, self.cmd() as i32);
        }
        if addr < 0xC000 {
            self.cmd_write(addr, val, plan)?;
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.irq_write(addr, val, plan)
        }
    }

    /// t-227-1's low write ($6000-$7FFF): latches EXPREGS[0] = A & 0xFF
    /// unless bit 7 is already set, then re-runs both fixes.
    fn t2271_lo_write(&self, addr: u32, _val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.expr0() & 0x80) == 0 {
            self.set_expr0((addr & 0xFF) as u8);
        }
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    /// fk23c's low write ($5000-$5FFF): the dipswitch-gated EXP latch, then
    /// the FK23CA-only E0 &= ~7 adjustment.
    fn fk23c_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        let d = self.dpsw() as u32;
        if (addr & 1u32.wrapping_shl(d + 4)) != 0 {
            self.set_expr_at((addr & 3) as usize, val);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)?;
        }
        if self.board == Board::BmcFk23ca && (self.expr_at(3) & 2) != 0 {
            let e0 = self.expr0();
            self.set_expr0(e0 & !7);
        }
        Ok(())
    }

    /// fk23c's high write ($8000-$FFFF): the CHR8/unromchr branch, the
    /// DBZ-style $8001 branch, the command write plus FixPRG, or the IRQ
    /// write.
    fn fk23c_hi_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.expr_at(0) & 0x60) == 0x40 {
            if (self.expr_at(0) & 0x30) != 0 {
                self.set_unromchr(0);
            } else {
                self.set_unromchr(val & 3);
                self.fix_chr(plan, self.cmd() as i32)?;
            }
            return Ok(());
        }
        if addr == 0x8001 && (self.expr_at(3) & 2) != 0 && (self.cmd() & 8) != 0 {
            let idx = 4 | (self.cmd() & 3);
            self.set_expr_at(idx as usize, val);
            self.fix_prg(plan, self.cmd() as i32)?;
            return self.fix_chr(plan, self.cmd() as i32);
        }
        if addr < 0xC000 {
            let mut v = val;
            if self.spec.unif_chrram != 0 && addr == 0x8000 {
                if v == 0x46 {
                    v = 0x47;
                } else if v == 0x47 {
                    v = 0x46;
                }
            }
            if (addr & 0xE001) == 0x8000 {
                // Legacy: MMC3_CMDWrite (FixPRG only when bit 6 toggles,
                // FixCHR only when bit 7 toggles) then the board's own
                // FixMMC3PRG(MMC3_cmd) unconditionally.  The surviving final
                // state is FixPRG(new cmd) plus FixCHR(new cmd) when bit 7
                // toggled; emitting each once also keeps the 32-op budget.
                let old = self.cmd();
                if (v & 0x80) != (old & 0x80) {
                    self.fix_chr(plan, v as i32)?;
                }
                self.set_cmd(v);
                self.fix_prg(plan, self.cmd() as i32)
            } else {
                self.cmd_write(addr, v, plan)?;
                self.fix_prg(plan, self.cmd() as i32)
            }
        } else {
            self.irq_write(addr, val, plan)
        }
    }

    // ---- external plan P3d-1 handlers ------------------------------------

    /// et-4320's multicart register write ($6000-$7FFF): accepted only while
    /// $A001 bits 7:6 == 10 and EXPREGS[0] & 7 == 0; otherwise a plain WRAM
    /// write (CartBW).
    fn bmc810131c_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.a001() & 0xC0) == 0x80 && (self.expr0() & 7) == 0 {
            self.set_expr0((addr & 0x3F) as u8);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.cart_bw(addr, val);
            Ok(())
        }
    }

    /// BMW8544's protection write ($6000-$6FFF): even addresses latch
    /// EXPREGS[0] and re-run FixMMC3PRG.
    fn bmw8544_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 1) == 0 {
            self.set_expr0(val);
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    /// Read-handler effect entry (external plan P3d-1): the C++ read thunk
    /// supplies the low-bus byte; BMW8544 latches it into EXPREGS[1]/[2]
    /// and re-runs FixMMC3CHR(MMC3_cmd & 0x7F).
    pub fn read_into(&mut self, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        if self.board == Board::UnlBmw8544 && (addr & 1) == 0 {
            if (self.expr0() & 0xE0) == 0xC0 {
                self.set_expr_at(1, bus_value);
            } else {
                self.set_expr_at(2, bus_value);
            }
            self.fix_chr(plan, (self.cmd() & 0x7F) as i32)?;
        }
        Ok(())
    }

    /// bs4xxxr's bank selector: the pointer bit 6 swaps the 0/1 pair; banks
    /// with bit 1 set are fixed at 0xFE|bit0, others come from EXPREGS[4..5].
    fn bs4_bank(&self, bank: u32) -> u8 {
        let mut b = bank;
        if ((!b) & 1) != 0 && (self.bs_pointer() & 0x40) != 0 {
            b ^= 2;
        }
        if (b & 2) != 0 {
            0xFE | ((b & 1) as u8)
        } else {
            self.expr_at((4 | (b & 1)) as usize)
        }
    }

    // ---- external plan P3d-2a handlers -----------------------------------

    fn bs4_lo_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 0x800) != 0 {
            let e3 = self.expr_at(3);
            if (e3 & 0x80) == 0 || (e3 & 0x10) != 0 {
                self.set_expr_at((addr & 3) as usize, val);
                self.fix_prg(plan, self.cmd() as i32)?;
                self.fix_chr(plan, self.cmd() as i32)?;
            } else {
                self.wram2_write((addr - 0x6000) as usize, val);
            }
        } else {
            self.wram2_write((addr - 0x6000) as usize, val);
        }
        Ok(())
    }

    fn bs4_hi_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr == 0x8000 {
            self.set_bs_pointer(self.cmd() ^ val);
        } else if addr == 0x8001 {
            if (self.cmd() & 7) > 5 {
                let idx = 4 | (self.cmd() & 1);
                self.set_expr_at(idx as usize, val);
            }
        }
        self.cmd_write(addr, val, plan)
    }

    // ---- external plan P3d-2b handlers -----------------------------------

    fn aa6023_wram_write(&self, addr: u32, val: u8) {
        if (self.a001() & 0x80) != 0 && addr >= 0x6000 {
            if let Some(w) = &self.wram {
                let off = (addr - 0x6000) as usize;
                if off < w.len() {
                    // SAFETY: single-byte write inside the boxed WRAM.
                    unsafe { *(w.as_ptr().add(off) as *mut u8) = val; }
                }
            }
        }
    }

    fn aa6023_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr >= 0x6000 {
            self.aa6023_wram_write(addr, val);
        }
        if (self.expr_at(3) & 0x90) != 0x80 {
            self.set_expr_at((addr & 3) as usize, val);
        }
        self.fix_prg(plan, self.cmd() as i32)?;
        self.fix_chr(plan, self.cmd() as i32)
    }

    fn aa6023_flash_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr < 0xC000 {
            self.cmd_write(addr, val, plan)?;
        } else {
            self.irq_write(addr, val, plan)?;
        }
        if self.flash_save {
            let mut fs = self.flash_state();
            if fs < 10 {
                self.set_flash_buf_a(fs as usize, (addr & 0xFFF) as u16);
                self.set_flash_buf_v(fs as usize, val);
                fs += 1;
                self.set_flash_state(fs);
                if fs == 1
                    && self.flash_buf_a(0) == 0x0AAA
                    && self.flash_buf_v(0) == 0x98
                {
                    self.set_cfi_mode(1);
                    fs = 0;
                    self.set_flash_state(0);
                }
                const SECTOR: usize = 128 * 1024;
                let erase_cmd = fs == 6
                    && self.flash_buf_a(0) == 0x0AAA
                    && self.flash_buf_v(0) == 0xAA
                    && self.flash_buf_a(1) == 0x0555
                    && self.flash_buf_v(1) == 0x55
                    && self.flash_buf_a(2) == 0x0AAA
                    && self.flash_buf_v(2) == 0x80
                    && self.flash_buf_a(3) == 0x0AAA
                    && self.flash_buf_v(3) == 0xAA
                    && self.flash_buf_a(4) == 0x0555
                    && self.flash_buf_v(4) == 0x55;
                if erase_cmd && self.flash_buf_v(5) == 0x30 {
                    let offset = self.flash_offset(addr);
                    let sector = offset / SECTOR;
                    let mut i = sector * SECTOR;
                    while i < (sector + 1) * SECTOR {
                        self.set_flash_byte(i, 0xFF);
                        i += 1;
                    }
                    fs = 0;
                    self.set_flash_state(0);
                }
                if erase_cmd && self.flash_buf_v(5) == 0x10 {
                    for i in 0..self.flash_len {
                        self.set_flash_byte(i, 0xFF);
                    }
                    fs = 0;
                    self.set_flash_state(0);
                }
                if fs == 4
                    && self.flash_buf_a(0) == 0x0AAA
                    && self.flash_buf_v(0) == 0xAA
                    && self.flash_buf_a(1) == 0x0555
                    && self.flash_buf_v(1) == 0x55
                    && self.flash_buf_a(2) == 0x0AAA
                    && self.flash_buf_v(2) == 0xA0
                {
                    let offset = self.flash_offset(addr);
                    if self.flash_byte(offset) == 0xFF {
                        self.set_flash_byte(offset, val);
                    }
                    fs = 0;
                    self.set_flash_state(0);
                }
            }
        }
        if (addr & 0xFFF) != 0x0AAA && (addr & 0xFFF) != 0x0555 {
            self.set_flash_state(0);
        }
        if val == 0xF0 {
            self.set_flash_state(0);
            self.set_cfi_mode(0);
        }
        self.fix_prg(plan, self.cmd() as i32)
    }

    // ---- external plan P3b2 handlers --------------------------------------

    /// 10-24-C-A1's write ($6000-$7FFF): the multicart register, or the
    /// plain cart WRAM write when the register does not accept it.
    fn m1024ca1_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (self.a001() & 0xC0) == 0x80 && (self.expr0() & 7) == 0 {
            self.set_expr0((addr & 0x3F) as u8);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else {
            self.cart_bw(addr, val);
            Ok(())
        }
    }

    /// super24's write ($5000-$7FFF): three registers at $5FF0-$5FF2.
    fn super24_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr {
            0x5FF0 => {
                self.set_big2(0, val);
                self.fix_prg(plan, self.cmd() as i32)?;
                self.fix_chr(plan, self.cmd() as i32)
            }
            0x5FF1 => {
                self.set_big2(1, val);
                self.fix_prg(plan, self.cmd() as i32)
            }
            0x5FF2 => {
                self.set_big2(2, val);
                self.fix_chr(plan, self.cmd() as i32)
            }
            _ => Ok(()),
        }
    }

    /// 8237's write ($8000-$FFFF): the command / IRQ write through the
    /// address and data permutation tables.
    fn m8237_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        const REGPERM: [[u8; 8]; 8] = [
            [0, 1, 2, 3, 4, 5, 6, 7],
            [0, 2, 6, 1, 7, 3, 4, 5],
            [0, 5, 4, 1, 7, 2, 6, 3],
            [0, 6, 3, 7, 5, 2, 4, 1],
            [0, 2, 5, 3, 6, 1, 7, 4],
            [0, 1, 2, 3, 4, 5, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
        ];
        const ADRPERM: [[u8; 8]; 8] = [
            [0, 1, 2, 3, 4, 5, 6, 7],
            [3, 2, 0, 4, 1, 5, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
            [5, 0, 1, 2, 3, 7, 6, 4],
            [3, 1, 0, 5, 2, 4, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
            [0, 1, 2, 3, 4, 5, 6, 7],
        ];
        let e2 = (self.expr_at(2) & 7) as usize;
        let adr = ADRPERM[e2][(((addr >> 12) & 6) | (addr & 1)) as usize];
        let a = (adr & 1) as u32 | (((adr & 6) as u32) << 12) | 0x8000;
        if adr < 4 {
            let mut dat = val;
            if adr == 0 {
                dat = (dat & 0xC0) | REGPERM[e2][(dat & 7) as usize];
            }
            self.cmd_write(a, dat, plan)
        } else {
            self.irq_write(a, val, plan)
        }
    }

    /// 8237's extended write ($5000-$7FFF).
    fn m8237_ex_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xF007 {
            0x5000 => {
                self.set_expr_at(0, val);
                self.fix_prg(plan, self.cmd() as i32)
            }
            0x5001 => {
                self.set_expr_at(1, val);
                self.fix_prg(plan, self.cmd() as i32)?;
                self.fix_chr(plan, self.cmd() as i32)
            }
            0x5007 => {
                self.set_expr_at(2, val);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    // ---- external plan P3b handlers ---------------------------------------

    /// 121's Sync(): decode EXPREGS[5] into the bank latches.
    fn m121_sync(&self) {
        match self.expr_at(5) & 0x3F {
            0x20 | 0x29 | 0x2B | 0x3C | 0x3F => {
                self.set_expr_at(7, 1);
                self.set_expr_at(0, self.expr_at(6));
            }
            0x26 => {
                self.set_expr_at(7, 0);
                self.set_expr_at(0, self.expr_at(6));
            }
            0x2C => {
                self.set_expr_at(7, 1);
                if self.expr_at(6) != 0 {
                    self.set_expr_at(0, self.expr_at(6));
                }
            }
            0x28 => {
                self.set_expr_at(7, 0);
                self.set_expr_at(1, self.expr_at(6));
            }
            0x2A => {
                self.set_expr_at(7, 0);
                self.set_expr_at(2, self.expr_at(6));
            }
            0x2F => {}
            _ => self.set_expr_at(5, 0),
        }
    }

    /// 121's write ($8000-$9FFF): the board's own command handler.
    fn m121_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE003 {
            0x8000 => {
                self.cmd_write(addr, val, plan)?;
                self.fix_prg(plan, self.cmd() as i32)
            }
            0x8001 => {
                let rev = ((val & 1) << 5)
                    | ((val & 2) << 3)
                    | ((val & 4) << 1)
                    | ((val & 8) >> 1)
                    | ((val & 0x10) >> 3)
                    | ((val & 0x20) >> 5);
                self.set_expr_at(6, rev);
                if self.expr_at(7) == 0 {
                    self.m121_sync();
                }
                self.cmd_write(addr, val, plan)?;
                self.fix_prg(plan, self.cmd() as i32)
            }
            0x8003 => {
                self.set_expr_at(5, val);
                self.m121_sync();
                self.cmd_write(0x8000, val, plan)?;
                self.fix_prg(plan, self.cmd() as i32)
            }
            _ => Ok(()),
        }
    }

    /// 121's low write ($5000-$5FFF): the protection array and the A9713
    /// extension latch.
    fn m121_lo_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        const PROT: [u8; 4] = [0x83, 0x83, 0x42, 0x00];
        self.set_expr_at(4, PROT[(val & 3) as usize]);
        if (addr & 0x5180) == 0x5180 {
            self.set_expr_at(3, val);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    /// 187's low write ($5000-$6FFF): only $5000 / $6000 latch.
    fn m187_lo_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr == 0x5000 || addr == 0x6000 {
            self.set_expr_at(0, val);
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    /// 199's write ($8000-$FFFF): the DBZ-expanded registers on $8001 when
    /// the command register has bit 3 set, otherwise the kernel handlers.
    fn m199_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if addr == 0x8001 && (self.cmd() & 8) != 0 {
            self.set_expr_at((self.cmd() & 3) as usize, val);
            self.fix_prg(plan, self.cmd() as i32)?;
            self.fix_chr(plan, self.cmd() as i32)
        } else if addr < 0xC000 {
            self.cmd_write(addr, val, plan)
        } else {
            self.irq_write(addr, val, plan)
        }
    }

    fn generic_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (0x5000..=0x5FFF).contains(&addr) {
            self.kt008_write(addr, val, plan)?;
        } else if (0x8000..=0xBFFF).contains(&addr) {
            self.cmd_write(addr, val, plan)?;
        } else if (0xC000..=0xFFFF).contains(&addr) {
            self.irq_write(addr, val, plan)?;
        }
        Ok(())
    }

    /// Write entry: dispatches by the address windows the legacy handlers
    /// were installed on (GenMMC3Power defaults + the board's overrides).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        // Hot path (per CPU write): only the length matters; stale ops beyond
        // len are never read by the executor or as_slice().
        plan.len = 0;
        match self.board {
            Board::M12 => {
                if (0x4100..=0x5FFF).contains(&addr) {
                    self.m12_write(val);
                    return Ok(());
                }
                self.generic_write(addr, val, plan)
            }
            Board::M37 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m37_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M44 => {
                if (0xA000..=0xBFFF).contains(&addr) {
                    return self.m44_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M45 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m45_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M47 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m47_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M49 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m49_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M52 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m52_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M114 => {
                if (0x5000..=0x7FFF).contains(&addr) {
                    return self.m114_ex_write(addr, val, plan);
                }
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.m114_write(addr, val, plan);
                }
                Ok(())
            }
            Board::M115 => {
                if (0x4100..=0x7FFF).contains(&addr) {
                    return self.m115_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M134 => {
                if addr == 0x6001 {
                    return self.m134_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M196 => {
                if (0x6000..=0x6FFF).contains(&addr) {
                    return self.m196_write_lo(val, plan);
                }
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.m196_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlMaliSb => {
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.unlmali_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M205 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m205_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::Gn45_361 | Board::Gn45_366 => {
                if (0x6000..=0x6FFF).contains(&addr) {
                    return self.gn45_write0(addr, val, plan);
                }
                if (0x7000..=0x7FFF).contains(&addr) {
                    return self.gn45_write1(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M249 => {
                if addr == 0x5000 {
                    return self.m249_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M250 => {
                if (0x8000..=0xBFFF).contains(&addr) {
                    return self.m250_write(addr, plan);
                }
                if (0xC000..=0xFFFF).contains(&addr) {
                    return self.m250_irq_write(addr, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M254 => {
                if (0x8000..=0xBFFF).contains(&addr) {
                    return self.m254_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M406 => {
                if (0x8000..=0xBFFF).contains(&addr) {
                    return self.m406_cmd_write(addr, val, plan);
                }
                if (0xC000..=0xFFFF).contains(&addr) {
                    return self.m406_irq_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P2 (group 2).
            Board::Unl158B => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    return self.m158b_prot_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M189 => {
                if (0x4120..=0x7FFF).contains(&addr) {
                    return self.m189_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M208 => {
                if (0x4800..=0x4FFF).contains(&addr) || (0x6800..=0x6FFF).contains(&addr) {
                    return self.m208_write(val, plan);
                }
                if (0x5000..=0x5FFF).contains(&addr) {
                    self.m208_prot_write(addr, val);
                    return Ok(());
                }
                self.generic_write(addr, val, plan)
            }
            Board::BmcF15 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.f15_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External MMC3-derived boards (external plan P1).
            Board::Unl6035052 => {
                // The board's window covers $4020-$7FFF, which includes the
                // kernel's KT-008 window: legacy replaces it, so the KT-008
                // handler never runs on this board.
                if (0x4020..=0x7FFF).contains(&addr) {
                    self.e6035052_write(val);
                    return Ok(());
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlA9746 => {
                if (0x8000..=0xBFFF).contains(&addr) {
                    return self.a9746_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlKof97 => {
                if (0x8000..=0xA000).contains(&addr) {
                    return self.kof97_cmd_write(addr, val, plan);
                }
                if (0xC000..=0xF000).contains(&addr) {
                    return self.kof97_irq_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P2b.
            Board::M123 => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    return self.h2288_lo_write(addr, val, plan);
                }
                if (0x8000..=0x9FFF).contains(&addr) {
                    return self.h2288_hi_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlSa9602b => {
                if (0x8000..=0xBFFF).contains(&addr) {
                    return self.sa9602b_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlSheroes => {
                if addr == 0x4100 {
                    self.set_expr0(val);
                    return self.fix_chr(plan, self.cmd() as i32);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M14 => {
                if (0x4100..=0xFFFF).contains(&addr) {
                    return self.sl1632_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3c.
            Board::UnlHpxx => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    if self.lock() == 0 {
                        self.set_expr_at((addr & 3) as usize, val);
                        self.set_lock(val & 0x80);
                        self.fix_prg(plan, self.cmd() as i32)?;
                        return self.fix_chr(plan, self.cmd() as i32);
                    }
                    return Ok(());
                }
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.hpxx_hi_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3c-2.
            Board::UnlT2271 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.t2271_lo_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::BmcFk23c | Board::BmcFk23ca => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    return self.fk23c_write(addr, val, plan);
                }
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.fk23c_hi_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3d-1.
            Board::UnlBmc810131c => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.bmc810131c_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlBmw8544 => {
                if (0x6000..=0x6FFF).contains(&addr) {
                    return self.bmw8544_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3d-2a.
            Board::UnlBs400r | Board::UnlBs4040r => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.bs4_lo_write(addr, val, plan);
                }
                if (0x8000..=0x9FFF).contains(&addr) {
                    return self.bs4_hi_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3d-2b.
            Board::BmcCoolboy | Board::BmcMindkids | Board::M268 => {
                let rb = self.coolboy_regs_base();
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.aa6023_flash_write(addr, val, plan);
                }
                if (0x6000..=0x7FFF).contains(&addr) {
                    if addr >= rb && addr < rb + 0x1000 {
                        return self.aa6023_write(addr, val, plan);
                    }
                    self.aa6023_wram_write(addr, val);
                    return Ok(());
                }
                if (0x5000..=0x5FFF).contains(&addr) {
                    if rb == 0x5000 {
                        return self.aa6023_write(addr, val, plan);
                    }
                    return Ok(());
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3b2.
            Board::Unl411120c => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    self.set_expr0((addr & 0xFF) as u8);
                    self.fix_prg(plan, self.cmd() as i32)?;
                    return self.fix_chr(plan, self.cmd() as i32);
                }
                self.generic_write(addr, val, plan)
            }
            Board::Unl1024ca1 => {
                if (0x6000..=0x7FFF).contains(&addr) {
                    return self.m1024ca1_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::UnlSuper24 => {
                if (0x5000..=0x7FFF).contains(&addr) {
                    return self.super24_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::Unl8237 | Board::Unl8237A => {
                if (0x5000..=0x7FFF).contains(&addr) {
                    return self.m8237_ex_write(addr, val, plan);
                }
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.m8237_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3b.
            Board::M121 => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    return self.m121_lo_write(addr, val, plan);
                }
                if (0x8000..=0x9FFF).contains(&addr) {
                    return self.m121_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::M187 => {
                if (0x5000..=0x6FFF).contains(&addr) {
                    return self.m187_lo_write(addr, val, plan);
                }
                if addr == 0x8000 {
                    self.set_expr_at(1, 1);
                    return self.cmd_write(addr, val, plan);
                }
                if addr == 0x8001 {
                    if self.expr_at(1) != 0 {
                        return self.cmd_write(addr, val, plan);
                    }
                    return Ok(());
                }
                self.generic_write(addr, val, plan)
            }
            Board::M199 => {
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.m199_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            // External plan P3 (group 3).
            Board::Unl8in1 => {
                if (0x8000..=0xFFFF).contains(&addr) {
                    return self.m8in1_write(addr, val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            Board::Unl830118C => {
                if (0x6800..=0x68FF).contains(&addr) {
                    return self.m830118c_write(val, plan);
                }
                self.generic_write(addr, val, plan)
            }
            _ => self.generic_write(addr, val, plan),
        }
    }

    // ---- event handlers ----------------------------------------------------

    fn clock_irq(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let count = self.irqc() as i32;
        if count == 0 || self.irqr() != 0 {
            let latch = self.irql();
            self.set_irqc(latch);
            self.set_irqr(0);
        } else {
            self.set_irqc((count - 1) as u8);
        }
        if ((count | self.is_revb()) != 0) && self.irqc() == 0 && self.irqa() != 0 {
            emit(plan, OpKind::IrqBegin, 1, 0, 0)?;
        }
        Ok(())
    }

    /// Timer / PPU event entry.
    pub fn event_into(
        &mut self,
        kind: u32,
        a: u32,
        b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        // Per-scanline hot path (262 calls/frame): avoid zeroing 32 ops.
        plan.len = 0;
        match kind {
            EVENT_HBLANK => match self.hook_variant {
                HOOK_HB_KICKMASTER => {
                    if b == HBLANK_EXTRA_SCANLINE_KICKMASTER {
                        self.clock_irq(plan)?;
                    }
                    self.clock_irq(plan)?;
                }
                HOOK_HB_PALSTARWARS => {
                    if b == HBLANK_EXTRA_SCANLINE_PALSTARWARS {
                        self.clock_irq(plan)?;
                    }
                    self.clock_irq(plan)?;
                }
                _ => self.clock_irq(plan)?,
            },
            EVENT_PPU_CHR_READ => {
                if self.board == Board::M165 {
                    let addr = a & 0x1FFF;
                    if (addr & 0x1FF0) == 0x1FD0 {
                        self.set_expr0(0xFD);
                        self.m165_ppu_fd(plan)?;
                    } else if (addr & 0x1FF0) == 0x1FE0 {
                        self.set_expr0(0xFE);
                        self.m165_ppu_fe(plan)?;
                    }
                } else if self.board.is_tks() {
                    let addr = a & 0x1FFF;
                    let idx = (addr >> 10) as usize;
                    self.set_ppuchrbus(idx as u8);
                    let mir = MI_0 + (self.tksmir_get(idx) as u32);
                    emit(plan, OpKind::SetMirror, 0, mir, 0)?;
                } else if self.board == Board::UnlBmc810131c {
                    let addr = a & 0x1FFF;
                    let idx = ((addr >> 10) & 7) as usize;
                    self.set_rt_ppubus(idx as u8);
                    if (self.expr0() & 8) != 0 {
                        let mir = MI_0 + (self.tksmir_get(idx) as u32);
                        emit(plan, OpKind::SetMirror, 0, mir, 0)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ---- snapshot ----------------------------------------------------------

    pub fn snapshot_into(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        let len = self.board.state_len();
        if dst.len() < len {
            return Err(MapperError::BadState);
        }
        if self.board == Board::M4 {
            for i in 0..8u8 {
                dst[i as usize] = self.dreg(i);
            }
            dst[8] = self.cmd();
            dst[9] = self.a000();
            dst[10] = self.a001();
            dst[11] = self.irqr();
            dst[12] = self.irqc();
            dst[13] = self.irql();
            dst[14] = self.irqa();
            dst[15] = self.mmc3_options();
            dst[16] = self.kt_extra();
            Ok(17)
        } else {
            Ok(encode_snapshot(
                self.board_code,
                self.spec.mirror,
                self.spec.wram_size_hdr,
                self.spec.bat_wram_hdr,
                dst,
            ))
        }
    }
}

#[cfg(test)]
mod tests;
