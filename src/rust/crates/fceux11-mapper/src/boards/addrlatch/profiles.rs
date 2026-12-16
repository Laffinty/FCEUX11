//! One data table for the addrlatch family.
//!
//! The family is 23 `Latch_Init` boards in `src/boards/addrlatch.cpp`: one
//! **16-bit** latch, one write window, one `sync` that re-maps banks from the
//! latch value, and a state body.  Everything that differs between them is a
//! handful of constants plus the `sync` body, so a board is an
//! [`AddrLatchProfile`] and a `sync` function — not a type.
//!
//! P2 migrates the **A class** (58 / 59 / 60 / 61 / 92): the boards that are
//! already registered, already have a cart and already have a frozen golden
//! body.  P3 adds the B class (14 iNES boards) and the C class (4 UNIF-only
//! boards) to the same table.
//!
//! # Parity notes (read before changing anything)
//!
//! * **The latch is 16 bits wide and it stores the ADDRESS.**  Legacy
//!   `LatchWrite` does `latche = A` — the CPU bus *address* of the write,
//!   against `0x9000` with a 16-bit compare, and mapper 227 reads bit 9, so
//!   truncating it to 8 bits would change real behaviour.
//! * **`setmirror` gets a raw 0/1 here, not `MI_*`.**  The addrlatch syncs
//!   call `setmirror(((latche & 8) >> 3) ^ 1)` and friends — raw horizontal
//!   (0) / vertical (1) values.  The datalatch family uses the `MI_*`
//!   macros instead; do not mix the two.
//! * **The read window is `$6000-$FFFF`, not `$8000-$FFFF`.**  The
//!   datalatch family installs its read window at `$8000`; addrlatch's
//!   `LatchPower` installs `defread` over the whole `$6000-$FFFF`.
//! * **`defread` defaults to `CartBROB`,** the open-bus reader — not
//!   `CartBR`.  Only the boards that pass a read function differ: mapper 60
//!   (`BMCD1038Read`) and mapper 59 (`M59Read`).
//! * **Mapper 60's reset is not a latch reset.**  Legacy
//!   `BMCD1038Reset` only advances the dipswitch
//!   (`dipswitch = (dipswitch + 1) & 3`); it does not reset the latch and
//!   does not re-sync.  `ResetKind::Bmcd1038Dip` reproduces that.

use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

use super::AddrLatchSpec;

/// Which read handler a board installs on `$6000-$FFFF`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReadKind {
    /// Legacy `defread` default: the engine's open-bus reader (`CartBROB`).
    OpenBus,
    /// Mapper 60 (BMCD1038): the dipswitch when `latche` bit 8 is set,
    /// `CartBR(A)` otherwise.
    Bmcd1038,
    /// Mapper 59: zero when `latche` bit 8 is set, `CartBR(A)` otherwise.
    M59,
    /// Mapper 212: the open-bus read with bit 7 forced high when the address
    /// matches `(A & 0xE010) == 0x6000`.
    M212,
    /// UNIF `43272`: `CartBR(A & 0xFE)` when `latche` bit 10 is set,
    /// `CartBR(A)` otherwise.
    Unl43272,
}

/// Which reset behaviour a board has.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ResetKind {
    /// Legacy `LatchReset`: `latche = latch_init`, then re-sync.
    LatchDefault,
    /// Legacy `BMCD1038Reset`: `dipswitch = (dipswitch + 1) & 3` — and
    /// nothing else (no latch reset, no re-sync).
    Bmcd1038Dip,
    /// Legacy `UNL43272Reset`: `latche = 0` and a re-sync — it **ignores**
    /// the board's own init value (`0x0081`).
    Unl43272Zero,
}

/// Everything about one board that is not its `sync` body.
pub struct AddrLatchProfile {
    /// The key `AddrLatchSpec::board` carries (an iNES mapper number).
    pub code: u32,
    /// What the state body's first field carries.
    pub mapper_number: u32,
    /// Legacy `Latch_Init`'s `adr0` / `adr1`.
    pub write_window: (u32, u32),
    /// Legacy `Latch_Init`'s `init` parameter — **16 bits**.
    pub latch_init: u16,
    /// Legacy `Latch_Init`'s `wram` parameter.
    pub default_wram: bool,
    /// Which read handler the board installs.
    pub read: ReadKind,
    /// Which reset behaviour the board has.
    pub reset: ResetKind,
    /// Whether the board owns a dipswitch byte.
    pub has_dipswitch: bool,
    /// The mapping ops for the current latch value.
    pub sync: fn(&AddrLatchSpec, u16, &mut Plan) -> Result<(), PlanFull>,
}

impl std::fmt::Debug for AddrLatchProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddrLatchProfile")
            .field("code", &self.code)
            .field("mapper_number", &self.mapper_number)
            .field("write_window", &self.write_window)
            .field("latch_init", &self.latch_init)
            .field("default_wram", &self.default_wram)
            .field("read", &self.read)
            .field("reset", &self.reset)
            .field("has_dipswitch", &self.has_dipswitch)
            .finish_non_exhaustive()
    }
}

// -----------------------------------------------------------------------------
// The sync bodies — one per legacy `*Sync`, in `addrlatch.cpp` order
// -----------------------------------------------------------------------------

/// `BMCD1038Sync` — mapper 60.
fn sync_bmc_d1038(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x80 != 0 {
        let bank = ((latche & 0x70) >> 4) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche & 0x60) >> 5) as u32,
        ))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche & 8) >> 3) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `BMCGK192Sync` — mapper 58.
fn sync_bmc_gk192(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x40 != 0 {
        let bank = (latche & 7) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 1) & 3) as u32,
        ))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, ((latche >> 3) & 7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche & 0x80) >> 7) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M59Sync` — mapper 59.
fn sync_m59(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        ((latche >> 4) & 7) as u32,
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 0x7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        ((latche >> 3) & 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M61Sync` — mapper 61.
fn sync_m61(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if ((latche & 0x10) << 1) ^ (latche & 0x20) != 0 {
        let bank = (((latche & 0xF) << 1) | ((latche & 0x20) >> 4)) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche & 0xF) as u32))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 7) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M92Sync` — mapper 92 (JALECO JF-19).
///
/// The `latche >= 0x9000` test is a **16-bit** comparison in legacy; the
/// high half of the latch decides which pair of cases is live.
fn sync_m92(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let reg = latche & 0xF0;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, 0))?;
    if latche >= 0x9000 {
        match reg {
            0xD0 => plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, (latche & 15) as u32))?,
            0xE0 => plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 15) as u32))?,
            _ => {}
        }
    } else {
        match reg {
            0xB0 => plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, (latche & 15) as u32))?,
            0x70 => plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 15) as u32))?,
            _ => {}
        }
    }
    Ok(())
}

/// `M174Sync` — mapper 174 (NTDec 5-in-1).
fn sync_m174(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x80 != 0 {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 5) & 3) as u32,
        ))?;
    } else {
        let bank = ((latche >> 4) & 7) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, ((latche >> 1) & 7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        ((latche & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M200Sync` — mapper 200.
fn sync_m200(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = (latche & 7) as u32;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, bank))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        ((latche & 8) >> 3) as u32,
        0,
    ))?;
    Ok(())
}

/// `M201Sync` — mapper 201.
fn sync_m201(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, (latche & 3) as u32))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 3) as u32))?;
    Ok(())
}

/// `M202Sync` — mapper 202.
fn sync_m202(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let mirror = (latche & 1) as u32;
    let bank = ((latche >> 1) & 0x7) as u32;
    // Legacy: `select = mirror & (bank >> 2)` — a *bitwise* and of the mirror
    // bit with the bank's high bit.
    let select = mirror & (bank >> 2);
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0x8000,
        if select != 0 { bank & 6 } else { bank },
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0xC000,
        if select != 0 { (bank & 6) | 1 } else { bank },
    ))?;
    plan.push(PlanOp::new(OpKind::SetMirror, 0, mirror ^ 1, 0))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, bank))?;
    Ok(())
}

/// `M204Sync` — mapper 204.
fn sync_m204(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let tmp2 = (latche & 0x6) as u32;
    let tmp1 = tmp2 + if tmp2 == 0x6 { 0 } else { (latche & 1) as u32 };
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, tmp1))?;
    plan.push(PlanOp::new(
        OpKind::SetPrg16,
        0,
        0xC000,
        tmp2 + if tmp2 == 0x6 { 1 } else { (latche & 1) as u32 },
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, tmp1))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 4) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M212Sync` — mapper 212.
fn sync_m212(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x4000 != 0 {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 1) & 3) as u32,
        ))?;
    } else {
        let bank = (latche & 7) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 3) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M213Sync` — mapper 213.
fn sync_m213(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x40 != 0 {
        let bank = (latche & 7) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 1) & 3) as u32,
        ))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, ((latche >> 3) & 7) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche & 1) ^ ((latche >> 6) & 1)) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M214Sync` — mapper 214.
fn sync_m214(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = ((latche >> 2) & 3) as u32;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 3) as u32))?;
    Ok(())
}

/// `M217Sync` — mapper 217 (Redefined Discrete BMC).
fn sync_m217(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        ((latche >> 2) & 3) as u32,
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 7) as u32))?;
    Ok(())
}

/// `M227Sync` — mapper 227.
///
/// The CHR write-protection switch comes **first** in legacy, and it is the
/// one op the family needs that the original table could not express: it
/// re-applies the CHR mapping of chip 0 with the write-protection flag, using
/// the chip's *current* buffer as the input.
fn sync_m227(spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let s = (latche & 1) as u32;
    let p = (((latche >> 2) & 0x1F) + ((latche & 0x100) >> 3)) as u32;
    let l = ((latche >> 9) & 1) as u32;

    // "Only Waixing appear to have battery flag enabled, while multicarts",
    // "don't. Multicarts needs CHR-RAM protect in NROM modes, so only apply",
    // "CHR-RAM protect on non battery-enabled carts."
    let protected = spec.battery == 0 && (latche & 0x80) == 0x80;
    plan.push(PlanOp::new(
        OpKind::SetChrMappingWritable,
        0,
        0x2000,
        if protected { 0 } else { 1 },
    ))?;

    if (latche >> 7) & 1 != 0 {
        if s != 0 {
            plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, p >> 1))?;
        } else {
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, p))?;
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, p))?;
        }
    } else if s != 0 {
        if l != 0 {
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, p & 0x3E))?;
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, p | 7))?;
        } else {
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, p & 0x3E))?;
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, p & 0x38))?;
        }
    } else if l != 0 {
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, p))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, p | 7))?;
    } else {
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, p))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, p & 0x38))?;
    }

    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 1) & 1) ^ 1) as u32,
        0,
    ))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg8r, 0x10, 0x6000, 0))?;
    Ok(())
}

/// `M229Sync` — mapper 229.
fn sync_m229(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, latche as u32))?;
    if latche & 0x1e == 0 {
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
    } else {
        let bank = (latche & 0x1F) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    }
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 5) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M231Sync` — mapper 231.
fn sync_m231(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    if latche & 0x20 != 0 {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 1) & 0x0F) as u32,
        ))?;
    } else {
        let bank = (latche & 0x1E) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    }
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 7) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `M242Sync` — mapper 242.
fn sync_m242(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(OpKind::SetPrg8r, 0x10, 0x6000, 0))?;
    plan.push(PlanOp::new(
        OpKind::SetPrg32,
        0,
        0x8000,
        ((latche >> 3) & 0xf) as u32,
    ))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 1) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `BMC810544CA1Sync` — mapper 261 (810544-C-A1).
fn sync_bmc_810544ca1(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = (latche >> 7) as u32;
    if latche & 0x40 != 0 {
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, bank))?;
    } else {
        let half = (bank << 1) | ((latche >> 5) & 1) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, half))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, half))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, (latche & 0x0f) as u32))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 4) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `BMC190in1Sync` — UNIF `190in1`.
fn sync_bmc_190in1(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let bank = ((latche >> 2) & 7) as u32;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
    plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, bank))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        ((latche & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `UNL43272Sync` — UNIF `43272`.
///
/// The "unrecognized command" branch only printed a message in legacy (the
/// plan's Q4 decision: the log is dropped, it is the family's only non-state
/// difference), so it emits no op.
fn sync_unl_43272(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    if latche & 0x81 == 0x81 {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche & 0x38) >> 3) as u32,
        ))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    plan.push(PlanOp::new(OpKind::SetMirror, 0, 0, 0))?;
    Ok(())
}

/// `BMCG146Sync` — UNIF `G-146`.
fn sync_bmc_g146(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
    if latche & 0x800 != 0 {
        // UNROM mode. The second term is C++'s `bool` -> int conversion of
        // `(latche & 0x40) >> 6`, which is 0 or 1.
        let extra = ((latche & 0x40) >> 6) as u32;
        plan.push(PlanOp::new(
            OpKind::SetPrg16,
            0,
            0x8000,
            ((latche as u32) & 0x1F) | (latche as u32 & extra),
        ))?;
        plan.push(PlanOp::new(
            OpKind::SetPrg16,
            0,
            0xC000,
            ((latche as u32) & 0x18) | 7,
        ))?;
    } else if latche & 0x40 != 0 {
        let bank = (latche & 0x1F) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            ((latche >> 1) & 0x0F) as u32,
        ))?;
    }
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche & 0x80) >> 7) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

/// `BMCNTD03Sync` — UNIF `NTD-03`.
fn sync_bmc_ntd03(_spec: &AddrLatchSpec, latche: u16, plan: &mut Plan) -> Result<(), PlanFull> {
    let prg = ((latche >> 10) & 0x1e) as u32;
    let chr = (((latche & 0x0300) >> 5) | (latche & 7)) as u32;
    if latche & 0x80 != 0 {
        let bank = prg | ((latche >> 6) & 1) as u32;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, bank))?;
    } else {
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, prg >> 1))?;
    }
    plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, chr))?;
    plan.push(PlanOp::new(
        OpKind::SetMirror,
        0,
        (((latche >> 10) & 1) ^ 1) as u32,
        0,
    ))?;
    Ok(())
}

// -----------------------------------------------------------------------------
// The table
// -----------------------------------------------------------------------------

/// Every board of the family, in `code` order.
///
/// P2 ships the A class; P3 appends the B class and the C class.
pub static PROFILES: &[AddrLatchProfile] = &[
    AddrLatchProfile {
        code: 58,
        mapper_number: 58,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_bmc_gk192,
    },
    AddrLatchProfile {
        code: 59,
        mapper_number: 59,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::M59,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m59,
    },
    AddrLatchProfile {
        code: 60,
        mapper_number: 60,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::Bmcd1038,
        reset: ResetKind::Bmcd1038Dip,
        has_dipswitch: true,
        sync: sync_bmc_d1038,
    },
    AddrLatchProfile {
        code: 61,
        mapper_number: 61,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m61,
    },
    AddrLatchProfile {
        code: 92,
        mapper_number: 92,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x80B0,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m92,
    },
    // ---- the B class (14 iNES boards) -------------------------------------
    AddrLatchProfile {
        code: 174,
        mapper_number: 174,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m174,
    },
    AddrLatchProfile {
        code: 200,
        mapper_number: 200,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0xFFFF,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m200,
    },
    AddrLatchProfile {
        code: 201,
        mapper_number: 201,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0xFFFF,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m201,
    },
    AddrLatchProfile {
        code: 202,
        mapper_number: 202,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m202,
    },
    AddrLatchProfile {
        code: 204,
        mapper_number: 204,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0xFFFF,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m204,
    },
    AddrLatchProfile {
        code: 212,
        mapper_number: 212,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::M212,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m212,
    },
    AddrLatchProfile {
        code: 213,
        mapper_number: 213,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m213,
    },
    AddrLatchProfile {
        code: 214,
        mapper_number: 214,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m214,
    },
    AddrLatchProfile {
        code: 217,
        mapper_number: 217,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m217,
    },
    AddrLatchProfile {
        code: 227,
        mapper_number: 227,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: true,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m227,
    },
    AddrLatchProfile {
        code: 229,
        mapper_number: 229,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m229,
    },
    AddrLatchProfile {
        code: 231,
        mapper_number: 231,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m231,
    },
    AddrLatchProfile {
        code: 242,
        mapper_number: 242,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: true,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_m242,
    },
    AddrLatchProfile {
        code: 261,
        mapper_number: 261,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_bmc_810544ca1,
    },
    // ---- the C class (4 UNIF-only boards) ---------------------------------
    // No iNES mapper number: the registry gives them the sentinel ids
    // 302-305 (300/301 already belong to A65AS/11160), so an iNES cartridge
    // can never reach them.
    AddrLatchProfile {
        code: 302,
        mapper_number: 302,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_bmc_190in1,
    },
    AddrLatchProfile {
        code: 303,
        mapper_number: 303,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0081,
        default_wram: false,
        read: ReadKind::Unl43272,
        reset: ResetKind::Unl43272Zero,
        // Legacy registers the DIPSW chunk here but never reads it — a quirk
        // that is reproduced verbatim (the chunk is part of the savestate
        // layout).
        has_dipswitch: true,
        sync: sync_unl_43272,
    },
    AddrLatchProfile {
        code: 304,
        mapper_number: 304,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_bmc_g146,
    },
    AddrLatchProfile {
        code: 305,
        mapper_number: 305,
        write_window: (0x8000, 0xFFFF),
        latch_init: 0x0000,
        default_wram: false,
        read: ReadKind::OpenBus,
        reset: ResetKind::LatchDefault,
        has_dipswitch: false,
        sync: sync_bmc_ntd03,
    },
];

/// The profile of the board `code`, if the family knows it.
pub fn profile_for(code: u32) -> Option<&'static AddrLatchProfile> {
    PROFILES.iter().find(|p| p.code == code)
}
