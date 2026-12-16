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
}

/// Which reset behaviour a board has.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ResetKind {
    /// Legacy `LatchReset`: `latche = latch_init`, then re-sync.
    LatchDefault,
    /// Legacy `BMCD1038Reset`: `dipswitch = (dipswitch + 1) & 3` — and
    /// nothing else (no latch reset, no re-sync).
    Bmcd1038Dip,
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
];

/// The profile of the board `code`, if the family knows it.
pub fn profile_for(code: u32) -> Option<&'static AddrLatchProfile> {
    PROFILES.iter().find(|p| p.code == code)
}
