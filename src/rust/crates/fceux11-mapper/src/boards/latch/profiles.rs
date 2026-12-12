//! One data table for the whole datalatch family.
//!
//! The family is 26 `Latch_Init` boards in `src/boards/datalatch.cpp`: one latch
//! byte, one write window, one `sync` that re-maps banks from the latch value,
//! and a state body. Everything that differs between them is a handful of
//! constants plus the `sync` body, so a board is a [`LatchProfile`] and a
//! `sync` function — not a type.
//!
//! # Why a table, when the first four boards were modules
//!
//! The first four (2 / 3 / 7 / 13) shipped as one module each, on the theory
//! that "the sync sequences are structurally different, so they are not
//! table-driven". That is still true of the **sync bodies** — each is its own
//! function here too — but everything *around* them (window, init value, WRAM
//! default, state body shape) is pure data. With 26 boards, one module each
//! would be 26 files of boilerplate around a 4-line function, and the
//! profile data would be scattered across them. The table keeps the per-board
//! behaviour visible in the sync functions and the per-board constants visible
//! in one place.
//!
//! # Parity notes (read before changing anything)
//!
//! * **Table order is `code` order and `from_code` scans it linearly.** The
//!   table is small; a linear scan at create time (once per cartridge) is
//!   cheaper than the match arm it replaces.
//! * **`sync` takes the `LatchSpec`** because one board reads it: mapper 78's
//!   legacy `M78Sync` branches on the file-scope `submapper`, and the two
//!   branches pass *different mirror values* (raw 0/1 vs `MI_0 + bit`). That is
//!   real behaviour, not a cosmetic difference.
//! * **`!0u32` is the "last bank" sentinel**, not a bank index. The C++ masks
//!   it against the cartridge's PRG size, so it must stay unmasked here.
//! * **`M97Sync` calls `setchr8` twice** (`:351` and `:360` in the legacy
//!   file). The first call is not dead — it decides the CHR-RAM flag before the
//!   final mapping — so both ops are emitted.
//! * **`M113Sync`'s `setmirror` is commented out** in legacy (it was only
//!   needed for one HES 6-in-1 board). It is *not* emitted here.
//! * **`M180Sync` uses the latch byte unmasked** as a 16 KiB bank; the engine
//!   masks. Reproduce as-is.
//! * **38 and 93 have a 16-byte state body**, not 17: their legacy carts use
//!   `MapperStrategyA`'s default body (four little-endian `u32`s, no latch
//!   byte), and `tests/fixtures/golden_mapper/mapper38.bin` / `mapper93.bin`
//!   pin it. Every other board has the 17-byte body with the latch at offset 8.
//! * **Two sync functions serve four boards**: `m11` (11 + 144) and `mhrom`
//!   (66 + 140). Only the write window differs, which is why the window is
//!   profile data.
//! * **UNIF-only boards have no iNES mapper number.** `A65AS` / `11160` use
//!   the registry sentinel codes 300 / 301 (the registry stores them but
//!   `find_mapper` refuses ids ≥ 256, so an iNES cartridge can never reach
//!   them). They had no cart and no state body before, so their 17-byte body —
//!   with `mapper_number` equal to the sentinel — is a **new baseline with no
//!   legacy anchor**.

use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

use super::{LatchSpec, WRAM_CHIP};

/// `MI_0` — `fceu11::MirrorMode::Mode0` — the single-screen-low mirror mode.
pub const MIRROR_MODE_0: u32 = 2;
/// `MI_H` — `fceu11::MirrorMode::Horizontal`.
const MIRROR_MODE_H: u32 = 0;
/// `MI_V` — `fceu11::MirrorMode::Vertical`.
const MIRROR_MODE_V: u32 = 1;

/// How a board's state body is shaped.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StateShape {
    /// The 17-byte latch body:
    /// `[mapper, mirror, wram_lo, bat_lo, 0, 0, 0, 0, latche, 0 × 8]`.
    Latche17 {
        /// The byte written at offset 1.
        mirror: MirrorByte,
        /// Whether offsets 2 and 3 carry the header's PRG-(NV)RAM sizes.
        wram_from_header: bool,
    },
    /// `MapperStrategyA`'s 16-byte default body: four little-endian `u32`s —
    /// `mapper_number`, `mirror_raw`, `wram_size`, `battery_wram_size`. On every
    /// path a latch board reaches, the last three are zero.
    StrategyA16,
}

impl StateShape {
    /// Bytes the body occupies.
    pub const fn len(self) -> usize {
        match self {
            StateShape::Latche17 { .. } => 17,
            StateShape::StrategyA16 => 16,
        }
    }
}

/// The byte the 17-byte body carries at offset 1.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MirrorByte {
    /// `0x00` — every board but ANROM.
    Zero,
    /// `0xFF` — ANROM, which overrides the mirroring itself.
    Ones,
}

/// Everything about one board that is not its `sync` body.
pub struct LatchProfile {
    /// The key `LatchSpec::board` carries (iNES mapper number, or 300/301 for
    /// the two UNIF-only boards).
    pub code: u32,
    /// What the state body's first byte carries.
    pub mapper_number: u32,
    /// Legacy `Latch_Init`'s `adr0` / `adr1`.
    pub write_window: (u32, u32),
    /// Legacy `Latch_Init`'s `init` parameter.
    pub latch_init: u8,
    /// Legacy `Latch_Init`'s `wram` parameter. A NES 2.0 header can still force
    /// WRAM on for any board (see `Latch::new`).
    pub default_wram: bool,
    /// Whether the board can take part in the bus-conflict behaviour. Legacy
    /// passes `busc = 0` for all but UNROM and CNROM, and even those only
    /// enable it for a NES 2.0 header with submapper 2.
    pub bus_conflict_capable: bool,
    /// The state body's shape.
    pub state: StateShape,
    /// The mapping ops for the current latch value.
    pub sync: fn(&LatchSpec, u8, &mut Plan) -> Result<(), PlanFull>,
}

impl std::fmt::Debug for LatchProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LatchProfile")
            .field("code", &self.code)
            .field("mapper_number", &self.mapper_number)
            .field("write_window", &self.write_window)
            .field("latch_init", &self.latch_init)
            .field("default_wram", &self.default_wram)
            .field("bus_conflict_capable", &self.bus_conflict_capable)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// The sync bodies — one per legacy `*Sync`, in `datalatch.cpp` order
// ---------------------------------------------------------------------------

/// `UNROMSync` — also served by nothing else.
fn sync_uxrom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, latche as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    Ok(())
}

/// `CNROMSync`.
fn sync_cnrom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, latche as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0))?;
    Ok(())
}

/// `ANROMSync`.
fn sync_axrom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche & 0x0F) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        MIRROR_MODE_0 + u32::from((latche >> 4) & 1),
        0,
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    Ok(())
}

/// `CPROMSync`.
fn sync_cprom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr4, 0, 0x0000, 0))?;
    plan.push(PlanOp::new(OpKind::SetChr4, 0, 0x1000, (latche & 3) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    Ok(())
}

/// `M8Sync` — mapper 8.
fn sync_m8(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, (latche >> 3) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, 1))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 3) as u32))?;
    Ok(())
}

/// `M11Sync` — mappers 11 and 144 (they differ only in the write window).
fn sync_m11(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche & 0x0F) as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche >> 4) as u32))?;
    Ok(())
}

/// `M29Sync` — mapper 29, the only `setchr8r` user.
fn sync_m29(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0x8000,
        ((latche & 0x1C) >> 2) as u32,
    ))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8r, 0, 0, (latche & 3) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0))?;
    Ok(())
}

/// `M38Sync` — mapper 38.
fn sync_m38(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche & 3) as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche >> 2) as u32))?;
    Ok(())
}

/// `MHROMSync` — mappers 66 and 140 (they differ only in the write window).
fn sync_mhrom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche >> 4) as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 0x0F) as u32))?;
    Ok(())
}

/// `M70Sync` — mapper 70.
fn sync_m70(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, (latche >> 4) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 0x0F) as u32))?;
    Ok(())
}

/// `M78Sync` — mapper 78, the only sync that reads the spec.
///
/// `submapper == 3` passes the **raw** 0/1 (horizontal/vertical); every other
/// submapper passes `MI_0 + bit` (single-screen). The two are different mirror
/// modes, so this branch is behaviour, not cosmetics.
fn sync_m78(spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, (latche & 7) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche >> 4) as u32))?;
    let bit = u32::from((latche >> 3) & 1);
    let mode = if spec.submapper == 3 {
        bit
    } else {
        MIRROR_MODE_0 + bit
    };
    plan.push(PlanOp::new(OpKind::SetMirror, 0, mode, 0))?;
    Ok(())
}

/// `M86Sync` — mapper 86.
fn sync_m86(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        u32::from((latche >> 4) & 3),
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        u32::from((latche & 3) | ((latche >> 4) & 4)),
    ))?;
    Ok(())
}

/// `M87Sync` — mapper 87.
fn sync_m87(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    // The left shift is on the promoted u8 and masked to two bits, so it
    // cannot overflow — it is reproduced literally.
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        u32::from(((latche >> 1) & 1) | ((latche << 1) & 2)),
    ))?;
    Ok(())
}

/// `M89Sync` — mapper 89.
fn sync_m89(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0x8000,
        u32::from((latche >> 4) & 7),
    ))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        u32::from((latche & 7) | ((latche >> 4) & 8)),
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        MIRROR_MODE_0 + u32::from((latche >> 3) & 1),
        0,
    ))?;
    Ok(())
}

/// `SSUNROMSync` — mapper 93.
fn sync_ssunrom(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, (latche >> 4) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    Ok(())
}

/// `M94Sync` — mapper 94.
fn sync_m94(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, (latche >> 2) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    Ok(())
}

/// `M97Sync` — mapper 97.
///
/// Two `setchr8` calls, both live: the first decides the CHR-RAM flag, the
/// second installs the final bank. Mirroring is only touched for two of the
/// four top-bit cases (0 and 3 leave whatever the previous mapping set).
fn sync_m97(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, !0u32))?;
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0xC000,
        u32::from(latche & 15),
    ))?;
    match latche >> 6 {
        1 => plan.push(PlanOp::new(OpKind::SetMirror, 0, MIRROR_MODE_H, 0))?,
        2 => plan.push(PlanOp::new(OpKind::SetMirror, 0, MIRROR_MODE_V, 0))?,
        _ => {}
    }
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        u32::from(((latche >> 1) & 1) | ((latche << 1) & 2)),
    ))?;
    Ok(())
}

/// `M101Sync` — mapper 101.
fn sync_m101(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, latche as u32))?;
    Ok(())
}

/// `M107Sync` — mapper 107.
fn sync_m107(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        u32::from((latche >> 1) & 3),
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, u32::from(latche & 7)))?;
    Ok(())
}

/// `M113Sync` — mapper 113.
///
/// The legacy `setmirror` is commented out ("only for HES 6in1"), so it is not
/// emitted.
fn sync_m113(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        u32::from((latche >> 3) & 7),
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        u32::from(((latche >> 3) & 8) | (latche & 7)),
    ))?;
    Ok(())
}

/// `M152Sync` — mapper 152.
fn sync_m152(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0x8000,
        u32::from((latche >> 4) & 7),
    ))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, u32::from(latche & 0x0F)))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        MIRROR_MODE_0 + u32::from((latche >> 7) & 1),
        0,
    ))?;
    Ok(())
}

/// `M180Sync` — mapper 180. The latch byte is used unmasked as a 16 KiB bank.
fn sync_m180(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, latche as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    Ok(())
}

/// `M184Sync` — mapper 184, the only `setchr4` user.
fn sync_m184(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr4, 0, 0x0000, latche as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr4, 0, 0x1000, (latche >> 4) as u32))?;
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    Ok(())
}

/// `M203Sync` — mapper 203. Both 16 KiB windows get the same bank.
fn sync_m203(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = u32::from((latche >> 2) & 3);
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, u32::from(latche & 3)))?;
    Ok(())
}

/// `M240Sync` — mapper 240. The WRAM mapping comes first, as in legacy.
fn sync_m240(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche >> 4) as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, u32::from(latche & 0x0F)))?;
    Ok(())
}

/// `M241Sync` — mapper 241.
fn sync_m241(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0))?;
    let bank = if latche & 0x80 != 0 {
        u32::from(latche | 8)
    } else {
        u32::from(latche)
    };
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, bank))?;
    Ok(())
}

/// `BMCA65ASSync` — UNIF board `A65AS`.
fn sync_a65as(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x40 != 0 {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            u32::from((latche >> 1) & 0x0F),
        ))?;
    } else {
        let hi = u32::from((latche & 0x30) >> 1);
        plan.push(PlanOp::new(
            OpKind::SetPrg16,
            0,
            0x8000,
            hi | u32::from(latche & 7),
        ))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, hi | 7))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    let mode = if latche & 0x80 != 0 {
        MIRROR_MODE_0 + u32::from((latche >> 5) & 1)
    } else {
        u32::from(((latche >> 3) & 1) ^ 1)
    };
    plan.push(PlanOp::new(OpKind::SetMirror, 0, mode, 0))?;
    Ok(())
}

/// `BMC11160Sync` — UNIF board `11160`.
fn sync_11160(_spec: &LatchSpec, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = u32::from((latche >> 4) & 7);
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, bank))?;
    plan.push(PlanOp::new(
        OpKind::SetChr8,
        0,
        0,
        (bank << 2) | u32::from(latche & 3),
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        u32::from((latche >> 7) & 1),
        0,
    ))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

/// Every board, keyed by `code`. `from_code` scans it linearly.
pub static PROFILES: &[LatchProfile] = &[
    // ---- the first four (already migrated before P3) --------------------
    LatchProfile {
        code: 2,
        mapper_number: 2,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        // Legacy passes `busc = info->ines2 && info->submapper == 2`.
        bus_conflict_capable: true,
        // ⚠️ R20: legacy's `UnromCart::save_mapper_state` derived this byte
        // from the header mirror through a `switch` that has no case labels,
        // so it is pinned to 0x00. Reproducing the actual output, not the
        // intent — "fixing" it would change `mapper_*.bin` goldens.
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: true,
        },
        sync: sync_uxrom,
    },
    LatchProfile {
        code: 3,
        mapper_number: 3,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: true,
        bus_conflict_capable: true,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_cnrom,
    },
    LatchProfile {
        code: 7,
        mapper_number: 7,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: true,
        bus_conflict_capable: false,
        // ANROM overrides the mirroring itself, so the body pins 0xFF.
        state: StateShape::Latche17 {
            mirror: MirrorByte::Ones,
            wram_from_header: false,
        },
        sync: sync_axrom,
    },
    LatchProfile {
        code: 13,
        mapper_number: 13,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_cprom,
    },
    // ---- A class: registered with carts and goldens ---------------------
    LatchProfile {
        code: 11,
        mapper_number: 11,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m11,
    },
    LatchProfile {
        code: 38,
        mapper_number: 38,
        write_window: (0x7000, 0x7FFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        // 16-byte `MapperStrategyA` body: `mapper38.bin` pins it.
        state: StateShape::StrategyA16,
        sync: sync_m38,
    },
    LatchProfile {
        code: 66,
        mapper_number: 66,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_mhrom,
    },
    LatchProfile {
        code: 70,
        mapper_number: 70,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m70,
    },
    LatchProfile {
        code: 78,
        mapper_number: 78,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m78,
    },
    LatchProfile {
        code: 86,
        mapper_number: 86,
        write_window: (0x6000, 0x6FFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m86,
    },
    LatchProfile {
        code: 87,
        mapper_number: 87,
        write_window: (0x6000, 0xFFFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m87,
    },
    LatchProfile {
        code: 89,
        mapper_number: 89,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m89,
    },
    LatchProfile {
        code: 93,
        mapper_number: 93,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        // 16-byte body: `mapper93.bin` pins it.
        state: StateShape::StrategyA16,
        sync: sync_ssunrom,
    },
    LatchProfile {
        code: 94,
        mapper_number: 94,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m94,
    },
    LatchProfile {
        code: 97,
        mapper_number: 97,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m97,
    },
    // ---- B class: registered by P3 (were in the A1 sweep list) ----------
    LatchProfile {
        code: 8,
        mapper_number: 8,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m8,
    },
    LatchProfile {
        code: 29,
        mapper_number: 29,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: true,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m29,
    },
    LatchProfile {
        code: 101,
        mapper_number: 101,
        write_window: (0x6000, 0x7FFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m101,
    },
    LatchProfile {
        code: 107,
        mapper_number: 107,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m107,
    },
    LatchProfile {
        code: 113,
        mapper_number: 113,
        write_window: (0x4100, 0x7FFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m113,
    },
    LatchProfile {
        code: 140,
        mapper_number: 140,
        write_window: (0x6000, 0x7FFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_mhrom,
    },
    LatchProfile {
        code: 144,
        mapper_number: 144,
        write_window: (0x8001, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m11,
    },
    LatchProfile {
        code: 152,
        mapper_number: 152,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m152,
    },
    LatchProfile {
        code: 180,
        mapper_number: 180,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m180,
    },
    LatchProfile {
        code: 184,
        mapper_number: 184,
        write_window: (0x6000, 0x7FFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m184,
    },
    LatchProfile {
        code: 203,
        mapper_number: 203,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m203,
    },
    LatchProfile {
        code: 240,
        mapper_number: 240,
        write_window: (0x4020, 0x5FFF),
        latch_init: 0,
        default_wram: true,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m240,
    },
    LatchProfile {
        code: 241,
        mapper_number: 241,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: true,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_m241,
    },
    // ---- C class: UNIF-only, registry sentinel codes --------------------
    //
    // These two had no cart and no state body before P3, so their 17-byte body
    // is a new baseline with no legacy anchor. The first byte carries the
    // sentinel code's low byte, which is the only value there is.
    LatchProfile {
        code: 300,
        mapper_number: 300,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_a65as,
    },
    LatchProfile {
        code: 301,
        mapper_number: 301,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: sync_11160,
    },
];

/// Resolve a board code.
pub fn profile_for(code: u32) -> Option<&'static LatchProfile> {
    PROFILES.iter().find(|p| p.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_profile_has_a_unique_code() {
        let mut codes: Vec<u32> = PROFILES.iter().map(|p| p.code).collect();
        let n = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), n, "duplicate board codes in the table");
        // 30 = the 4 boards migrated before P3 (2/3/7/13) + the 26 P3 targets.
        assert_eq!(n, 30, "the table must hold every board of the family");
    }

    #[test]
    fn the_five_ones_init_boards_are_the_ones_legacy_passes_zero_neg_one_for() {
        for code in [86, 87, 97, 101, 107] {
            assert_eq!(profile_for(code).unwrap().latch_init, 0xFF, "mapper {code}");
        }
        for code in [2, 3, 7, 13, 8, 11, 29, 38, 66, 70, 78, 89, 93, 94, 113, 140,
                     144, 152, 180, 184, 203, 240, 241, 300, 301] {
            assert_eq!(profile_for(code).unwrap().latch_init, 0, "mapper {code}");
        }
    }

    #[test]
    fn the_three_wram_boards_are_the_ones_legacy_passes_wram_one_for() {
        let wram: Vec<u32> = PROFILES
            .iter()
            .filter(|p| p.default_wram)
            .map(|p| p.code)
            .collect();
        // 2/3/7 are the pre-P3 boards (UNROM's default is false, CNROM/ANROM
        // true), so compare only the P3 additions.
        let p3: Vec<u32> = wram.into_iter().filter(|c| *c >= 8).collect();
        assert_eq!(p3, vec![29, 240, 241]);
    }

    #[test]
    fn only_unrom_and_cnrom_are_bus_conflict_capable() {
        let capable: Vec<u32> = PROFILES
            .iter()
            .filter(|p| p.bus_conflict_capable)
            .map(|p| p.code)
            .collect();
        assert_eq!(capable, vec![2, 3]);
    }

    #[test]
    fn the_eight_write_windows_match_the_legacy_init_calls() {
        let mut windows: Vec<(u32, u32)> =
            PROFILES.iter().map(|p| p.write_window).collect();
        windows.sort_unstable();
        windows.dedup();
        assert_eq!(
            windows,
            vec![
                (0x4020, 0x5FFF),
                (0x4100, 0x7FFF),
                (0x6000, 0x6FFF),
                (0x6000, 0x7FFF),
                (0x6000, 0xFFFF),
                (0x7000, 0x7FFF),
                (0x8000, 0xFFFF),
                (0x8001, 0xFFFF),
            ]
        );
    }

    #[test]
    fn only_mappers_38_and_93_have_the_16_byte_body() {
        let sixteen: Vec<u32> = PROFILES
            .iter()
            .filter(|p| p.state == StateShape::StrategyA16)
            .map(|p| p.code)
            .collect();
        assert_eq!(sixteen, vec![38, 93]);
    }

    #[test]
    fn only_anrom_pins_the_ones_mirror_byte() {
        let ones: Vec<u32> = PROFILES
            .iter()
            .filter(|p| {
                matches!(
                    p.state,
                    StateShape::Latche17 {
                        mirror: MirrorByte::Ones,
                        ..
                    }
                )
            })
            .map(|p| p.code)
            .collect();
        assert_eq!(ones, vec![7]);
    }
}
