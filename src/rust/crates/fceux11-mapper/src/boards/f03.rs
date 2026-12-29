//! Mapper family origF03 (current generator F02) on the Rust backend
//! (P3 batch 2 worker D).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources (all UNIF-only, board codes 617..=624):
//!   `80013-B.cpp`, `ax5705.cpp`, `bb.cpp`, `bs-5.cpp`, `eh8813a.cpp`,
//!   `gs-2004.cpp`, `gs-2013.cpp`, `hp898f.cpp`.
//!
//! Each board has its own ex-state cells in legacy StateRegs order, its own
//! Sync() plan, its own write branch and (where legacy installs one) its own
//! Reset() thunk.  The read handler of EH8813A (`$8000-$FFFF`) is a C++ thunk
//! in `src/mapper_p3d_rust.cpp` that reads the two Rust-owned cells `ADRL` /
//! `HWMO` and forwards the redirected address to `CartBR` (same pattern as
//! mapper 90's read thunk).
//!
//! All boards share the 16-byte StrategyA snapshot body (mapper_number,
//! mirror, wram, battery wram), spelled through `encode_snapshot` like the
//! other post-P3 families.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR,
    HANDLER_P3_F03_80013B_WRITE, HANDLER_P3_F03_AX5705_WRITE, HANDLER_P3_F03_BB_WRITE,
    HANDLER_P3_F03_BS5_WRITE, HANDLER_P3_F03_EH8813A_WRITE,
    HANDLER_P3_F03_EH8813A_READ, HANDLER_P3_F03_GS2004_WRITE,
    HANDLER_P3_F03_GS2013_WRITE, HANDLER_P3_F03_HP898F_WRITE,
};
use crate::state_cells::StateCells;

/// UNIF sentinel board codes reserved by the batch-2 baseline.
pub const BOARD_80013B: u32 = 617;
pub const BOARD_AX5705: u32 = 618;
pub const BOARD_BB: u32 = 619;
pub const BOARD_BS5: u32 = 620;
pub const BOARD_EH8813A: u32 = 621;
pub const BOARD_GS2004: u32 = 622;
pub const BOARD_GS2013: u32 = 623;
pub const BOARD_HP898F: u32 = 624;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// `MI_V` (setmirror(1)): vertical mirroring.
const MIRROR_V: u32 = 1;

/// Which board of the family this context is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    B80013B,
    Ax5705,
    Bb,
    Bs5,
    Eh8813a,
    Gs2004,
    Gs2013,
    Hp898f,
}

impl Kind {
    pub fn board_code(self) -> u32 {
        match self {
            Kind::B80013B => BOARD_80013B,
            Kind::Ax5705 => BOARD_AX5705,
            Kind::Bb => BOARD_BB,
            Kind::Bs5 => BOARD_BS5,
            Kind::Eh8813a => BOARD_EH8813A,
            Kind::Gs2004 => BOARD_GS2004,
            Kind::Gs2013 => BOARD_GS2013,
            Kind::Hp898f => BOARD_HP898F,
        }
    }

    /// Whether legacy `*_Init` sets `info->Reset`.
    pub fn has_reset(self) -> bool {
        matches!(
            self,
            Kind::B80013B | Kind::Bs5 | Kind::Eh8813a | Kind::Gs2004 | Kind::Gs2013 | Kind::Hp898f
        )
    }
}

pub fn kind_for(board: u32) -> Option<Kind> {
    match board {
        BOARD_80013B => Some(Kind::B80013B),
        BOARD_AX5705 => Some(Kind::Ax5705),
        BOARD_BB => Some(Kind::Bb),
        BOARD_BS5 => Some(Kind::Bs5),
        BOARD_EH8813A => Some(Kind::Eh8813a),
        BOARD_GS2004 => Some(Kind::Gs2004),
        BOARD_GS2013 => Some(Kind::Gs2013),
        BOARD_HP898F => Some(Kind::Hp898f),
        _ => None,
    }
}

pub fn owns_board(board: u32) -> bool {
    kind_for(board).is_some()
}

fn cell_defs(kind: Kind) -> &'static [(&'static [u8], usize)] {
    match kind {
        // 80013-B: BREG, RREG, RMODE (mirror is a dead legacy static).
        Kind::B80013B => &[(b"BREG\0", 1), (b"RREG\0", 1), (b"RMODE\0", 1)],
        // ax5705: IRQC, IRQA, PRG(2), CHR(8), MIRR.
        Kind::Ax5705 => &[
            (b"IRQC\0", 1),
            (b"IRQA\0", 1),
            (b"PRG\0", 2),
            (b"CHR\0", 8),
            (b"MIRR\0", 1),
        ],
        Kind::Bb => &[(b"REG\0", 1), (b"CHR\0", 1)],
        // bs-5: PREG(4), CREG(4); dip_switch is not saved.
        Kind::Bs5 => &[(b"PREG\0", 4), (b"CREG\0", 4)],
        // eh8813a: ADRL(2 LE), DATL, HWMO.
        Kind::Eh8813a => &[(b"ADRL\0", 2), (b"DATL\0", 1), (b"HWMO\0", 1)],
        // gs-2004 / gs-2013: REGS, MIRR (mirr is a dead legacy static).
        Kind::Gs2004 | Kind::Gs2013 => &[(b"REGS\0", 1), (b"MIRR\0", 1)],
        // hp898f: REGS(2).
        Kind::Hp898f => &[(b"REGS\0", 2)],
    }
}

#[inline]
fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// origF03 family state machine: one board selected by `spec.board`.
pub struct F03 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    ptrs: [*mut u8; 8],
    cell_lens: [usize; 8],
    /// bs-5 only; runtime-only (legacy does not save it).
    dip_switch: u8,
}

impl F03 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = kind_for(spec.board).ok_or(MapperError::BadSpec)?;
        let defs = cell_defs(kind);
        if defs.is_empty() || defs.len() > 8 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 8];
        let mut cell_lens = [0usize; 8];
        for (i, (tag, len)) in defs.iter().enumerate() {
            let ptr = cells.add(tag, *len).map_err(|_| MapperError::BadSpec)?;
            ptrs[i] = ptr;
            cell_lens[i] = *len;
        }
        Ok(Self {
            spec,
            kind,
            cells,
            ptrs,
            cell_lens,
            dip_switch: 0,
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

    #[inline]
    fn rd(&self, cell: usize, off: usize) -> u8 {
        debug_assert!(self.cell_lens[cell] > off);
        // SAFETY: the pointer is a cell owned by this F03 and the offset is
        // within the cell length (checked in debug builds).
        unsafe { *self.ptrs[cell].add(off) }
    }

    #[inline]
    fn wr(&self, cell: usize, off: usize, v: u8) {
        debug_assert!(self.cell_lens[cell] > off);
        // SAFETY: same as rd().
        unsafe { *self.ptrs[cell].add(off) = v; }
    }

    fn latch16(&self) -> u16 {
        (self.rd(0, 0) as u16) | ((self.rd(0, 1) as u16) << 8)
    }

    fn set_latch16(&self, v: u16) {
        self.wr(0, 0, (v & 0xFF) as u8);
        self.wr(0, 1, (v >> 8) as u8);
    }

    // ---------------------------------------------------------------------
    // Legacy Sync() per board
    // ---------------------------------------------------------------------

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.kind {
            Kind::B80013B => {
                let bios = self.rd(0, 0);
                let rom = self.rd(1, 0);
                let mode = self.rd(2, 0);
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                if mode & 2 != 0 {
                    emit(
                        plan,
                        OpKind::SetPrg16r,
                        0,
                        0x8000,
                        ((bios & 0x0F) | (rom & 0x70)) as u32,
                    )?;
                } else {
                    emit(
                        plan,
                        OpKind::SetPrg16r,
                        1,
                        0x8000,
                        (bios & 3) as u32,
                    )?;
                }
                emit(plan, OpKind::SetPrg16r, 0, 0xC000, (rom & 0x7F) as u32)?;
                emit(
                    plan,
                    OpKind::SetMirror,
                    0,
                    (((bios >> 4) & 1) ^ 1) as u32,
                    0,
                )?;
            }
            Kind::Ax5705 => {
                let prg0 = self.rd(2, 0);
                let prg1 = self.rd(2, 1);
                emit(plan, OpKind::SetPrg8, 0, 0x8000, prg0 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, prg1 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
                for i in 0..8usize {
                    emit(
                        plan,
                        OpKind::SetChr1,
                        0,
                        (i as u32) << 10,
                        self.rd(3, i) as u32,
                    )?;
                }
                emit(
                    plan,
                    OpKind::SetMirror,
                    0,
                    ((self.rd(4, 0) ^ 1) & 1) as u32,
                    0,
                )?;
            }
            Kind::Bb => {
                let reg = self.rd(0, 0);
                let chr = self.rd(1, 0);
                emit(plan, OpKind::SetPrg8, 0, 0x6000, (reg & 3) as u32)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, !0u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, (chr & 3) as u32)?;
            }
            Kind::Bs5 => {
                for i in 0..4usize {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x8000 + ((i as u32) << 13),
                        self.rd(0, i) as u32,
                    )?;
                }
                for i in 0..4usize {
                    emit(
                        plan,
                        OpKind::SetChr2,
                        0,
                        (i as u32) << 11,
                        self.rd(1, i) as u32,
                    )?;
                }
                emit(plan, OpKind::SetMirror, 0, MIRROR_V, 0)?;
            }
            Kind::Eh8813a => {
                let latch = self.latch16();
                let prg = (latch & 7) as u8;
                emit(plan, OpKind::SetChr8, 0, 0, self.rd(1, 0) as u32)?;
                if latch & 0x80 != 0 {
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, prg as u32)?;
                    emit(plan, OpKind::SetPrg16, 0, 0xC000, prg as u32)?;
                } else {
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, (prg >> 1) as u32)?;
                }
                emit(plan, OpKind::SetMirror, 0, MIRROR_V, 0)?;
            }
            Kind::Gs2004 => {
                emit(plan, OpKind::SetPrg8r, 1, 0x6000, 0)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, self.rd(0, 0) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            Kind::Gs2013 => {
                let reg = self.rd(0, 0);
                emit(plan, OpKind::SetPrg8r, 0, 0x6000, !0u32)?;
                emit(
                    plan,
                    OpKind::SetPrg32r,
                    ((reg & 8) >> 3) as u8,
                    0x8000,
                    reg as u32,
                )?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            Kind::Hp898f => {
                let r0 = self.rd(0, 0);
                let r1 = self.rd(0, 1);
                let chr = (r0 >> 4) & 7;
                let prg = (r1 >> 3) & 7;
                let dec = (r1 >> 4) & 4;
                let mask = ((r0 & 1) << 2) | (r0 & 2);
                emit(plan, OpKind::SetChr8, 0, 0, (chr & !mask) as u32)?;
                emit(plan, OpKind::SetPrg16, 0, 0x8000, (prg & !dec) as u32)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, (prg | dec) as u32)?;
                emit(plan, OpKind::SetMirror, 0, (r1 >> 7) as u32, 0)?;
            }
        }
        Ok(())
    }

    fn write_ax5705(&self, addr: u32, val: u8) {
        let prg = |v: u8| -> u8 {
            ((v & 2) << 2) | ((v & 8) >> 2) | (v & 5)
        };
        let hi = |v: u8| -> u8 {
            ((((v & 4) >> 1) | ((v & 2) << 1) | (v & 0x09)) << 4) as u8
        };
        let chr_lo = |idx: usize, v: u8| {
            self.wr(3, idx, (self.rd(3, idx) & 0xF0) | (v & 0x0F));
        };
        let chr_hi = |idx: usize, v: u8| {
            self.wr(3, idx, (self.rd(3, idx) & 0x0F) | hi(v));
        };
        match addr & 0xF00F {
            0x8000 => self.wr(2, 0, prg(val)),
            0x8008 => self.wr(4, 0, val & 1),
            0xA000 => self.wr(2, 1, prg(val)),
            0xA008 => chr_lo(0, val),
            0xA009 => chr_hi(0, val),
            0xA00A => chr_lo(1, val),
            0xA00B => chr_hi(1, val),
            0xC000 => chr_lo(2, val),
            0xC001 => chr_hi(2, val),
            0xC002 => chr_lo(3, val),
            0xC003 => chr_hi(3, val),
            0xC008 => chr_lo(4, val),
            0xC009 => chr_hi(4, val),
            0xC00A => chr_lo(5, val),
            0xC00B => chr_hi(5, val),
            0xE000 => chr_lo(6, val),
            0xE001 => chr_hi(6, val),
            0xE002 => chr_lo(7, val),
            0xE003 => chr_hi(7, val),
            _ => {}
        }
    }

    // ---------------------------------------------------------------------
    // Power / write / reset / resync
    // ---------------------------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::B80013B => {
                self.wr(0, 0, 0);
                self.wr(1, 0, 0);
                self.wr(2, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_80013B_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Ax5705 => {
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_AX5705_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Bb => {
                self.wr(1, 0, 0);
                self.wr(0, 0, 0xFF);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_BB_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Bs5 => {
                self.dip_switch = 0;
                for i in 0..4usize {
                    self.wr(0, i, 0xFF);
                }
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_BS5_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Eh8813a => {
                self.set_latch16(0);
                self.wr(1, 0, 0);
                self.wr(2, 0, 0);
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_P3_F03_EH8813A_READ,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_EH8813A_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Gs2004 => {
                self.wr(0, 0, 0xFF);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_GS2004_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Gs2013 => {
                self.wr(0, 0, 0xFF);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_GS2013_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Hp898f => {
                self.wr(0, 0, 0);
                self.wr(0, 1, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F03_HP898F_WRITE,
                    0x6000,
                    0xFFFF,
                )?;
            }
        }
        Ok(())
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::B80013B => {
                let reg = ((addr >> 13) & 3) as u8;
                if reg == 0 {
                    self.wr(0, 0, val);
                } else {
                    self.wr(1, 0, val);
                    self.wr(2, 0, reg);
                }
                self.sync_into(plan)?;
            }
            Kind::Ax5705 => {
                self.write_ax5705(addr, val);
                self.sync_into(plan)?;
            }
            Kind::Bb => {
                if (addr & 0x9000) == 0x8000 {
                    self.wr(0, 0, val);
                    self.wr(1, 0, val);
                } else {
                    self.wr(1, 0, val & 1);
                }
                self.sync_into(plan)?;
            }
            Kind::Bs5 => {
                let bank_sel = ((addr & 0xC00) >> 10) as usize;
                match addr & 0xF000 {
                    0x8000 => self.wr(1, bank_sel, (addr & 0x1F) as u8),
                    0xA000 => {
                        let gate = 1u32 << (self.dip_switch as u32 + 4);
                        if (addr & gate) != 0 {
                            self.wr(0, bank_sel, (addr & 0x0F) as u8);
                        }
                    }
                    _ => {}
                }
                self.sync_into(plan)?;
            }
            Kind::Eh8813a => {
                if (self.latch16() & 0x100) == 0 {
                    self.set_latch16((addr & 0x1FF) as u16);
                    self.wr(1, 0, val & 0x0F);
                }
                self.sync_into(plan)?;
            }
            Kind::Gs2004 | Kind::Gs2013 => {
                self.wr(0, 0, val);
                self.sync_into(plan)?;
            }
            Kind::Hp898f => {
                if (addr & 0x6000) == 0x6000 {
                    let idx = ((addr & 4) >> 2) as usize;
                    self.wr(0, idx, val);
                    self.sync_into(plan)?;
                }
            }
        }
        Ok(())
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::B80013B => {
                self.wr(0, 0, 0);
                self.wr(1, 0, 0);
                self.wr(2, 0, 0);
                self.sync_into(plan)?;
            }
            Kind::Ax5705 | Kind::Bb => {
                // Legacy Init installs no Reset for these boards.
            }
            Kind::Bs5 => {
                self.dip_switch = (self.dip_switch + 1) & 3;
                for i in 0..4usize {
                    self.wr(0, i, 0xFF);
                }
                self.sync_into(plan)?;
            }
            Kind::Eh8813a => {
                self.set_latch16(0);
                self.wr(1, 0, 0);
                self.wr(2, 0, (self.rd(2, 0) + 1) & 0x0F);
                self.sync_into(plan)?;
            }
            Kind::Gs2004 | Kind::Gs2013 => {
                // Legacy Reset writes reg = ~0 and deliberately does NOT Sync.
                self.wr(0, 0, 0xFF);
            }
            Kind::Hp898f => {
                self.wr(0, 0, 0);
                self.wr(0, 1, 0);
                self.sync_into(plan)?;
            }
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync() only (all eight boards install one).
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
    use crate::plan::{OpKind, Plan};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 8,
            chr_banks_8k: 8,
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

    fn board(code: u32) -> F03 {
        F03::new(spec(code)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut F03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F03, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn reset(b: &mut F03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_the_eight_orig_f03_sentinel_codes() {
        for code in 617..=624u32 {
            assert!(owns_board(code), "board {code} must be owned by F03");
        }
        for code in [0u32, 1, 222, 471, 616, 625, 629, 630] {
            assert!(!owns_board(code), "board {code} must not be owned by F03");
        }
        assert_eq!(kind_for(617), Some(Kind::B80013B));
        assert_eq!(kind_for(624), Some(Kind::Hp898f));
        let expected_reset = [617u32, 620, 621, 622, 623, 624];
        for code in 617..=624u32 {
            assert_eq!(
                kind_for(code).unwrap().has_reset(),
                expected_reset.contains(&code),
                "reset flag for board {code}"
            );
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F03::new(spec(616)).err(), Some(MapperError::BadSpec));
        assert_eq!(F03::new(spec(625)).err(), Some(MapperError::BadSpec));
        assert_eq!(F03::new(spec(222)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_the_legacy_state_regs_order_for_all_eight_boards() {
        let cases: [(u32, &[(&[u8], u32)]); 8] = [
            (617, &[(b"BREG\0", 1), (b"RREG\0", 1), (b"RMODE\0", 1)]),
            (
                618,
                &[
                    (b"IRQC\0", 1),
                    (b"IRQA\0", 1),
                    (b"PRG\0", 2),
                    (b"CHR\0", 8),
                    (b"MIRR\0", 1),
                ],
            ),
            (619, &[(b"REG\0", 1), (b"CHR\0", 1)]),
            (620, &[(b"PREG\0", 4), (b"CREG\0", 4)]),
            (621, &[(b"ADRL\0", 2), (b"DATL\0", 1), (b"HWMO\0", 1)]),
            (622, &[(b"REGS\0", 1), (b"MIRR\0", 1)]),
            (623, &[(b"REGS\0", 1), (b"MIRR\0", 1)]),
            (624, &[(b"REGS\0", 2)]),
        ];
        for (code, expect) in cases {
            let b = board(code);
            let cells = &b.cells;
            assert_eq!(cells.len(), expect.len(), "board {code} cell count");
            for (i, (tag, len)) in expect.iter().enumerate() {
                assert_eq!(cells.tag_at(i), Some(*tag), "board {code} tag {i}");
                assert_eq!(cells.len_at(i), Some(*len), "board {code} len {i}");
                assert_eq!(cells.capacity_at(i), Some(*len), "board {code} cap {i}");
            }
        }
    }

    #[test]
    fn m80013b_power_write_reset_and_resync() {
        let mut b = board(617);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16r as u8, 1, 0x8000, 0),
                (OpKind::SetPrg16r as u8, 0, 0xC000, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F03_80013B_WRITE, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0)), (0, 0, 0));

        // $A000 sets rom_prg and rom_mode = 1 (mode bit 1 clear).
        let got = write(&mut b, 0xA000, 0x12);
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0)), (0, 0x12, 1));
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16r as u8, 1, 0x8000, 0),
                (OpKind::SetPrg16r as u8, 0, 0xC000, 0x12),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        // $C000 sets rom_mode = 2 (bit 1 set): chip 0 at $8000 uses
        // (bios & 0xF) | (rom & 0x70).
        let got = write(&mut b, 0xC000, 0x5A);
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0)), (0, 0x5A, 2));
        assert_eq!(got[1], (OpKind::SetPrg16r as u8, 0, 0x8000, 0x50));
        assert_eq!(got[2], (OpKind::SetPrg16r as u8, 0, 0xC000, 0x5A));
        // $8000 sets bios_prg only.
        write(&mut b, 0x8000, 0x35);
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0)), (0x35, 0x5A, 2));
        let got = write(&mut b, 0x8000, 0x35);
        // bios bit4 set -> mirror mode 0; mode still 2 -> chip0 pair.
        assert_eq!(got[1], (OpKind::SetPrg16r as u8, 0, 0x8000, 0x55));
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 0, 0));

        let r = reset(&mut b);
        assert_eq!(r.len(), 4);
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0)), (0, 0, 0));
        assert_eq!(resync(&b), r);
    }

    #[test]
    fn ax5705_power_write_and_sync() {
        let mut b = board(618);
        assert_eq!(power(&mut b).len(), 4 + 8 + 1 + 2);
        assert_eq!(b.rd(2, 0), 0);
        assert_eq!(b.rd(2, 1), 0);
        assert_eq!(b.rd(4, 0), 0);

        // $8000: ((V & 2) << 2) | ((V & 8) >> 2) | (V & 5).
        let got = write(&mut b, 0x8000, 0x0F);
        assert_eq!(b.rd(2, 0), 0x0F);
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x0F));
        // $A000 operator.
        write(&mut b, 0xA000, 0xFF);
        assert_eq!(b.rd(2, 1), 0x0F);
        // mirror: mirr = V & 1, Sync uses mirr ^ 1.
        let got = write(&mut b, 0x8008, 0x01);
        assert_eq!(b.rd(4, 0), 1);
        assert_eq!(got[12], (OpKind::SetMirror as u8, 0, 0, 0));
        let got = write(&mut b, 0x8008, 0xFE);
        assert_eq!(b.rd(4, 0), 0);
        assert_eq!(got[12], (OpKind::SetMirror as u8, 0, 1, 0));
        // CHR low / high nibble writes, including the bus-bit swap.
        let got = write(&mut b, 0xA008, 0x0A);
        assert_eq!(b.rd(3, 0), 0x0A);
        assert_eq!(got[4], (OpKind::SetChr1 as u8, 0, 0, 0x0A));
        let got = write(&mut b, 0xA009, 0x03);
        assert_eq!(b.rd(3, 0), 0x5A);
        assert_eq!(got[4], (OpKind::SetChr1 as u8, 0, 0, 0x5A));
        // Alias: $A018 & 0xF00F == 0xA008 -> chr_reg[0] low.
        write(&mut b, 0xA018, 0x01);
        assert_eq!(b.rd(3, 0), 0x51);
        // $E003 -> chr_reg[7] high.
        write(&mut b, 0xE003, 0xFF);
        assert_eq!(b.rd(3, 7), 0xF0);
        // No-op address still Syncs.
        let before = b.rd(3, 0);
        let got = write(&mut b, 0x8004, 0x77);
        assert_eq!(got.len(), 13);
        assert_eq!(b.rd(3, 0), before);
        // No legacy Reset: empty plan, no state change.
        assert!(reset(&mut b).is_empty());
        assert_eq!(resync(&b).len(), 13);
    }

    #[test]
    fn bb_power_write_and_windows() {
        let mut b = board(619);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x6000, 3),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0xFFFF_FFFF),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F03_BB_WRITE, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!((b.rd(0, 0), b.rd(1, 0)), (0xFF, 0));
        // (A & 0x9000) == 0x8000 -> reg = chr = V.
        let got = write(&mut b, 0x8000, 0x05);
        assert_eq!((b.rd(0, 0), b.rd(1, 0)), (5, 5));
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 1));
        assert_eq!(got[2], (OpKind::SetChr8 as u8, 0, 0, 1));
        // $9000 writes only chr = V & 1; reg untouched.
        let got = write(&mut b, 0x9000, 0x02);
        assert_eq!((b.rd(0, 0), b.rd(1, 0)), (5, 0));
        assert_eq!(got[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        // $8001 still matches the 0x8000 class.
        write(&mut b, 0x8001, 0x02);
        assert_eq!((b.rd(0, 0), b.rd(1, 0)), (2, 2));
        // $A000 has bit15=1, bit12=0 -> matches.
        write(&mut b, 0xA000, 0x05);
        assert_eq!((b.rd(0, 0), b.rd(1, 0)), (5, 5));
        assert!(reset(&mut b).is_empty());
        assert_eq!(resync(&b).len(), 3);
    }

    #[test]
    fn bs5_power_write_and_reset_dip() {
        let mut b = board(620);
        let p = power(&mut b);
        assert_eq!(p.len(), 4 + 4 + 1 + 2);
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFF));
        assert_eq!(p[4], (OpKind::SetChr2 as u8, 0, 0, 0));
        assert_eq!(p[8], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(
            (b.rd(0, 0), b.rd(0, 1), b.rd(0, 2), b.rd(0, 3)),
            (0xFF, 0xFF, 0xFF, 0xFF)
        );
        assert_eq!((b.rd(1, 0), b.rd(1, 1), b.rd(1, 2), b.rd(1, 3)), (0, 0, 0, 0));
        // 0x8401 -> bank_sel 1, reg_chr[1] = A & 0x1F = 1 (V ignored).
        let got = write(&mut b, 0x8401, 0xAA);
        assert_eq!(b.rd(1, 1), 1);
        assert_eq!(got[5], (OpKind::SetChr2 as u8, 0, 0x800, 1));
        // 0xA000 with dip=0: gate bit4 = 0x10; 0xA000 has bit4 clear -> closed.
        write(&mut b, 0xA000, 0x00);
        assert_eq!(b.rd(0, 0), 0xFF);
        // 0xA010 bit4 set -> reg_prg[0] = A & 0x0F = 0.
        write(&mut b, 0xA010, 0x00);
        assert_eq!(b.rd(0, 0), 0);
        // 0xA414 -> bank_sel 1, gate bit4 set -> reg_prg[1] = 4.
        write(&mut b, 0xA414, 0x00);
        assert_eq!(b.rd(0, 1), 4);
        // 0xA802 -> bit4 clear -> closed.
        write(&mut b, 0xA802, 0x00);
        assert_eq!(b.rd(0, 2), 0xFF);
        // 0xAC1F -> bank_sel 3, bit4 set -> reg_prg[3] = 0x0F.
        write(&mut b, 0xAC1F, 0x00);
        assert_eq!(b.rd(0, 3), 0x0F);
        // reset: dip 0 -> 1; reg_prg all ~0; reg_chr untouched.
        let r = reset(&mut b);
        assert_eq!(r.len(), 9);
        assert_eq!(b.rd(0, 0), 0xFF);
        assert_eq!(b.rd(1, 1), 1);
        // dip=1 gate bit5 = 0x20: 0xA040 bit5 clear -> closed.
        write(&mut b, 0xA040, 0x00);
        assert_eq!(b.rd(0, 0), 0xFF);
        // 0xA030 bit5 set -> reg_prg[0] = 0.
        write(&mut b, 0xA030, 0x00);
        assert_eq!(b.rd(0, 0), 0);
        assert_eq!(resync(&b).len(), 9);
    }

    #[test]
    fn eh8813a_power_write_reset_and_resync() {
        let mut b = board(621);
        let p = power(&mut b);
        assert_eq!(p.len(), 5);
        assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(
            p[3],
            (
                OpKind::InstallRead as u8,
                HANDLER_P3_F03_EH8813A_READ,
                0x8000,
                0xFFFF
            )
        );
        assert_eq!(
            p[4],
            (
                OpKind::InstallWrite as u8,
                HANDLER_P3_F03_EH8813A_WRITE,
                0x8000,
                0xFFFF
            )
        );
        assert_eq!(b.latch16(), 0);

        // $8000 0x03: latch = 0, datalatch = 3 -> setchr8(3), prg32(0).
        let got = write(&mut b, 0x8000, 0x03);
        assert_eq!(b.rd(1, 0), 3);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 3),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        // $80C1 0x0F: latch = 0xC1 (0x100 clear, 0x80 set), prg = 1, 16K pair.
        let got = write(&mut b, 0x80C1, 0x0F);
        assert_eq!(b.latch16(), 0xC1);
        assert_eq!(b.rd(1, 0), 0x0F);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0x0F),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 1),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 1),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        // $8100 0x07: latch = 0x100 (bit 8 set); next write is locked.
        let got = write(&mut b, 0x8100, 0x07);
        assert_eq!(b.latch16(), 0x100);
        assert_eq!(b.rd(1, 0), 7);
        assert_eq!(got.len(), 3);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        // Locked write leaves latch and datalatch alone but still Syncs.
        let got = write(&mut b, 0x8000, 0x02);
        assert_eq!(b.latch16(), 0x100);
        assert_eq!(b.rd(1, 0), 7);
        assert_eq!(got.len(), 3);
        // reset: latch/data cleared, hw_mode increments, Sync.
        let r = reset(&mut b);
        assert_eq!(b.latch16(), 0);
        assert_eq!(b.rd(1, 0), 0);
        assert_eq!(b.rd(2, 0), 1);
        assert_eq!(r.len(), 3);
        let r2 = reset(&mut b);
        assert_eq!(b.rd(2, 0), 2);
        assert_eq!(r2.len(), 3);
        // hw_mode wraps at 0xF.
        b.wr(2, 0, 0x0F);
        reset(&mut b);
        assert_eq!(b.rd(2, 0), 0);
        assert_eq!(resync(&b).len(), 3);
    }

    #[test]
    fn gs2004_and_gs2013_reset_is_cell_only_without_sync() {
        // gs-2004 (622): setprg8r(1,$6000,0), setprg32($8000,reg), setchr8(0).
        let mut b = board(622);
        let p = power(&mut b);
        assert_eq!(p.len(), 6);
        assert_eq!(p[0], (OpKind::SetPrg8r as u8, 1, 0x6000, 0));
        assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0xFF));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[3], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF));
        assert_eq!(p[4], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(
            p[5],
            (
                OpKind::InstallWrite as u8,
                HANDLER_P3_F03_GS2004_WRITE,
                0x8000,
                0xFFFF
            )
        );
        let got = write(&mut b, 0x8000, 0x08);
        assert_eq!(b.rd(0, 0), 0x08);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x08));
        // Reset: reg = ~0, plan empty (legacy does not Sync).
        assert!(reset(&mut b).is_empty());
        assert_eq!(b.rd(0, 0), 0xFF);
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg8r as u8, 1, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0xFF),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );

        // gs-2013 (623): setprg8r(0,$6000,~0), setprg32r((reg&8)>>3,...).
        let mut b = board(623);
        let p = power(&mut b);
        assert_eq!(p[0], (OpKind::SetPrg8r as u8, 0, 0x6000, 0xFFFF_FFFF));
        assert_eq!(p[1], (OpKind::SetPrg32r as u8, 1, 0x8000, 0xFF));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        let got = write(&mut b, 0x8000, 0x07);
        assert_eq!(got[1], (OpKind::SetPrg32r as u8, 0, 0x8000, 0x07));
        assert_eq!(b.rd(0, 0), 7);
        let got = write(&mut b, 0x8000, 0x08);
        assert_eq!(got[1], (OpKind::SetPrg32r as u8, 1, 0x8000, 0x08));
        assert!(reset(&mut b).is_empty());
        assert_eq!(b.rd(0, 0), 0xFF);
        assert_eq!(resync(&b).len(), 3);
        assert_eq!(resync(&b)[1], (OpKind::SetPrg32r as u8, 1, 0x8000, 0xFF));
    }

    #[test]
    fn hp898f_power_write_and_reset() {
        let mut b = board(624);
        let p = power(&mut b);
        assert_eq!(p.len(), 6);
        assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0));
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(p[4], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(
            p[5],
            (
                OpKind::InstallWrite as u8,
                HANDLER_P3_F03_HP898F_WRITE,
                0x6000,
                0xFFFF
            )
        );
        // 0x6000 0x12 -> reg0 = 0x12; chr = 1 & !2 = 1.
        let got = write(&mut b, 0x6000, 0x12);
        assert_eq!(b.rd(0, 0), 0x12);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 1),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        // 0x6004 0xF8 -> reg1 = 0xF8; prg = 7, dec = 4 -> $8000=3, $C000=7,
        // mirror = 1.
        let got = write(&mut b, 0x6004, 0xF8);
        assert_eq!(b.rd(0, 1), 0xF8);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 1),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 3),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        // $8000/$A000/$C000 do not satisfy (A & 0x6000) == 0x6000 -> no plan.
        let snap = (b.rd(0, 0), b.rd(0, 1));
        assert!(write(&mut b, 0x8000, 0x77).is_empty());
        assert!(write(&mut b, 0xA000, 0x77).is_empty());
        assert!(write(&mut b, 0xC000, 0x77).is_empty());
        assert_eq!((b.rd(0, 0), b.rd(0, 1)), snap);
        // 0xE000 -> reg0 = 0x55 (bit 2 clear); 0x7FFF -> (A&4)>>2 == 1.
        write(&mut b, 0xE000, 0x55);
        write(&mut b, 0x7FFF, 0x12);
        assert_eq!((b.rd(0, 0), b.rd(0, 1)), (0x55, 0x12));
        // Reset clears both registers and Syncs.
        let r = reset(&mut b);
        assert_eq!((b.rd(0, 0), b.rd(0, 1)), (0, 0));
        assert_eq!(r.len(), 4);
        assert_eq!(resync(&b), r);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(617);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let b = F03::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = b.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &617u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        let mut short = [0xAAu8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
