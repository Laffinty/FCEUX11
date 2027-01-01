//! Mapper family origH01 (current generator F03) on the Rust backend
//! (P3 batch 3 worker A).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources: `src/boards/34.cpp`, `82.cpp`, `99.cpp`, `lh32.cpp`,
//! `156.cpp`, `177.cpp`, `246.cpp` (iNES 34 / 82 / 99 / 125 / 156 / 177 / 246)
//! and `ks7012.cpp` (UNIF KS7012, board code 630; UNIF LH32 reuses 125).
//!
//! Every board registers its legacy ex-state cells in legacy registration
//! order: `WRAM` first (the chip 0x10 buffer legacy allocated with
//! `FCEU_gmalloc_unique`), then the `StateRegs` entries:
//!
//!   34     WRAM(8192), REGS(3)
//!   82     WRAM(8192), REGS(9), CTRL(1)
//!   99     WRAM(8192), LATC(1)
//!   125    WRAM(8192), REG(1)
//!   156    WRAM(8192), PREG(1), CRGL(8), CRGH(8), MIRR(1)
//!   177    WRAM(8192), REG(1)
//!   246    WRAM(2048), REGS(8)
//!   KS7012 WRAM(8192), REGS(1)
//!
//! Init-phase (`begin`): every board calls
//! `SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1)` in legacy; expressed as
//! op 22 over cell 0.
//!
//! 156's `mirrisused` is a legacy file-scope static that is NOT part of
//! `StateRegs`, so it stays a runtime-only field here (not a cell): after a
//! savestate restore the live value is used, exactly like legacy.
//!
//! 156's Reset zeroes the registers WITHOUT a Sync (mappings keep the old
//! values until the next `$C000-$CFFF` write), so its reset plan is empty.
//!
//! 246's Sync only re-maps `$6800-$6FFF` (setprg2r) and `$8000-$FFFF`, so a
//! state restore leaves `$6000-$67FF` and `$7000-$7FFF` untouched.
//!
//! All boards share the 16-byte StrategyA snapshot body (mapper_number,
//! mirror, wram, battery wram) through `encode_snapshot`.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// iNES board 34 (NINA-001).
pub const BOARD_M34: u32 = 34;
/// iNES board 82 (Taito X1-017).
pub const BOARD_M82: u32 = 82;
/// iNES board 99 (VS Uni/Dual-system).
pub const BOARD_M99: u32 = 99;
/// iNES board 125 (FDS LH32; the UNIF name LH32 reuses this code).
pub const BOARD_M125: u32 = 125;
/// iNES board 156.
pub const BOARD_M156: u32 = 156;
/// iNES board 177.
pub const BOARD_M177: u32 = 177;
/// iNES board 246.
pub const BOARD_M246: u32 = 246;
/// UNIF-only board code for KS7012 (P3 batch 3 sentinel 630).
pub const BOARD_UNIF_KS7012: u32 = 630;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// CHIP_WRAM: the PRG chip the legacy WRAM buffer is mapped on (0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// `MI_0` from src/cart.h = `MirrorMode::Mode0` = 2 (single-screen low).
/// Legacy 156 calls `setmirror(MI_0)` in Sync whenever `mirrisused == 0`;
/// the value is NOT 0 (0 is `MI_H`).
pub const MIRROR_MI0: u32 = 2;

/// Legacy WRAMSIZE for every board except 246.
pub const WRAM_LEN_8192: usize = 8192;
/// Legacy WRAMSIZE of mapper 246 (only 2 KiB at $6800).
pub const WRAM_LEN_M246: usize = 2048;

/// Bridge handler ids (same names and values on the C++ side,
/// `src/mapper_p3e_rust.cpp`; the Rust lock test cross-checks the two).
pub const H01_M34_WRITE_ID: u8 = 232;
pub const H01_M82_WRITE_ID: u8 = 233;
pub const H01_M99_WRITE_ID: u8 = 234;
pub const H01_M125_WRITE_ID: u8 = 235;
pub const H01_M156_WRITE_ID: u8 = 236;
pub const H01_M177_WRITE_ID: u8 = 237;
pub const H01_M246_WRITE_ID: u8 = 238;
pub const H01_KS7012_WRITE_ID: u8 = 239;

/// Which board of the family this context is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    M34,
    M82,
    M99,
    M125,
    M156,
    M177,
    M246,
    Ks7012,
}

impl Kind {
    pub fn board_code(self) -> u32 {
        match self {
            Kind::M34 => BOARD_M34,
            Kind::M82 => BOARD_M82,
            Kind::M99 => BOARD_M99,
            Kind::M125 => BOARD_M125,
            Kind::M156 => BOARD_M156,
            Kind::M177 => BOARD_M177,
            Kind::M246 => BOARD_M246,
            Kind::Ks7012 => BOARD_UNIF_KS7012,
        }
    }

    /// Whether legacy `*_Init` sets `info->Reset`.
    pub fn has_reset(self) -> bool {
        matches!(self, Kind::M156 | Kind::Ks7012)
    }

    /// Legacy WRAMSIZE of this board.
    pub fn wram_len(self) -> usize {
        match self {
            Kind::M246 => WRAM_LEN_M246,
            _ => WRAM_LEN_8192,
        }
    }

    /// The board's own write handler id.
    pub fn write_handler_id(self) -> u8 {
        match self {
            Kind::M34 => H01_M34_WRITE_ID,
            Kind::M82 => H01_M82_WRITE_ID,
            Kind::M99 => H01_M99_WRITE_ID,
            Kind::M125 => H01_M125_WRITE_ID,
            Kind::M156 => H01_M156_WRITE_ID,
            Kind::M177 => H01_M177_WRITE_ID,
            Kind::M246 => H01_M246_WRITE_ID,
            Kind::Ks7012 => H01_KS7012_WRITE_ID,
        }
    }
}

pub fn kind_for(board: u32) -> Option<Kind> {
    match board {
        BOARD_M34 => Some(Kind::M34),
        BOARD_M82 => Some(Kind::M82),
        BOARD_M99 => Some(Kind::M99),
        BOARD_M125 => Some(Kind::M125),
        BOARD_M156 => Some(Kind::M156),
        BOARD_M177 => Some(Kind::M177),
        BOARD_M246 => Some(Kind::M246),
        BOARD_UNIF_KS7012 => Some(Kind::Ks7012),
        _ => None,
    }
}

/// Whether the ABI spec's board belongs to the origH01 family.
pub fn owns_board(board: u32) -> bool {
    kind_for(board).is_some()
}

/// Ex-state cell layout of one board, in legacy registration order.
pub fn cell_defs(kind: Kind) -> &'static [(&'static [u8], usize)] {
    match kind {
        // Legacy: AddExState(WRAM, "WRAM") then StateRegs { regs, 3, "REGS" }.
        Kind::M34 => &[(b"WRAM\0", WRAM_LEN_8192), (b"REGS\0", 3)],
        // 82: StateRegs { regs, 9, "REGS" }, { &ctrl, 1, "CTRL" }.
        Kind::M82 => &[
            (b"WRAM\0", WRAM_LEN_8192),
            (b"REGS\0", 9),
            (b"CTRL\0", 1),
        ],
        // 99: StateRegs { &latch, 1, "LATC" }.
        Kind::M99 => &[(b"WRAM\0", WRAM_LEN_8192), (b"LATC\0", 1)],
        // 125: StateRegs { &reg, 1, "REG" }.
        Kind::M125 => &[(b"WRAM\0", WRAM_LEN_8192), (b"REG\0", 1)],
        // 156: StateRegs { PREG, CRGL, CRGH, MIRR }.
        Kind::M156 => &[
            (b"WRAM\0", WRAM_LEN_8192),
            (b"PREG\0", 1),
            (b"CRGL\0", 8),
            (b"CRGH\0", 8),
            (b"MIRR\0", 1),
        ],
        // 177: StateRegs { &reg, 1, "REG" }.
        Kind::M177 => &[(b"WRAM\0", WRAM_LEN_8192), (b"REG\0", 1)],
        // 246: StateRegs { regs, 8, "REGS" } with a 2 KiB WRAM.
        Kind::M246 => &[(b"WRAM\0", WRAM_LEN_M246), (b"REGS\0", 8)],
        // KS7012: StateRegs { &reg, 1, "REGS" }.
        Kind::Ks7012 => &[(b"WRAM\0", WRAM_LEN_8192), (b"REGS\0", 1)],
    }
}

#[inline]
fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// origH01 family state machine: one board selected by `spec.board`.
pub struct H01 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    ptrs: [*mut u8; 8],
    lens: [usize; 8],
    /// 156 only: legacy file-scope static, not in StateRegs (not saved).
    mirrisused: u8,
}

impl H01 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = kind_for(spec.board).ok_or(MapperError::BadSpec)?;
        let defs = cell_defs(kind);
        if defs.is_empty() || defs.len() > 8 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 8];
        let mut lens = [0usize; 8];
        for (i, (tag, len)) in defs.iter().enumerate() {
            let ptr = cells.add(tag, *len).map_err(|_| MapperError::BadSpec)?;
            ptrs[i] = ptr;
            lens[i] = *len;
        }
        Ok(Self {
            spec,
            kind,
            cells,
            ptrs,
            lens,
            mirrisused: 0,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    pub fn wram_len(&self) -> usize {
        self.kind.wram_len()
    }

    pub fn mirrisused(&self) -> u8 {
        self.mirrisused
    }

    #[inline]
    fn rd(&self, cell: usize, off: usize) -> u8 {
        debug_assert!(self.lens[cell] > off);
        // SAFETY: the pointer is a cell owned by this H01 and the offset is
        // within the cell length (checked in debug builds).
        unsafe { *self.ptrs[cell].add(off) }
    }

    #[inline]
    fn wr(&self, cell: usize, off: usize, v: u8) {
        debug_assert!(self.lens[cell] > off);
        // SAFETY: same as rd().
        unsafe { *self.ptrs[cell].add(off) = v; }
    }

    // ---------------------------------------------------------------------
    // Legacy Sync() per board
    // ---------------------------------------------------------------------

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.kind {
            Kind::M34 => {
                let regs0 = self.rd(1, 0);
                let regs1 = self.rd(1, 1);
                let regs2 = self.rd(1, 2);
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, regs0 as u32)?;
                emit(plan, OpKind::SetChr4, 0, 0x0000, regs1 as u32)?;
                emit(plan, OpKind::SetChr4, 0, 0x1000, regs2 as u32)?;
            }
            Kind::M82 => {
                let ctrl = self.rd(2, 0);
                let swap = ((ctrl & 2) as u32) << 11;
                emit(
                    plan,
                    OpKind::SetChr2,
                    0,
                    0x0000 ^ swap,
                    (self.rd(1, 0) >> 1) as u32,
                )?;
                emit(
                    plan,
                    OpKind::SetChr2,
                    0,
                    0x0800 ^ swap,
                    (self.rd(1, 1) >> 1) as u32,
                )?;
                emit(plan, OpKind::SetChr1, 0, 0x1000 ^ swap, self.rd(1, 2) as u32)?;
                emit(plan, OpKind::SetChr1, 0, 0x1400 ^ swap, self.rd(1, 3) as u32)?;
                emit(plan, OpKind::SetChr1, 0, 0x1800 ^ swap, self.rd(1, 4) as u32)?;
                emit(plan, OpKind::SetChr1, 0, 0x1c00 ^ swap, self.rd(1, 5) as u32)?;
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, self.rd(1, 6) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, self.rd(1, 7) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, self.rd(1, 8) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
                emit(plan, OpKind::SetMirror, 0, (ctrl & 1) as u32, 0)?;
            }
            Kind::M99 => {
                let latch = self.rd(1, 0);
                emit(plan, OpKind::SetChr8, 0, 0, ((latch >> 2) & 1) as u32)?;
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, (latch & 4) as u32)?;
            }
            Kind::M125 => {
                let reg = self.rd(1, 0);
                emit(plan, OpKind::SetPrg8, 0, 0x6000, reg as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, !3u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xa000, !2u32)?;
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0xc000, 0)?;
                emit(plan, OpKind::SetPrg8, 0, 0xe000, !0u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            Kind::M156 => {
                for i in 0..8usize {
                    let bank = (self.rd(2, i) as u32) | ((self.rd(3, i) as u32) << 8);
                    emit(plan, OpKind::SetChr1, 0, (i as u32) << 10, bank)?;
                }
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg16, 0, 0x8000, self.rd(1, 0) as u32)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
                if self.mirrisused != 0 {
                    emit(plan, OpKind::SetMirror, 0, (self.rd(4, 0) ^ 1) as u32, 0)?;
                } else {
                    emit(plan, OpKind::SetMirror, 0, MIRROR_MI0, 0)?;
                }
            }
            Kind::M177 => {
                let reg = self.rd(1, 0);
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (reg & 0x1f) as u32)?;
                emit(
                    plan,
                    OpKind::SetMirror,
                    0,
                    (((reg & 0x20) >> 5) ^ 1) as u32,
                    0,
                )?;
            }
            Kind::M246 => {
                // Legacy setprg2r(0x10, 0x6800, 0): op 27, the 2 KiB slice of
                // the 2048-byte WRAM chip.
                emit(plan, OpKind::SetPrg2r, CHIP_WRAM, 0x6800, 0)?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, self.rd(1, 0) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, self.rd(1, 1) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, self.rd(1, 2) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, self.rd(1, 3) as u32)?;
                emit(plan, OpKind::SetChr2, 0, 0x0000, self.rd(1, 4) as u32)?;
                emit(plan, OpKind::SetChr2, 0, 0x0800, self.rd(1, 5) as u32)?;
                emit(plan, OpKind::SetChr2, 0, 0x1000, self.rd(1, 6) as u32)?;
                emit(plan, OpKind::SetChr2, 0, 0x1800, self.rd(1, 7) as u32)?;
            }
            Kind::Ks7012 => {
                let reg = self.rd(1, 0);
                emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (reg & 1) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
        }
        Ok(())
    }

    /// Legacy Init phase: every board does
    /// `SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1)`.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_prg_mapping(
            CHIP_WRAM,
            mem_cell(0),
            self.kind.wram_len() as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy Power() of each board: register defaults, Sync(), then the
    /// board's handler windows and the cheat-RAM registration.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M34 => {
                // regs[0] = regs[1] = 0; regs[2] = 1;
                self.wr(1, 0, 0);
                self.wr(1, 1, 0);
                self.wr(1, 2, 1);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7ffc)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7ffc)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xffff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M34_WRITE_ID,
                    0x7ffd,
                    0xffff,
                )?;
                self.cheat_ram(plan)?;
            }
            Kind::M82 => {
                // No register default (the cells start zeroed).
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xffff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7fff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M82_WRITE_ID,
                    0x7ef0,
                    0x7efc,
                )?;
                self.cheat_ram(plan)?;
            }
            Kind::M99 => {
                self.wr(1, 0, 0); // latch = 0
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallWrite, H01_M99_WRITE_ID, 0x4016, 0x4016)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xffff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7fff)?;
                self.cheat_ram(plan)?;
            }
            Kind::M125 => {
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xffff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0xC000, 0xdfff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M125_WRITE_ID,
                    0x6000,
                    0x6000,
                )?;
                self.cheat_ram(plan)?;
            }
            Kind::M156 => {
                // Legacy Power calls M156Reset() before Sync().
                self.reset_cells();
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xffff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7fff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M156_WRITE_ID,
                    0xC000,
                    0xCfff,
                )?;
                self.cheat_ram(plan)?;
            }
            Kind::M177 => {
                self.wr(1, 0, 0); // reg = 0
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7fff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7fff)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xffff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M177_WRITE_ID,
                    0x8000,
                    0xffff,
                )?;
                self.cheat_ram(plan)?;
            }
            Kind::M246 => {
                // regs[0..4] = ~0 (the four CHR registers keep their zero).
                self.wr(1, 0, 0xff);
                self.wr(1, 1, 0xff);
                self.wr(1, 2, 0xff);
                self.wr(1, 3, 0xff);
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_M246_WRITE_ID,
                    0x6000,
                    0x67ff,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6800, 0x6fff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6800, 0x6fff)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xffff)?;
                self.cheat_ram(plan)?;
            }
            Kind::Ks7012 => {
                self.wr(1, 0, 0xff); // reg = ~0
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7fff)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7fff)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xffff)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    H01_KS7012_WRITE_ID,
                    0x8000,
                    0xffff,
                )?;
                self.cheat_ram(plan)?;
            }
        }
        Ok(())
    }

    fn cheat_ram(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let pages = (self.kind.wram_len() >> 10) as u32;
        plan.push(PlanOp::cheat_ram(mem_cell(0), 0, pages, 0x6000))?;
        Ok(())
    }

    /// 156's M156Reset: zero the saved registers and the unsaved `mirrisused`
    /// flag.  It deliberately emits NO ops (legacy does not Sync).
    fn reset_cells(&mut self) {
        for i in 0..8usize {
            self.wr(2, i, 0);
            self.wr(3, i, 0);
        }
        self.wr(1, 0, 0);
        self.wr(4, 0, 0);
        self.mirrisused = 0;
    }

    /// Legacy write handlers (one per board).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M34 => {
                if addr >= 0x8000 {
                    self.wr(1, 0, val);
                } else {
                    match addr {
                        0x7ffd => self.wr(1, 0, val),
                        0x7ffe => self.wr(1, 1, val),
                        0x7fff => self.wr(1, 2, val),
                        _ => {}
                    }
                }
                self.sync_into(plan)?;
            }
            Kind::M82 => {
                if addr <= 0x7ef5 {
                    self.wr(1, (addr & 7) as usize, val);
                } else {
                    match addr {
                        0x7ef6 => self.wr(2, 0, val & 3),
                        0x7efa => self.wr(1, 6, val >> 2),
                        0x7efb => self.wr(1, 7, val >> 2),
                        0x7efc => self.wr(1, 8, val >> 2),
                        _ => {}
                    }
                }
                self.sync_into(plan)?;
            }
            Kind::M99 => {
                self.wr(1, 0, val);
                self.sync_into(plan)?;
            }
            Kind::M125 => {
                self.wr(1, 0, val);
                self.sync_into(plan)?;
            }
            Kind::M156 => match addr {
                0xC000..=0xC003 => {
                    self.wr(2, (addr & 3) as usize, val);
                    self.sync_into(plan)?;
                }
                0xC004..=0xC007 => {
                    self.wr(3, (addr & 3) as usize, val);
                    self.sync_into(plan)?;
                }
                0xC008..=0xC00B => {
                    self.wr(2, 4 + (addr & 3) as usize, val);
                    self.sync_into(plan)?;
                }
                0xC00C..=0xC00F => {
                    self.wr(3, 4 + (addr & 3) as usize, val);
                    self.sync_into(plan)?;
                }
                0xC010 => {
                    self.wr(1, 0, val);
                    self.sync_into(plan)?;
                }
                0xC014 => {
                    self.wr(4, 0, val);
                    self.mirrisused = 1;
                    self.sync_into(plan)?;
                }
                _ => {}
            },
            Kind::M177 => {
                self.wr(1, 0, val);
                self.sync_into(plan)?;
            }
            Kind::M246 => {
                self.wr(1, (addr & 7) as usize, val);
                self.sync_into(plan)?;
            }
            Kind::Ks7012 => match addr {
                0xE0A0 => {
                    self.wr(1, 0, 0);
                    self.sync_into(plan)?;
                }
                0xEE36 => {
                    self.wr(1, 0, 1);
                    self.sync_into(plan)?;
                }
                _ => {}
            },
        }
        Ok(())
    }

    /// Legacy Reset handlers: 156 zeroes the registers without a Sync (empty
    /// plan); KS7012 sets reg = ~0 and Syncs; every other board has none.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M156 => self.reset_cells(),
            Kind::Ks7012 => {
                self.wr(1, 0, 0xff);
                self.sync_into(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync() on every board.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync_into(plan)
    }

    pub fn snapshot_into(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        if dst.len() < STATE_LEN {
            return Err(MapperError::BadState);
        }
        Ok(crate::state::encode_snapshot(
            self.spec.mapper_number,
            self.spec.mirror,
            self.spec.wram_size_hdr,
            self.spec.bat_wram_hdr,
            dst,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::MapperError;
    use crate::dispatch::MapperBoard;
    use crate::plan::Plan;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 2,
            chr_banks_8k: 1,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 0,
            chr_kb: 0,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    const ALL_BOARDS: [u32; 8] = [
        BOARD_M34,
        BOARD_M82,
        BOARD_M99,
        BOARD_M125,
        BOARD_M156,
        BOARD_M177,
        BOARD_M246,
        BOARD_UNIF_KS7012,
    ];

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    #[test]
    fn owns_exactly_the_eight_h01_boards() {
        for b in ALL_BOARDS {
            assert!(owns_board(b), "origH01 must own board {b}");
            assert!(kind_for(b).is_some());
        }
        for b in [0u32, 26, 33, 35, 629, 631, 632] {
            assert!(!owns_board(b), "origH01 must not own board {b}");
        }
    }

    #[test]
    fn board_codes_and_reset_flags_match_legacy() {
        assert_eq!(kind_for(34).unwrap().board_code(), 34);
        assert_eq!(kind_for(125).unwrap().board_code(), 125);
        assert_eq!(kind_for(630).unwrap().board_code(), 630);
        // Only 156 and KS7012 install info->Reset.
        for b in ALL_BOARDS {
            let k = kind_for(b).unwrap();
            let want = b == BOARD_M156 || b == BOARD_UNIF_KS7012;
            assert_eq!(k.has_reset(), want, "board {b} reset flag");
        }
    }

    #[test]
    fn cells_match_the_legacy_state_regs_order_and_lengths() {
        let want: [(u32, &[(&[u8], usize)]); 8] = [
            (34, &[(b"WRAM", 8192), (b"REGS", 3)]),
            (82, &[(b"WRAM", 8192), (b"REGS", 9), (b"CTRL", 1)]),
            (99, &[(b"WRAM", 8192), (b"LATC", 1)]),
            (125, &[(b"WRAM", 8192), (b"REG", 1)]),
            (
                156,
                &[
                    (b"WRAM", 8192),
                    (b"PREG", 1),
                    (b"CRGL", 8),
                    (b"CRGH", 8),
                    (b"MIRR", 1),
                ],
            ),
            (177, &[(b"WRAM", 8192), (b"REG", 1)]),
            (246, &[(b"WRAM", 2048), (b"REGS", 8)]),
            (630, &[(b"WRAM", 8192), (b"REGS", 1)]),
        ];
        for (board, cells) in want {
            let defs = cell_defs(kind_for(board).unwrap());
            assert_eq!(defs.len(), cells.len(), "board {board} cell count");
            for (i, (tag, len)) in cells.iter().enumerate() {
                // cell_defs tags carry the NUL terminator.
                let def_tag = &defs[i].0[..defs[i].0.len() - 1];
                assert_eq!(def_tag, *tag, "board {board} cell {i} tag");
                assert_eq!(defs[i].1, *len, "board {board} cell {i} len");
            }
        }
    }

    #[test]
    fn handler_ids_are_unique_in_range_and_match_the_bridge() {
        let mut ids: Vec<u8> = ALL_BOARDS
            .iter()
            .map(|&b| kind_for(b).unwrap().write_handler_id())
            .collect();
        assert_eq!(ids, vec![232, 233, 234, 235, 236, 237, 238, 239]);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 8, "handler ids must be unique");
        assert!(ids.iter().all(|&id| id >= 232 && id <= 255));

        // Cross-language lock: every bridge constexpr must have the same name
        // and value on the Rust side.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../src/mapper_p3e_rust.cpp");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut found = 0usize;
        for line in text.lines() {
            let line = line.trim();
            let rest = match line.strip_prefix("constexpr uint8_t ") {
                Some(r) => r,
                None => continue,
            };
            let eq = match rest.find('=') {
                Some(i) => i,
                None => continue,
            };
            let name = rest[..eq].trim();
            let value: u8 = rest[eq + 1..]
                .trim()
                .trim_end_matches(';')
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("bridge constant {name} is not a literal"));
            let rust = match name {
                "H01_M34_WRITE_ID" => H01_M34_WRITE_ID,
                "H01_M82_WRITE_ID" => H01_M82_WRITE_ID,
                "H01_M99_WRITE_ID" => H01_M99_WRITE_ID,
                "H01_M125_WRITE_ID" => H01_M125_WRITE_ID,
                "H01_M156_WRITE_ID" => H01_M156_WRITE_ID,
                "H01_M177_WRITE_ID" => H01_M177_WRITE_ID,
                "H01_M246_WRITE_ID" => H01_M246_WRITE_ID,
                "H01_KS7012_WRITE_ID" => H01_KS7012_WRITE_ID,
                other => panic!("unexpected bridge constant {other}"),
            };
            assert_eq!(value, rust, "bridge/Rust constant {name} disagree");
            found += 1;
        }
        assert_eq!(found, 8, "the bridge must declare all 8 handler ids");
    }

    #[test]
    fn begin_sets_up_the_wram_chip_with_the_legacy_size() {
        for b in ALL_BOARDS {
            let h = H01::new(spec(b)).unwrap();
            let mut plan = Plan::new();
            MapperBoard::begin(&h, &mut plan).unwrap();
            let want_len = if b == BOARD_M246 { 2048 } else { 8192 };
            assert_eq!(
                ops(&plan),
                vec![(OpKind::SetupPrgMapping as u8, 0x10, mem_cell(0) as u32,
                      want_len as u32 | (1u32 << 31))],
                "board {b} begin"
            );
        }
    }

    #[test]
    fn power_of_m34_matches_legacy_sync_and_windows() {
        let mut h = H01::new(spec(BOARD_M34)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        let k = OpKind::SetPrg8r as u8;
        assert_eq!(got[0], (k, 0x10, 0x6000, 0));
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[2], (OpKind::SetChr4 as u8, 0, 0x0000, 0));
        assert_eq!(got[3], (OpKind::SetChr4 as u8, 0, 0x1000, 1));
        assert_eq!(
            got[4],
            (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7ffc)
        );
        assert_eq!(
            got[5],
            (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7ffc)
        );
        assert_eq!(
            got[6],
            (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xffff)
        );
        assert_eq!(got[7], (OpKind::InstallWrite as u8, H01_M34_WRITE_ID, 0x7ffd, 0xffff));
        assert_eq!(got[8], (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000));
        assert_eq!(got.len(), 9);
    }

    #[test]
    fn m34_write_decodes_the_three_addresses_and_the_upper_window() {
        let mut h = H01::new(spec(BOARD_M34)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        // $7FFE tgt regs[1] (chr4 lo); $7FFF tgt regs[2] (chr4 hi).
        // Sync order: [0] setprg8r, [1] setprg32, [2] setchr4 lo, [3] setchr4 hi.
        h.write_into(0x7ffe, 0x03, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[2], (OpKind::SetChr4 as u8, 0, 0x0000, 3));
        assert_eq!(got[3], (OpKind::SetChr4 as u8, 0, 0x1000, 1));
        // $8000+ always hits regs[0] (prg32).
        h.write_into(0x8000, 0x07, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 7));
        // $7FFF tgt regs[2].
        h.write_into(0x7fff, 0x05, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[3], (OpKind::SetChr4 as u8, 0, 0x1000, 5));
        // An unmatched address still Syncs (legacy falls through to Sync()).
        h.write_into(0x7ffc, 0x99, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 4);
    }

    #[test]
    fn m82_sync_swaps_chr_windows_and_masks_ctrl() {
        let mut h = H01::new(spec(BOARD_M82)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        h.write_into(0x7ef6, 0x02, 0, &mut plan).unwrap();
        let got = ops(&plan);
        // swap = (ctrl & 2) << 11 = 0x1000
        assert_eq!(got[0], (OpKind::SetChr2 as u8, 0, 0x1000, 0));
        assert_eq!(got[1], (OpKind::SetChr2 as u8, 0, 0x1800, 0));
        assert_eq!(got[2], (OpKind::SetChr1 as u8, 0, 0x0000, 0));
        assert_eq!(got[5], (OpKind::SetChr1 as u8, 0, 0x0c00, 0));
        assert_eq!(got[11], (OpKind::SetMirror as u8, 0, 0, 0));
        // ctrl = V & 3: 0xFF keeps only bits 0/1.
        h.write_into(0x7ef6, 0xff, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[11], (OpKind::SetMirror as u8, 0, 1, 0));
        // $7EFA -> regs[6] = V >> 2 (prg8 at $8000).
        h.write_into(0x7efa, 0x88, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[7], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x22));
        // A register write below $7EF6.
        h.write_into(0x7ef0, 0x04, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetChr2 as u8, 0, 0x1000, 2));
    }

    #[test]
    fn m99_write_latches_and_maps_like_legacy() {
        let mut h = H01::new(spec(BOARD_M99)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        // Power installs the $4016 write handler.
        assert!(ops(&plan).contains(&(OpKind::InstallWrite as u8, H01_M99_WRITE_ID, 0x4016, 0x4016)));
        h.write_into(0x4016, 0x04, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetChr8 as u8, 0, 0, 1));
        assert_eq!(got[1], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[3], (OpKind::SetPrg8 as u8, 0, 0x8000, 4));
        h.write_into(0x4016, 0x08, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetChr8 as u8, 0, 0, (0x08u32 >> 2) & 1));
        assert_eq!(got[3], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
    }

    #[test]
    fn m125_sync_maps_prg8_windows_and_chr8_zero() {
        let mut h = H01::new(spec(BOARD_M125)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0));
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, !3u32));
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xa000, !2u32));
        assert_eq!(got[3], (OpKind::SetPrg8r as u8, 0x10, 0xc000, 0));
        assert_eq!(got[4], (OpKind::SetPrg8 as u8, 0, 0xe000, !0u32));
        assert_eq!(got[5], (OpKind::SetChr8 as u8, 0, 0, 0));
        h.write_into(0x6000, 0x05, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 5));
    }

    #[test]
    fn m156_registers_chr_pairs_and_mirror_use_flag() {
        let mut h = H01::new(spec(BOARD_M156)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetChr1 as u8, 0, 0x0000, 0));
        assert_eq!(got[7], (OpKind::SetChr1 as u8, 0, 0x1c00, 0));
        assert_eq!(got[8], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(got[9], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(got[10], (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32));
        // mirrisused == 0 at power -> setmirror(MI_0) (Mode0 = 2).
        assert_eq!(got[11], (OpKind::SetMirror as u8, 0, MIRROR_MI0, 0));
        // chrlo[5] at $C009, chrhi[5] at $C00D combine into page 5's bank.
        h.write_into(0xC009, 0x06, 0, &mut plan).unwrap();
        h.write_into(0xC00D, 0x15, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[5], (OpKind::SetChr1 as u8, 0, 0x1400, 0x1506));
        // mirr write sets mirrisused and toggles the mirror bit.
        h.write_into(0xC014, 0x00, 0, &mut plan).unwrap();
        assert_eq!(h.mirrisused(), 1);
        assert_eq!(ops(&plan)[11], (OpKind::SetMirror as u8, 0, 1, 0));
        h.write_into(0xC014, 0x01, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[11], (OpKind::SetMirror as u8, 0, 0, 0));
        // A write with no case emits no ops.
        h.write_into(0xC011, 0xEE, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
        // $C010 prg16.
        h.write_into(0xC010, 0xFF, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[9], (OpKind::SetPrg16 as u8, 0, 0x8000, 0xFF));
    }

    #[test]
    fn m156_reset_zeroes_registers_without_emitting_a_sync() {
        let mut h = H01::new(spec(BOARD_M156)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        h.write_into(0xC010, 0x0A, 0, &mut plan).unwrap();
        h.write_into(0xC014, 0x02, 0, &mut plan).unwrap();
        h.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "M156Reset must not Sync");
        assert_eq!(h.mirrisused(), 0);
        // Registers are zeroed, so the next Sync maps prg 0 / mirror MI_0.
        h.resync_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[9], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(got[11], (OpKind::SetMirror as u8, 0, MIRROR_MI0, 0));
    }

    #[test]
    fn m177_masks_the_prg_bank_and_mirror() {
        let mut h = H01::new(spec(BOARD_M177)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(got[1], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 1, 0));
        h.write_into(0x8000, 0x25, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x05));
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 0, 0));
        h.write_into(0xFFFF, 0xFF, 0, &mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x1F));
        // (0xFF & 0x20) >> 5 ^ 1 = 1 ^ 1 = 0 (MI_H).
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 0, 0));
    }

    #[test]
    fn m246_uses_op27_and_only_maps_the_6800_slice() {
        let mut h = H01::new(spec(BOARD_M246)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got[0], (OpKind::SetPrg2r as u8, 0x10, 0x6800, 0));
        assert_eq!(OpKind::SetPrg2r as u8, 27);
        // regs[0..4] = ~0, regs[4..8] = 0.
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xFF));
        assert_eq!(got[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFF));
        assert_eq!(got[5], (OpKind::SetChr2 as u8, 0, 0x0000, 0));
        assert_eq!(got[8], (OpKind::SetChr2 as u8, 0, 0x1800, 0));
        // Power windows: write $6000-$67FF, read/write WRAM at $6800-$6FFF,
        // read $8000-$FFFF, and NO write handler above $6800.
        assert!(got.contains(&(OpKind::InstallWrite as u8, H01_M246_WRITE_ID, 0x6000, 0x67ff)));
        assert!(got.contains(&(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6800, 0x6fff)));
        assert!(got.contains(&(OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6800, 0x6fff)));
        assert!(got.contains(&(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xffff)));
        assert_eq!(got.last().unwrap(), &(OpKind::CheatRam as u8, mem_cell(0), 2, 0x6000));
        // Write uses A & 7 so $6008 aliases regs[0].
        h.write_into(0x6008, 0x09, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x09));
        // Resync leaves $6000/$7000 alone: only the 6800 slice + 8000-FFFF.
        h.resync_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got.len(), 9);
        assert_eq!(got[0], (OpKind::SetPrg2r as u8, 0x10, 0x6800, 0));
    }

    #[test]
    fn ks7012_fixed_address_writes_and_reset() {
        let mut h = H01::new(spec(BOARD_UNIF_KS7012)).unwrap();
        let mut plan = Plan::new();
        h.power_into(&mut plan).unwrap();
        let got = ops(&plan);
        // reg = ~0 -> prg32 bank 1; chr8(0); wram chip.
        assert_eq!(got[0], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(got[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert!(got.contains(&(OpKind::InstallWrite as u8, H01_KS7012_WRITE_ID, 0x8000, 0xffff)));
        // $E0A0 -> reg = 0 (value ignored).
        h.write_into(0xE0A0, 0x55, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        // $EE36 -> reg = 1.
        h.write_into(0xEE36, 0x00, 0, &mut plan).unwrap();
        assert_eq!(ops(&plan)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        // Any other address in the window does nothing.
        h.write_into(0xE0A1, 0x00, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
        // Reset: reg = ~0 and Sync (bank 1).
        h.write_into(0xE0A0, 0x00, 0, &mut plan).unwrap();
        h.reset_into(&mut plan).unwrap();
        assert_eq!(ops(&plan)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
    }

    #[test]
    fn only_156_and_ks7012_emit_a_reset_plan() {
        for b in ALL_BOARDS {
            let mut h = H01::new(spec(b)).unwrap();
            let mut plan = Plan::new();
            h.reset_into(&mut plan).unwrap();
            let has = h.kind().has_reset();
            if b == BOARD_M156 {
                assert_eq!(plan.len, 0, "156 reset plan is empty (no Sync)");
            } else if b == BOARD_UNIF_KS7012 {
                assert!(plan.len != 0, "KS7012 reset Syncs");
                assert!(has);
            } else {
                assert_eq!(plan.len, 0, "board {b} has no reset");
                assert!(!has);
            }
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        for b in ALL_BOARDS {
            let mut s = spec(b);
            s.mirror = 1;
            s.wram_size_hdr = 7;
            s.bat_wram_hdr = 8;
            let h = H01::new(s).unwrap();
            assert_eq!(h.state_len(), 16);
            let mut dst = [0u8; 16];
            assert_eq!(h.snapshot_into(&mut dst).unwrap(), 16);
            assert_eq!(dst[0] as u32, b & 0xFF);
            let _ = MapperError::BadState;
        }
    }
}
