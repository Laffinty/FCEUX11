//! Mapper family F15 (33 / 48 / 91 / 116 + UNIF SL12) on the Rust backend
//! (P3 batch 1).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md.
//!
//! Four iNES boards live here, each a line-by-line port of its legacy body:
//!
//! * 33 / 48 (src/boards/33.cpp): one shared M33Write plus M48Write; the
//!   static is48 decides the $8000/$E000 mirror split and the write window
//!   split, and 48 alone installs the HBlank hook (M48IRQ: int16 count up to
//!   0x100).  Legacy statics are never cleared by Power; a fresh Rust context
//!   starts zeroed (within-load behaviour is identical, and the probe drives
//!   each board in its own process).
//! * 91 (src/boards/91.cpp): M91Write0/1 on $6000-$6FFF / $7000-$7FFF and
//!   the HBlank hook M91IRQHook (uint8 count saturates at 8).
//! * 116 / UNIF SL12 (src/boards/116.cpp): mode multiplexer VRC2 (mode&3==0)
//!   / MMC3 (==1) / MMC1 (2,3); $4100-$7FFF mode write, $8000-$FFFF board
//!   write, HBlank hook UNLSL12HBIRQ; power initialises every register.
//!
//! Savestate chunks mirror legacy StateRegs exactly in registration order,
//! lengths and bytes:
//! * 33/48: PREG(8), MIRR(1), IRQA(1), IRQC(2 int16 LE), IRQL(2 int16 LE);
//! * 91:    CREG(4), PREG(2), IRQA(1), IRQC(1);
//! * 116:   MODE(1), VRCC(8), VRCP(2), VRCM(1), M3RG(10), M3CT(1), M3MR(1),
//!          IRQR(1), IRQC(1), IRQL(1), IRQA(1), M1RG(4), M1BF(1), M1MR(1).
//!
//! Legacy parity notes:
//! * 33/48/91 Power does not reset the registers (the legacy file statics
//!   survive Power), so power_into only emits the mapping and handler plan;
//!   116 Power initialises every register as UNLSL12Power does.
//! * MMC1 shift writes keep the legacy fallthrough semantics
//!   (case 0: SyncMIR+SyncCHR+SyncPRG; case 2: SyncCHR+SyncPRG; case 1/3:
//!   SyncPRG only), and the V bit 0x80 reset branch only calls SyncPRG.
//! * 91 Sync never touches the mirror, so no SetMirror op is emitted.

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F15_M33_WRITE, HANDLER_F15_M48_WRITE,
    HANDLER_F15_M91_WRITE0, HANDLER_F15_M91_WRITE1, HANDLER_F15_SL12_MODE_WRITE,
    HANDLER_F15_SL12_WRITE,
};
use crate::state_cells::StateCells;

pub const BOARD_M33: u32 = 33;
pub const BOARD_M48: u32 = 48;
pub const BOARD_M91: u32 = 91;
pub const BOARD_M116: u32 = 116;

/// The legacy StrategyA / Mmc3BaseCart 16-byte cart-state body length.
pub const STATE_LEN: usize = 16;

/// FCEU_IQEXT (cart-ext IRQ line).
const IRQ_EXT: u8 = 1;

/// MirrorMode values (cart_class.h).
const MI_H: u32 = 0;
const MI_V: u32 = 1;
const MI_0: u32 = 2;
const MI_1: u32 = 3;

/// Whether the ABI spec's board belongs to the F15 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M33 | BOARD_M48 | BOARD_M91 | BOARD_M116)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer comes from a StateCells buffer owned by the same
    // F15 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay inside the cell they own.
    unsafe { p.add(i) }
}

#[inline]
fn rd_i16(p: *mut u8) -> i16 {
    let b = unsafe { core::slice::from_raw_parts(p, 2) };
    i16::from_le_bytes([b[0], b[1]])
}

#[inline]
fn wr_i16(p: *mut u8, v: i16) {
    let b = v.to_le_bytes();
    unsafe {
        *p = b[0];
        *p.add(1) = b[1];
    }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

// ---------------------------------------------------------------------------
// Boards 33 / 48 (src/boards/33.cpp)
// ---------------------------------------------------------------------------

struct M33State {
    is48: bool,
    cells: StateCells,
    regs: *mut u8,
    mirr: *mut u8,
    irqa: *mut u8,
    irqc: *mut u8,
    irql: *mut u8,
}

impl M33State {
    fn new(is48: bool) -> Result<Self, MapperError> {
        let mut cells = StateCells::new();
        // Legacy StateRegs order/lengths: PREG(8), MIRR(1), IRQA(1), IRQC(2),
        // IRQL(2) (IRQCount / IRQLatch are int16).
        let regs = add_cell(&mut cells, b"PREG\0", 8)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 2)?;
        let irql = add_cell(&mut cells, b"IRQL\0", 2)?;
        Ok(Self {
            is48,
            cells,
            regs,
            mirr,
            irqa,
            irqc,
            irql,
        })
    }

    fn cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    fn reg(&self, i: usize) -> u8 {
        rd(off(self.regs, i & 7))
    }

    fn set_reg(&self, i: usize, v: u8) {
        wr(off(self.regs, i & 7), v);
    }

    fn mirr(&self) -> u8 {
        rd(self.mirr)
    }

    fn set_mirr(&self, v: u8) {
        wr(self.mirr, v);
    }

    fn irqa(&self) -> u8 {
        rd(self.irqa)
    }

    fn set_irqa(&self, v: u8) {
        wr(self.irqa, v);
    }

    fn irqc(&self) -> i16 {
        rd_i16(self.irqc)
    }

    fn set_irqc(&self, v: i16) {
        wr_i16(self.irqc, v);
    }

    fn irql(&self) -> i16 {
        rd_i16(self.irql)
    }

    fn set_irql(&self, v: i16) {
        wr_i16(self.irql, v);
    }

    /// Legacy Sync(): mirror + PRG8 x4 + CHR2 x2 + CHR1 x4.
    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetMirror, 0, self.mirr() as u32, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.reg(0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.reg(1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0000, self.reg(2) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, self.reg(3) as u32)?;
        emit(plan, OpKind::SetChr1, 0, 0x1000, self.reg(4) as u32)?;
        emit(plan, OpKind::SetChr1, 0, 0x1400, self.reg(5) as u32)?;
        emit(plan, OpKind::SetChr1, 0, 0x1800, self.reg(6) as u32)?;
        emit(plan, OpKind::SetChr1, 0, 0x1C00, self.reg(7) as u32)?;
        Ok(())
    }

    fn m33_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xF003 {
            0x8000 => {
                self.set_reg(0, val & 0x3F);
                if !self.is48 {
                    self.set_mirr(((val >> 6) & 1) ^ 1);
                }
                self.sync(plan)?;
            }
            0x8001 => {
                self.set_reg(1, val & 0x3F);
                self.sync(plan)?;
            }
            0x8002 => {
                self.set_reg(2, val);
                self.sync(plan)?;
            }
            0x8003 => {
                self.set_reg(3, val);
                self.sync(plan)?;
            }
            0xA000 => {
                self.set_reg(4, val);
                self.sync(plan)?;
            }
            0xA001 => {
                self.set_reg(5, val);
                self.sync(plan)?;
            }
            0xA002 => {
                self.set_reg(6, val);
                self.sync(plan)?;
            }
            0xA003 => {
                self.set_reg(7, val);
                self.sync(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn m48_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xF003 {
            0xC000 => self.set_irql(val as i16),
            0xC001 => self.set_irqc(self.irql()),
            0xC002 => self.set_irqa(1),
            0xC003 => {
                self.set_irqa(0);
                emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
            }
            0xE000 => {
                self.set_mirr(((val >> 6) & 1) ^ 1);
                self.sync(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        if self.is48 {
            emit(plan, OpKind::InstallWrite, HANDLER_F15_M33_WRITE, 0x8000, 0xBFFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_F15_M48_WRITE, 0xC000, 0xFFFF)?;
        } else {
            emit(plan, OpKind::InstallWrite, HANDLER_F15_M33_WRITE, 0x8000, 0xFFFF)?;
        }
        Ok(())
    }

    fn write_into(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        if self.is48 && addr >= 0xC000 {
            self.m48_write(addr, val, plan)?;
        } else {
            self.m33_write(addr, val, plan)?;
        }
        Ok(())
    }

    fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)
    }

    fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_HBLANK => {
                // Only mapper 48 installs the HBlank hook (M48IRQ); mapper 33
                // keeps an empty plan if the event is fired anyway.
                if self.is48 && self.irqa() != 0 {
                    let c = self.irqc().wrapping_add(1);
                    self.set_irqc(c);
                    if c == 0x100 {
                        emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                        self.set_irqa(0);
                    }
                }
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }
}

// ---------------------------------------------------------------------------
// Board 91 (src/boards/91.cpp)
// ---------------------------------------------------------------------------

struct M91State {
    cells: StateCells,
    cregs: *mut u8,
    pregs: *mut u8,
    irqa: *mut u8,
    irqc: *mut u8,
}

impl M91State {
    fn new() -> Result<Self, MapperError> {
        let mut cells = StateCells::new();
        // Legacy StateRegs order/lengths: CREG(4), PREG(2), IRQA(1), IRQC(1).
        let cregs = add_cell(&mut cells, b"CREG\0", 4)?;
        let pregs = add_cell(&mut cells, b"PREG\0", 2)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        Ok(Self {
            cells,
            cregs,
            pregs,
            irqa,
            irqc,
        })
    }

    fn cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    fn creg(&self, i: usize) -> u8 {
        rd(off(self.cregs, i & 3))
    }

    fn preg(&self, i: usize) -> u8 {
        rd(off(self.pregs, i & 1))
    }

    fn irqa(&self) -> u8 {
        rd(self.irqa)
    }

    fn irqc(&self) -> u8 {
        rd(self.irqc)
    }

    /// Legacy Sync(): PRG8 x4 + CHR2 x4 (no mirror).
    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.preg(0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.preg(1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0000, self.creg(0) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, self.creg(1) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x1000, self.creg(2) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x1800, self.creg(3) as u32)?;
        Ok(())
    }

    fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F15_M91_WRITE0, 0x6000, 0x6FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F15_M91_WRITE1, 0x7000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        Ok(())
    }

    fn write_into(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        if (0x6000..=0x6FFF).contains(&addr) {
            wr(off(self.cregs, (addr & 3) as usize), val);
            self.sync(plan)?;
        } else if (0x7000..=0x7FFF).contains(&addr) {
            match addr & 3 {
                0 | 1 => {
                    wr(off(self.pregs, (addr & 1) as usize), val);
                    self.sync(plan)?;
                }
                2 => {
                    wr(self.irqa, 0);
                    wr(self.irqc, 0);
                    emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                }
                3 => {
                    wr(self.irqa, 1);
                    emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)
    }

    fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_HBLANK => {
                if self.irqc() < 8 && self.irqa() != 0 {
                    let c = self.irqc() + 1;
                    wr(self.irqc, c);
                    if c >= 8 {
                        emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                    }
                }
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }
}

// ---------------------------------------------------------------------------
// Board 116 / UNIF SL12 (src/boards/116.cpp)
// ---------------------------------------------------------------------------

struct M116State {
    cells: StateCells,
    mode: *mut u8,
    vrcc: *mut u8,
    vrcp: *mut u8,
    vrcm: *mut u8,
    m3rg: *mut u8,
    m3ct: *mut u8,
    m3mr: *mut u8,
    irqr: *mut u8,
    irqc: *mut u8,
    irql: *mut u8,
    irqa: *mut u8,
    m1rg: *mut u8,
    m1bf: *mut u8,
    m1mr: *mut u8,
}

impl M116State {
    fn new() -> Result<Self, MapperError> {
        let mut cells = StateCells::new();
        // Legacy StateRegs order/lengths (116.cpp).
        let mode = add_cell(&mut cells, b"MODE\0", 1)?;
        let vrcc = add_cell(&mut cells, b"VRCC\0", 8)?;
        let vrcp = add_cell(&mut cells, b"VRCP\0", 2)?;
        let vrcm = add_cell(&mut cells, b"VRCM\0", 1)?;
        let m3rg = add_cell(&mut cells, b"M3RG\0", 10)?;
        let m3ct = add_cell(&mut cells, b"M3CT\0", 1)?;
        let m3mr = add_cell(&mut cells, b"M3MR\0", 1)?;
        let irqr = add_cell(&mut cells, b"IRQR\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        let irql = add_cell(&mut cells, b"IRQL\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let m1rg = add_cell(&mut cells, b"M1RG\0", 4)?;
        let m1bf = add_cell(&mut cells, b"M1BF\0", 1)?;
        let m1mr = add_cell(&mut cells, b"M1MR\0", 1)?;
        Ok(Self {
            cells,
            mode,
            vrcc,
            vrcp,
            vrcm,
            m3rg,
            m3ct,
            m3mr,
            irqr,
            irqc,
            irql,
            irqa,
            m1rg,
            m1bf,
            m1mr,
        })
    }

    fn cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    fn mode(&self) -> u8 {
        rd(self.mode)
    }

    fn vrcc(&self, i: usize) -> u8 {
        rd(off(self.vrcc, i & 7))
    }

    fn set_vrcc(&self, i: usize, v: u8) {
        wr(off(self.vrcc, i & 7), v);
    }

    fn vrcp(&self, i: usize) -> u8 {
        rd(off(self.vrcp, i & 1))
    }

    fn set_vrcp(&self, i: usize, v: u8) {
        wr(off(self.vrcp, i & 1), v);
    }

    fn vrcm(&self) -> u8 {
        rd(self.vrcm)
    }

    fn set_vrcm(&self, v: u8) {
        wr(self.vrcm, v);
    }

    fn m3rg(&self, i: usize) -> u8 {
        rd(off(self.m3rg, i % 10))
    }

    fn set_m3rg(&self, i: usize, v: u8) {
        wr(off(self.m3rg, i % 10), v);
    }

    fn m3ct(&self) -> u8 {
        rd(self.m3ct)
    }

    fn set_m3ct(&self, v: u8) {
        wr(self.m3ct, v);
    }

    fn m3mr(&self) -> u8 {
        rd(self.m3mr)
    }

    fn set_m3mr(&self, v: u8) {
        wr(self.m3mr, v);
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

    fn m1rg(&self, i: usize) -> u8 {
        rd(off(self.m1rg, i & 3))
    }

    fn set_m1rg(&self, i: usize, v: u8) {
        wr(off(self.m1rg, i & 3), v);
    }

    fn m1bf(&self) -> u8 {
        rd(self.m1bf)
    }

    fn set_m1bf(&self, v: u8) {
        wr(self.m1bf, v);
    }

    fn m1mr(&self) -> u8 {
        rd(self.m1mr)
    }

    fn set_m1mr(&self, v: u8) {
        wr(self.m1mr, v);
    }

    /// Legacy SyncPRG().
    fn sync_prg(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.mode() & 3 {
            0 => {
                emit(plan, OpKind::SetPrg8, 0, 0x8000, self.vrcp(0) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, self.vrcp(1) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
            }
            1 => {
                let swap = ((self.m3ct() >> 5) & 2) as usize;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, self.m3rg(6 + swap) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, self.m3rg(7) as u32)?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xC000,
                    self.m3rg(6 + (swap ^ 2)) as u32,
                )?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, self.m3rg(9) as u32)?;
            }
            2 | 3 => {
                let bank = (self.m1rg(3) & 0x0F) as u32;
                let ctrl = self.m1rg(0);
                if ctrl & 8 != 0 {
                    if ctrl & 4 != 0 {
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                        emit(plan, OpKind::SetPrg16, 0, 0xC000, 0x0F)?;
                    } else {
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
                        emit(plan, OpKind::SetPrg16, 0, 0xC000, bank)?;
                    }
                } else {
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy SyncCHR().
    fn sync_chr(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let base = ((self.mode() & 4) as u32) << 6;
        match self.mode() & 3 {
            0 => {
                for i in 0..8usize {
                    emit(
                        plan,
                        OpKind::SetChr1,
                        0,
                        (i as u32) << 10,
                        base | self.vrcc(i) as u32,
                    )?;
                }
            }
            1 => {
                let swap = ((self.m3ct() & 0x80) as u32) << 5;
                let r0 = self.m3rg(0) as u32;
                let r1 = self.m3rg(1) as u32;
                emit(plan, OpKind::SetChr1, 0, 0x0000 ^ swap, base | (r0 & 0xFE))?;
                emit(plan, OpKind::SetChr1, 0, 0x0400 ^ swap, base | (r0 | 1))?;
                emit(plan, OpKind::SetChr1, 0, 0x0800 ^ swap, base | (r1 & 0xFE))?;
                emit(plan, OpKind::SetChr1, 0, 0x0C00 ^ swap, base | (r1 | 1))?;
                emit(
                    plan,
                    OpKind::SetChr1,
                    0,
                    0x1000 ^ swap,
                    base | self.m3rg(2) as u32,
                )?;
                emit(
                    plan,
                    OpKind::SetChr1,
                    0,
                    0x1400 ^ swap,
                    base | self.m3rg(3) as u32,
                )?;
                emit(
                    plan,
                    OpKind::SetChr1,
                    0,
                    0x1800 ^ swap,
                    base | self.m3rg(4) as u32,
                )?;
                emit(
                    plan,
                    OpKind::SetChr1,
                    0,
                    0x1C00 ^ swap,
                    base | self.m3rg(5) as u32,
                )?;
            }
            2 | 3 => {
                if self.m1rg(0) & 0x10 != 0 {
                    emit(plan, OpKind::SetChr4, 0, 0x0000, self.m1rg(1) as u32)?;
                    emit(plan, OpKind::SetChr4, 0, 0x1000, self.m1rg(2) as u32)?;
                } else {
                    emit(plan, OpKind::SetChr8, 0, 0, (self.m1rg(1) >> 1) as u32)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy SyncMIR().
    fn sync_mir(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.mode() & 3 {
            0 => emit(
                plan,
                OpKind::SetMirror,
                0,
                ((self.vrcm() & 1) ^ 1) as u32,
                0,
            )?,
            1 => emit(
                plan,
                OpKind::SetMirror,
                0,
                ((self.m3mr() & 1) ^ 1) as u32,
                0,
            )?,
            2 | 3 => {
                let m = match self.m1rg(0) & 3 {
                    0 => MI_0,
                    1 => MI_1,
                    2 => MI_V,
                    _ => MI_H,
                };
                emit(plan, OpKind::SetMirror, 0, m, 0)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy Sync() = SyncPRG + SyncCHR + SyncMIR.
    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        self.sync_prg(plan)?;
        self.sync_chr(plan)?;
        self.sync_mir(plan)
    }

    fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        // Legacy UNLSL12Power initial values.
        wr(self.mode, 0);
        for i in 0..4 {
            self.set_vrcc(i, 0xFF);
        }
        self.set_vrcc(4, 4);
        self.set_vrcc(5, 5);
        self.set_vrcc(6, 6);
        self.set_vrcc(7, 7);
        self.set_vrcp(0, 0);
        self.set_vrcp(1, 1);
        self.set_vrcm(0);
        let m3 = [0u8, 2, 4, 5, 6, 7, 0xFC, 0xFD, 0xFE, 0xFF];
        for (i, v) in m3.iter().enumerate() {
            self.set_m3rg(i, *v);
        }
        self.set_m3ct(0);
        self.set_m3mr(0);
        self.set_irqc(0);
        self.set_irql(0);
        self.set_irqa(0);
        self.set_irqr(0);
        let m1 = [0x0Cu8, 0, 0, 0];
        for (i, v) in m1.iter().enumerate() {
            self.set_m1rg(i, *v);
        }
        self.set_m1bf(0);
        self.set_m1mr(0);
        self.sync(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_F15_SL12_MODE_WRITE,
            0x4100,
            0x7FFF,
        )?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_F15_SL12_WRITE,
            0x8000,
            0xFFFF,
        )?;
        Ok(())
    }

    fn mode_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 0x4100) == 0x4100 {
            wr(self.mode, val);
            if addr & 1 != 0 {
                // SOMARI W/P pads: reset the MMC1 registers.
                self.set_m1rg(0, 0x0C);
                self.set_m1rg(3, 0);
                self.set_m1bf(0);
                self.set_m1mr(0);
            }
            self.sync(plan)?;
        }
        Ok(())
    }

    fn write_high(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match self.mode() & 3 {
            0 => {
                if addr >= 0xB000 && addr <= 0xE003 {
                    // VRC2 CHR nibble assembly.
                    let ind = ((((addr & 2) | (addr >> 10)) >> 1) + 2) & 7;
                    let sar = (addr & 1) << 2;
                    let old = self.vrcc(ind as usize) as u32;
                    let mask = 0xF0u32 >> sar;
                    let merged = (old & mask) | (((val & 0x0F) as u32) << sar);
                    self.set_vrcc(ind as usize, merged as u8);
                    self.sync_chr(plan)?;
                } else {
                    match addr & 0xF000 {
                        0x8000 => {
                            self.set_vrcp(0, val);
                            self.sync_prg(plan)?;
                        }
                        0xA000 => {
                            self.set_vrcp(1, val);
                            self.sync_prg(plan)?;
                        }
                        0x9000 => {
                            self.set_vrcm(val);
                            self.sync_mir(plan)?;
                        }
                        _ => {}
                    }
                }
            }
            1 => match addr & 0xE001 {
                0x8000 => {
                    let old = self.m3ct();
                    self.set_m3ct(val);
                    if (old & 0x40) != (val & 0x40) {
                        self.sync_prg(plan)?;
                    }
                    if (old & 0x80) != (val & 0x80) {
                        self.sync_chr(plan)?;
                    }
                }
                0x8001 => {
                    let idx = (self.m3ct() & 7) as usize;
                    self.set_m3rg(idx, val);
                    if self.m3ct() & 7 < 6 {
                        self.sync_chr(plan)?;
                    } else {
                        self.sync_prg(plan)?;
                    }
                }
                0xA000 => {
                    self.set_m3mr(val);
                    self.sync_mir(plan)?;
                }
                0xC000 => self.set_irql(val),
                0xC001 => self.set_irqr(1),
                0xE000 => {
                    emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                    self.set_irqa(0);
                }
                0xE001 => self.set_irqa(1),
                _ => {}
            },
            2 | 3 => {
                if val & 0x80 != 0 {
                    self.set_m1rg(0, self.m1rg(0) | 0x0C);
                    self.set_m1bf(0);
                    self.set_m1mr(0);
                    self.sync_prg(plan)?;
                } else {
                    let n = ((addr >> 13) - 4) as usize;
                    let shift = self.m1mr();
                    let bit = if shift < 8 {
                        (val & 1) << shift
                    } else {
                        0
                    };
                    let buf = self.m1bf() | bit;
                    self.set_m1bf(buf);
                    let next = shift.wrapping_add(1);
                    self.set_m1mr(next);
                    if next == 5 {
                        self.set_m1rg(n, buf);
                        self.set_m1bf(0);
                        self.set_m1mr(0);
                        // Legacy fallthrough:
                        // case 0: SyncMIR(); case 2: SyncCHR(); case 3/1: SyncPRG();
                        match n {
                            0 => {
                                self.sync_mir(plan)?;
                                self.sync_chr(plan)?;
                                self.sync_prg(plan)?;
                            }
                            2 => {
                                self.sync_chr(plan)?;
                                self.sync_prg(plan)?;
                            }
                            3 | 1 => self.sync_prg(plan)?,
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn write_into(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        if (0x4100..=0x7FFF).contains(&addr) {
            self.mode_write(addr, val, plan)?;
        } else if addr >= 0x8000 {
            self.write_high(addr, val, plan)?;
        }
        Ok(())
    }

    fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)
    }

    fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_HBLANK => {
                if (self.mode() & 3) == 1 {
                    let count = self.irqc();
                    if count == 0 || self.irqr() != 0 {
                        let l = self.irql();
                        self.set_irqc(l);
                        self.set_irqr(0);
                    } else {
                        self.set_irqc(count.wrapping_sub(1));
                    }
                    if self.irqc() == 0 && self.irqa() != 0 {
                        emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                    }
                }
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }
}

// ---------------------------------------------------------------------------
// Family envelope
// ---------------------------------------------------------------------------

enum Kind {
    M33(M33State),
    M91(M91State),
    M116(M116State),
}

/// Mapper family F15 state machine.
pub struct F15 {
    spec: MapperSpec,
    kind: Kind,
}

impl F15 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = match spec.board {
            BOARD_M33 => Kind::M33(M33State::new(false)?),
            BOARD_M48 => Kind::M33(M33State::new(true)?),
            BOARD_M91 => Kind::M91(M91State::new()?),
            BOARD_M116 => Kind::M116(M116State::new()?),
            _ => return Err(MapperError::BadSpec),
        };
        Ok(Self { spec, kind })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        match &mut self.kind {
            Kind::M33(s) => s.cells_mut(),
            Kind::M91(s) => s.cells_mut(),
            Kind::M116(s) => s.cells_mut(),
        }
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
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

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        match &mut self.kind {
            Kind::M33(s) => s.power_into(plan),
            Kind::M91(s) => s.power_into(plan),
            Kind::M116(s) => s.power_into(plan),
        }
    }

    pub fn write_into(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match &mut self.kind {
            Kind::M33(s) => s.write_into(addr, val, plan),
            Kind::M91(s) => s.write_into(addr, val, plan),
            Kind::M116(s) => s.write_into(addr, val, plan),
        }
    }

    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match &self.kind {
            Kind::M33(s) => s.resync_into(plan),
            Kind::M91(s) => s.resync_into(plan),
            Kind::M116(s) => s.resync_into(plan),
        }
    }

    pub fn event_into(
        &mut self,
        kind: u32,
        _a: u32,
        _b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        match &mut self.kind {
            Kind::M33(s) => s.event_into(kind, plan),
            Kind::M91(s) => s.event_into(kind, plan),
            Kind::M116(s) => s.event_into(kind, plan),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::MapperError;
    use crate::events::EVENT_PPU_CHR_READ;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 16,
            chr_banks_8k: 0,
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

    fn board(board: u32) -> F15 {
        F15::new(spec(board)).unwrap()
    }

    fn cell_table(b: &mut F15) -> Vec<(String, Vec<u8>)> {
        let cells = b.state_cells_mut();
        let ffi = cells.build_ffi();
        ffi.iter()
            .map(|c| {
                let tag = unsafe { std::ffi::CStr::from_ptr(c.tag) }
                    .to_string_lossy()
                    .into_owned();
                let bytes =
                    unsafe { core::slice::from_raw_parts(c.ptr, c.len as usize) }.to_vec();
                (tag, bytes)
            })
            .collect()
    }

    fn power(b: &mut F15) -> Plan {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        plan
    }

    fn write(b: &mut F15, addr: u32, val: u8) -> Plan {
        let mut plan = Plan::new();
        b.write_into(addr, val, &mut plan).unwrap();
        plan
    }

    fn event(b: &mut F15, kind: u32) -> Plan {
        let mut plan = Plan::new();
        b.event_into(kind, 0, 0, &mut plan).unwrap();
        plan
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        (0..plan.len as usize)
            .map(|i| {
                let o = plan.ops[i];
                (o.kind, o.aux, o.a, o.b)
            })
            .collect()
    }

    fn op(kind: OpKind, aux: u8, a: u32, b: u32) -> (u8, u8, u32, u32) {
        (kind as u8, aux, a, b)
    }

    #[test]
    fn owns_board_covers_the_family_and_rejects_others() {
        for b in [33u32, 48, 91, 116] {
            assert!(owns_board(b));
            assert!(F15::new(spec(b)).is_ok());
        }
        for b in [0u32, 24, 34, 90, 117, 209, 260, 999] {
            assert!(!owns_board(b));
            assert_eq!(F15::new(spec(b)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn cells_order_and_lengths_match_legacy_state_regs() {
        let mut b33 = board(33);
        let c = cell_table(&mut b33);
        assert_eq!(
            c.iter().map(|(t, v)| (t.as_str(), v.len())).collect::<Vec<_>>(),
            vec![("PREG", 8), ("MIRR", 1), ("IRQA", 1), ("IRQC", 2), ("IRQL", 2)]
        );
        let mut b48 = board(48);
        let c = cell_table(&mut b48);
        assert_eq!(c.len(), 5);
        assert_eq!(c[0].0, "PREG");
        assert_eq!(c[3].1.len(), 2);
        assert_eq!(c[4].1.len(), 2);
        let mut b91 = board(91);
        let c = cell_table(&mut b91);
        assert_eq!(
            c.iter().map(|(t, v)| (t.as_str(), v.len())).collect::<Vec<_>>(),
            vec![("CREG", 4), ("PREG", 2), ("IRQA", 1), ("IRQC", 1)]
        );
        let mut b116 = board(116);
        let c = cell_table(&mut b116);
        assert_eq!(
            c.iter().map(|(t, v)| (t.as_str(), v.len())).collect::<Vec<_>>(),
            vec![
                ("MODE", 1), ("VRCC", 8), ("VRCP", 2), ("VRCM", 1), ("M3RG", 10),
                ("M3CT", 1), ("M3MR", 1), ("IRQR", 1), ("IRQC", 1), ("IRQL", 1),
                ("IRQA", 1), ("M1RG", 4), ("M1BF", 1), ("M1MR", 1),
            ]
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        for b in [33u32, 48, 91, 116] {
            let mut s = spec(b);
            s.mapper_number = b;
            s.mirror = 1;
            s.wram_size_hdr = 8192;
            s.bat_wram_hdr = 1024;
            let f = F15::new(s).unwrap();
            let mut dst = [0u8; 16];
            assert_eq!(f.snapshot_into(&mut dst).unwrap(), 16);
            assert_eq!(&dst[0..4], &b.to_le_bytes());
            assert_eq!(&dst[4..8], &1u32.to_le_bytes());
            assert_eq!(&dst[8..12], &8192u32.to_le_bytes());
            assert_eq!(&dst[12..16], &1024u32.to_le_bytes());
            let mut small = [0u8; 15];
            assert_eq!(f.snapshot_into(&mut small).err(), Some(MapperError::BadState));
        }
    }

    #[test]
    fn m33_power_plan_installs_its_windows_and_syncs() {
        let mut b = board(33);
        let p = power(&mut b);
        let o = ops(&p);
        assert_eq!(o.len(), 13);
        assert_eq!(o[0], op(OpKind::SetMirror, 0, 0, 0));
        assert_eq!(o[1], op(OpKind::SetPrg8, 0, 0x8000, 0));
        assert_eq!(o[2], op(OpKind::SetPrg8, 0, 0xA000, 0));
        assert_eq!(o[3], op(OpKind::SetPrg8, 0, 0xC000, !1u32));
        assert_eq!(o[4], op(OpKind::SetPrg8, 0, 0xE000, !0u32));
        assert_eq!(o[5], op(OpKind::SetChr2, 0, 0x0000, 0));
        assert_eq!(o[6], op(OpKind::SetChr2, 0, 0x0800, 0));
        for i in 0..4 {
            assert_eq!(o[7 + i], op(OpKind::SetChr1, 0, 0x1000 + 0x400 * i as u32, 0));
        }
        assert_eq!(o[11], op(OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(o[12], op(OpKind::InstallWrite, HANDLER_F15_M33_WRITE, 0x8000, 0xFFFF));
    }

    #[test]
    fn m33_write_masks_aliases_and_updates_mirror() {
        let mut b = board(33);
        power(&mut b);
        let p = write(&mut b, 0x8000, 0x2A);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 1, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0x8000, 0x2A));
        let p = write(&mut b, 0x8000, 0x7F);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 0, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0x8000, 0x3F));
        let p = write(&mut b, 0x8001, 0xC5);
        assert_eq!(ops(&p)[2], op(OpKind::SetPrg8, 0, 0xA000, 0x05));
        let p = write(&mut b, 0x8002, 0x11);
        assert_eq!(ops(&p)[5], op(OpKind::SetChr2, 0, 0x0000, 0x11));
        let p = write(&mut b, 0x8003, 0x12);
        assert_eq!(ops(&p)[6], op(OpKind::SetChr2, 0, 0x0800, 0x12));
        for (i, addr) in [0xA000u32, 0xA001, 0xA002, 0xA003].iter().enumerate() {
            let p = write(&mut b, *addr, 0x20 + i as u8);
            assert_eq!(ops(&p)[7 + i], op(OpKind::SetChr1, 0, 0x1000 + 0x400 * i as u32, 0x20 + i as u32));
        }
        let p = write(&mut b, 0x8FFF, 0x3D);
        assert_eq!(ops(&p)[6], op(OpKind::SetChr2, 0, 0x0800, 0x3D));
        let p = write(&mut b, 0x8FF0, 0x0B);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 1, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0x8000, 0x0B));
        let p = write(&mut b, 0xAFF1, 0x2E);
        assert_eq!(ops(&p)[8], op(OpKind::SetChr1, 0, 0x1400, 0x2E));
        assert!(ops(&write(&mut b, 0x9000, 0x55)).is_empty());
        assert!(ops(&write(&mut b, 0xC002, 0x66)).is_empty());
        let cells = cell_table(&mut b);
        assert_eq!(cells[0].1, vec![0x0B, 0x05, 0x11, 0x3D, 0x20, 0x2E, 0x22, 0x23]);
        assert_eq!(cells[1].1, vec![1]);
    }

    #[test]
    fn m48_power_plan_splits_windows_and_mirror_ignores_8000() {
        let mut b = board(48);
        let p = power(&mut b);
        let o = ops(&p);
        assert_eq!(o.len(), 14);
        assert_eq!(o[11], op(OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(o[12], op(OpKind::InstallWrite, HANDLER_F15_M33_WRITE, 0x8000, 0xBFFF));
        assert_eq!(o[13], op(OpKind::InstallWrite, HANDLER_F15_M48_WRITE, 0xC000, 0xFFFF));
        let p = write(&mut b, 0x8000, 0x2A);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 0, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0x8000, 0x2A));
        let p = write(&mut b, 0xE000, 0x2A);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 1, 0));
        let p = write(&mut b, 0xEFF0, 0x7F);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 0, 0));
        assert!(ops(&write(&mut b, 0xBFF3, 0x44)).is_empty());
    }

    #[test]
    fn m48_irq_counter_triggers_at_0x100_and_clears_irqa() {
        let mut b = board(48);
        power(&mut b);
        write(&mut b, 0xC000, 0xFE);
        write(&mut b, 0xC001, 0x00);
        write(&mut b, 0xC002, 0x00);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        let c = cell_table(&mut b);
        assert_eq!(c[3].1, vec![0x00, 0x01]);
        assert_eq!(c[2].1, vec![0]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[3].1, vec![0x00, 0x01]);
        let p = write(&mut b, 0xC003, 0x00);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        write(&mut b, 0xC000, 0xFF);
        write(&mut b, 0xC001, 0x00);
        write(&mut b, 0xC002, 0x00);
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        write(&mut b, 0xC010, 0x05);
        write(&mut b, 0xC401, 0x00);
        write(&mut b, 0xC402, 0x00);
        let c = cell_table(&mut b);
        assert_eq!(c[4].1, vec![0x05, 0x00]);
        assert_eq!(c[3].1, vec![0x05, 0x00]);
        assert_eq!(c[2].1, vec![1]);
        let mut b33 = board(33);
        power(&mut b33);
        write(&mut b33, 0xC002, 0x00);
        assert!(ops(&event(&mut b33, EVENT_HBLANK)).is_empty());
        assert_eq!(
            b33.event_into(EVENT_PPU_CHR_READ, 0, 0, &mut Plan::new()).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m48_c003_and_c002_and_unknown_event() {
        let mut b = board(48);
        power(&mut b);
        assert!(ops(&write(&mut b, 0xC002, 0)).is_empty());
        assert!(ops(&write(&mut b, 0xC003, 0)).iter().any(|x| *x == op(OpKind::IrqEnd, 1, 0, 0)));
        assert_eq!(
            b.event_into(EVENT_PPU_CHR_READ, 0, 0, &mut Plan::new()).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m91_power_and_sync_never_touches_mirror() {
        let mut b = board(91);
        let p = power(&mut b);
        let o = ops(&p);
        assert_eq!(o.len(), 11);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0));
        assert_eq!(o[1], op(OpKind::SetPrg8, 0, 0xA000, 0));
        assert_eq!(o[2], op(OpKind::SetPrg8, 0, 0xC000, !1u32));
        assert_eq!(o[3], op(OpKind::SetPrg8, 0, 0xE000, !0u32));
        for i in 0..4 {
            assert_eq!(o[4 + i], op(OpKind::SetChr2, 0, 0x800 * i as u32, 0));
        }
        assert_eq!(o[8], op(OpKind::InstallWrite, HANDLER_F15_M91_WRITE0, 0x6000, 0x6FFF));
        assert_eq!(o[9], op(OpKind::InstallWrite, HANDLER_F15_M91_WRITE1, 0x7000, 0x7FFF));
        assert_eq!(o[10], op(OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert!(o.iter().all(|x| x.0 != OpKind::SetMirror as u8));
        assert_eq!(ops(&write(&mut b, 0x6000, 0x11))[4], op(OpKind::SetChr2, 0, 0x0000, 0x11));
        assert_eq!(ops(&write(&mut b, 0x6001, 0x12))[5], op(OpKind::SetChr2, 0, 0x0800, 0x12));
        assert_eq!(ops(&write(&mut b, 0x6002, 0x13))[6], op(OpKind::SetChr2, 0, 0x1000, 0x13));
        assert_eq!(ops(&write(&mut b, 0x6003, 0x14))[7], op(OpKind::SetChr2, 0, 0x1800, 0x14));
        assert_eq!(ops(&write(&mut b, 0x6004, 0x21))[4], op(OpKind::SetChr2, 0, 0x0000, 0x21));
        assert_eq!(ops(&write(&mut b, 0x6FFF, 0x24))[7], op(OpKind::SetChr2, 0, 0x1800, 0x24));
        assert_eq!(ops(&write(&mut b, 0x7000, 0x05))[0], op(OpKind::SetPrg8, 0, 0x8000, 0x05));
        assert_eq!(ops(&write(&mut b, 0x7001, 0x07))[1], op(OpKind::SetPrg8, 0, 0xA000, 0x07));
        assert_eq!(ops(&write(&mut b, 0x7005, 0x09))[1], op(OpKind::SetPrg8, 0, 0xA000, 0x09));
    }

    #[test]
    fn m91_irq_hook_saturates_at_eight_and_writes_end_it() {
        let mut b = board(91);
        power(&mut b);
        let p = write(&mut b, 0x7003, 0x00);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        for i in 1..=7u8 {
            assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
            assert_eq!(cell_table(&mut b)[3].1, vec![i]);
        }
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[3].1, vec![8]);
        assert_eq!(cell_table(&mut b)[2].1, vec![1]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[3].1, vec![8]);
        let p = write(&mut b, 0x7007, 0x00);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[2].1, vec![1]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        let p = write(&mut b, 0x7002, 0x00);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[2].1, vec![0]);
        assert_eq!(cell_table(&mut b)[3].1, vec![0]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[3].1, vec![0]);
        write(&mut b, 0x7003, 0);
        for _ in 0..3 {
            event(&mut b, EVENT_HBLANK);
        }
        let p = write(&mut b, 0x7006, 0);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[3].1, vec![0]);
        assert_eq!(
            b.event_into(EVENT_PPU_CHR_READ, 0, 0, &mut Plan::new()).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m116_power_initialises_registers_and_plan() {
        let mut b = board(116);
        let p = power(&mut b);
        let o = ops(&p);
        assert_eq!(o.len(), 16);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0));
        assert_eq!(o[1], op(OpKind::SetPrg8, 0, 0xA000, 1));
        assert_eq!(o[2], op(OpKind::SetPrg8, 0, 0xC000, !1u32));
        assert_eq!(o[3], op(OpKind::SetPrg8, 0, 0xE000, !0u32));
        let chr_init = [0xFFu8, 0xFF, 0xFF, 0xFF, 4, 5, 6, 7];
        for i in 0..8usize {
            assert_eq!(o[4 + i], op(OpKind::SetChr1, 0, 0x400 * i as u32, chr_init[i] as u32));
        }
        assert_eq!(o[12], op(OpKind::SetMirror, 0, MI_V, 0));
        assert_eq!(o[13], op(OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(o[14], op(OpKind::InstallWrite, HANDLER_F15_SL12_MODE_WRITE, 0x4100, 0x7FFF));
        assert_eq!(o[15], op(OpKind::InstallWrite, HANDLER_F15_SL12_WRITE, 0x8000, 0xFFFF));
        let c = cell_table(&mut b);
        assert_eq!(c[0].1, vec![0]);
        assert_eq!(c[1].1, vec![0xFF, 0xFF, 0xFF, 0xFF, 4, 5, 6, 7]);
        assert_eq!(c[2].1, vec![0, 1]);
        assert_eq!(c[3].1, vec![0]);
        assert_eq!(c[4].1, vec![0, 2, 4, 5, 6, 7, 0xFC, 0xFD, 0xFE, 0xFF]);
        for i in [5usize, 6, 7, 8, 9, 10, 12, 13] {
            assert_eq!(c[i].1, vec![0], "cell {i}");
        }
        assert_eq!(c[11].1, vec![0x0C, 0, 0, 0]);
    }

    #[test]
    fn m116_vrc2_nibble_merge_and_boundaries() {
        let mut b = board(116);
        power(&mut b);
        let p = write(&mut b, 0xB000, 0x03);
        assert_eq!(ops(&p).len(), 8);
        assert_eq!(ops(&p)[0], op(OpKind::SetChr1, 0, 0x0000, 0xF3));
        let p = write(&mut b, 0xB001, 0x08);
        assert_eq!(ops(&p)[0], op(OpKind::SetChr1, 0, 0x0000, 0x83));
        assert_eq!(cell_table(&mut b)[1].1[0], 0x83);
        write(&mut b, 0xB002, 0x05);
        write(&mut b, 0xB003, 0x0A);
        assert_eq!(cell_table(&mut b)[1].1[1], 0xA5);
        write(&mut b, 0xC000, 0x01);
        write(&mut b, 0xC001, 0x02);
        write(&mut b, 0xC002, 0x03);
        write(&mut b, 0xC003, 0x04);
        write(&mut b, 0xD000, 0x11);
        write(&mut b, 0xD001, 0xAC);
        write(&mut b, 0xD002, 0x0B);
        write(&mut b, 0xD003, 0x09);
        write(&mut b, 0xE000, 0x07);
        write(&mut b, 0xE001, 0x0C);
        write(&mut b, 0xE002, 0x0D);
        write(&mut b, 0xE003, 0x0E);
        assert_eq!(cell_table(&mut b)[1].1, vec![0x83, 0xA5, 0x21, 0x43, 0xC1, 0x9B, 0xC7, 0xED]);
        let p = write(&mut b, 0xAFFF, 0x04);
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0xA000, 0x04));
        assert!(ops(&write(&mut b, 0xE004, 0x55)).is_empty());
        assert!(ops(&write(&mut b, 0xF000, 0x55)).is_empty());
        let p = write(&mut b, 0x8000, 0x03);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg8, 0, 0x8000, 0x03));
        assert_eq!(ops(&write(&mut b, 0x9000, 0x01)), vec![op(OpKind::SetMirror, 0, 0, 0)]);
        assert_eq!(ops(&write(&mut b, 0x9000, 0x00)), vec![op(OpKind::SetMirror, 0, 1, 0)]);
        let p = write(&mut b, 0x4100, 0x04);
        let o = ops(&p);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0x03));
        assert_eq!(o[4], op(OpKind::SetChr1, 0, 0x0000, 0x100 | 0x83));
        assert_eq!(o[11], op(OpKind::SetChr1, 0, 0x1C00, 0x100 | 0xED));
        assert!(ops(&write(&mut b, 0x5000, 0x02)).is_empty());
        assert_eq!(cell_table(&mut b)[0].1, vec![4]);
    }

    #[test]
    fn m116_mmc3_mode1_ctrl_regs_swap_and_mirror() {
        let mut b = board(116);
        power(&mut b);
        let p = write(&mut b, 0x4100, 0x01);
        assert_eq!(ops(&p).len(), 13);
        let p = write(&mut b, 0x8000, 0x40);
        assert_eq!(
            ops(&p),
            vec![
                op(OpKind::SetPrg8, 0, 0x8000, 0xFE),
                op(OpKind::SetPrg8, 0, 0xA000, 0xFD),
                op(OpKind::SetPrg8, 0, 0xC000, 0xFC),
                op(OpKind::SetPrg8, 0, 0xE000, 0xFF),
            ]
        );
        let p = write(&mut b, 0x8000, 0xC0);
        let o = ops(&p);
        assert_eq!(o.len(), 8);
        assert_eq!(o[0], op(OpKind::SetChr1, 0, 0x1000, 0x00));
        assert_eq!(o[1], op(OpKind::SetChr1, 0, 0x1400, 0x01));
        assert_eq!(o[2], op(OpKind::SetChr1, 0, 0x1800, 0x02));
        assert_eq!(o[3], op(OpKind::SetChr1, 0, 0x1C00, 0x03));
        assert_eq!(o[4], op(OpKind::SetChr1, 0, 0x0000, 0x04));
        assert_eq!(o[5], op(OpKind::SetChr1, 0, 0x0400, 0x05));
        assert_eq!(o[6], op(OpKind::SetChr1, 0, 0x0800, 0x06));
        assert_eq!(o[7], op(OpKind::SetChr1, 0, 0x0C00, 0x07));
        let p = write(&mut b, 0x8000, 0x00);
        let o = ops(&p);
        assert_eq!(o.len(), 12);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0xFC));
        assert_eq!(o[3], op(OpKind::SetPrg8, 0, 0xE000, 0xFF));
        assert_eq!(o[4], op(OpKind::SetChr1, 0, 0x0000, 0x00));
        let p = write(&mut b, 0x8001, 0x12);
        assert_eq!(ops(&p).len(), 8);
        assert_eq!(ops(&p)[0], op(OpKind::SetChr1, 0, 0x0000, 0x12));
        assert_eq!(ops(&p)[1], op(OpKind::SetChr1, 0, 0x0400, 0x13));
        assert!(ops(&write(&mut b, 0x8000, 0x06)).is_empty());
        let p = write(&mut b, 0x8001, 0x23);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg8, 0, 0x8000, 0x23));
        assert_eq!(ops(&p)[2], op(OpKind::SetPrg8, 0, 0xC000, 0xFE));
        write(&mut b, 0x8000, 0x07);
        let p = write(&mut b, 0x8001, 0x24);
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0xA000, 0x24));
        write(&mut b, 0x8000, 0x04);
        let p = write(&mut b, 0x8001, 0x45);
        assert_eq!(ops(&p)[6], op(OpKind::SetChr1, 0, 0x1800, 0x45));
        write(&mut b, 0x8000, 0x05);
        let p = write(&mut b, 0x8001, 0x46);
        assert_eq!(ops(&p)[7], op(OpKind::SetChr1, 0, 0x1C00, 0x46));
        let p = write(&mut b, 0x8000, 0x42);
        assert_eq!(ops(&p).len(), 4);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg8, 0, 0x8000, 0xFE));
        assert_eq!(ops(&p)[2], op(OpKind::SetPrg8, 0, 0xC000, 0x23));
        let p = write(&mut b, 0x8000, 0x82);
        assert_eq!(ops(&p).len(), 12);
        assert_eq!(ops(&p)[4], op(OpKind::SetChr1, 0, 0x1000, 0x12));
        let p = write(&mut b, 0x9000, 0x00);
        assert_eq!(ops(&p).len(), 8);
        assert_eq!(ops(&write(&mut b, 0xA000, 0x00)), vec![op(OpKind::SetMirror, 0, 1, 0)]);
        assert_eq!(ops(&write(&mut b, 0xA000, 0x01)), vec![op(OpKind::SetMirror, 0, 0, 0)]);
        assert_eq!(ops(&write(&mut b, 0xA000, 0x12)), vec![op(OpKind::SetMirror, 0, 1, 0)]);
    }

    #[test]
    fn m116_mmc1_shift_and_fallthrough_syncs() {
        let mut b = board(116);
        power(&mut b);
        let p = write(&mut b, 0x4102, 0x02);
        assert_eq!(cell_table(&mut b)[0].1, vec![2]);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg16, 0, 0x8000, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg16, 0, 0xC000, 0x0F));
        assert_eq!(ops(&p)[2], op(OpKind::SetChr8, 0, 0, 0));
        assert_eq!(ops(&p)[3], op(OpKind::SetMirror, 0, MI_0, 0));
        write(&mut b, 0xC000, 0);
        write(&mut b, 0xC000, 1);
        write(&mut b, 0xC000, 0);
        write(&mut b, 0xC000, 1);
        let c = cell_table(&mut b);
        assert_eq!(c[12].1, vec![0x0A]);
        assert_eq!(c[13].1, vec![4]);
        let p = write(&mut b, 0xC000, 0);
        let o = ops(&p);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0], op(OpKind::SetChr8, 0, 0, 0));
        assert_eq!(o[1], op(OpKind::SetPrg16, 0, 0x8000, 0));
        assert_eq!(o[2], op(OpKind::SetPrg16, 0, 0xC000, 0x0F));
        assert!(o.iter().all(|x| x.0 != OpKind::SetMirror as u8));
        assert_eq!(cell_table(&mut b)[11].1[2], 0x0A);
        let mut last = Plan::new();
        for bit in [1u8, 0, 1, 0, 0] {
            last = write(&mut b, 0xE000, bit);
        }
        assert_eq!(cell_table(&mut b)[11].1[3], 0x05);
        let o = ops(&last);
        assert_eq!(o[0], op(OpKind::SetPrg16, 0, 0x8000, 5));
        assert_eq!(o[1], op(OpKind::SetPrg16, 0, 0xC000, 0x0F));
        assert!(o.iter().all(|x| x.0 != OpKind::SetChr8 as u8 && x.0 != OpKind::SetMirror as u8));
        for bit in [1u8, 1, 0, 0, 0] {
            last = write(&mut b, 0xA000, bit);
        }
        assert_eq!(cell_table(&mut b)[11].1[1], 0x03);
        let o = ops(&last);
        assert_eq!(o[0], op(OpKind::SetPrg16, 0, 0x8000, 5));
        assert_eq!(o[1], op(OpKind::SetPrg16, 0, 0xC000, 0x0F));
        assert!(o.iter().all(|x| x.0 != OpKind::SetChr8 as u8 && x.0 != OpKind::SetMirror as u8));
        for bit in [1u8, 0, 1, 1, 0] {
            last = write(&mut b, 0x8000, bit);
        }
        let o = ops(&last);
        let kinds: Vec<u8> = o.iter().map(|x| x.0).collect();
        assert_eq!(kinds[0], OpKind::SetMirror as u8);
        assert_eq!(kinds[1], OpKind::SetChr8 as u8);
        assert_eq!(kinds[2], OpKind::SetPrg16 as u8);
        assert_eq!(o[0], op(OpKind::SetMirror, 0, MI_1, 0));
        assert_eq!(o[1], op(OpKind::SetChr8, 0, 0, 1));
        assert_eq!(cell_table(&mut b)[11].1[0], 0x0D);
        for bit in [1u8, 0, 1, 1, 1] {
            last = write(&mut b, 0x8000, bit);
        }
        let o = ops(&last);
        assert_eq!(o[1], op(OpKind::SetChr4, 0, 0x0000, 0x03));
        assert_eq!(o[2], op(OpKind::SetChr4, 0, 0x1000, 0x0A));
        for _ in 0..5 {
            last = write(&mut b, 0x8000, 0);
        }
        let o = ops(&last);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0], op(OpKind::SetMirror, 0, MI_0, 0));
        assert_eq!(o[1], op(OpKind::SetChr8, 0, 0, 1));
        assert_eq!(o[2], op(OpKind::SetPrg32, 0, 0x8000, 2));
        for bit in [0u8, 0, 0, 1, 0] {
            last = write(&mut b, 0x8000, bit);
        }
        let o = ops(&last);
        assert_eq!(o[2], op(OpKind::SetPrg16, 0, 0x8000, 0));
        assert_eq!(o[3], op(OpKind::SetPrg16, 0, 0xC000, 5));
        for bit in [1u8, 0, 0, 0, 1] {
            last = write(&mut b, 0x8000, bit);
        }
        let o = ops(&last);
        assert_eq!(o[0], op(OpKind::SetMirror, 0, MI_1, 0));
        assert_eq!(o[1], op(OpKind::SetChr4, 0, 0x0000, 0x03));
        assert_eq!(o[2], op(OpKind::SetChr4, 0, 0x1000, 0x0A));
        assert_eq!(o[3], op(OpKind::SetPrg32, 0, 0x8000, 2));
        let p = write(&mut b, 0x8000, 0x80);
        let o = ops(&p);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], op(OpKind::SetPrg16, 0, 0x8000, 5));
        assert_eq!(o[1], op(OpKind::SetPrg16, 0, 0xC000, 0x0F));
        let c = cell_table(&mut b);
        assert_eq!(c[11].1[0], 0x1D);
        assert_eq!(c[12].1, vec![0]);
        assert_eq!(c[13].1, vec![0]);
        let p = write(&mut b, 0x4103, 0x03);
        assert_eq!(cell_table(&mut b)[0].1, vec![3]);
        assert_eq!(cell_table(&mut b)[11].1, vec![0x0C, 3, 0x0A, 0]);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg16, 0, 0x8000, 0));
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[8].1, vec![0]);
    }

    #[test]
    fn m116_hblank_reload_decrement_and_irq_lines() {
        let mut b = board(116);
        power(&mut b);
        write(&mut b, 0x4100, 0x01);
        write(&mut b, 0xC000, 0x03);
        write(&mut b, 0xC001, 0x00);
        assert!(ops(&write(&mut b, 0xE001, 0x00)).is_empty());
        let c = cell_table(&mut b);
        assert_eq!(c[9].1, vec![3]);
        assert_eq!(c[7].1, vec![1]);
        assert_eq!(c[10].1, vec![1]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        let c = cell_table(&mut b);
        assert_eq!(c[8].1, vec![3]);
        assert_eq!(c[7].1, vec![0]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[8].1, vec![2]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[8].1, vec![1]);
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[8].1, vec![0]);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[8].1, vec![3]);
        let p = write(&mut b, 0xE000, 0x00);
        assert_eq!(ops(&p), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[10].1, vec![0]);
        for _ in 0..3 {
            assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        }
        assert_eq!(cell_table(&mut b)[8].1, vec![0]);
        event(&mut b, EVENT_HBLANK);
        assert_eq!(cell_table(&mut b)[8].1, vec![3]);
        write(&mut b, 0xC000, 0x05);
        write(&mut b, 0xC001, 0x00);
        event(&mut b, EVENT_HBLANK);
        assert_eq!(cell_table(&mut b)[8].1, vec![5]);
        event(&mut b, EVENT_HBLANK);
        assert_eq!(cell_table(&mut b)[8].1, vec![4]);
        write(&mut b, 0xC001, 0x00);
        event(&mut b, EVENT_HBLANK);
        assert_eq!(cell_table(&mut b)[8].1, vec![5]);
        write(&mut b, 0xC000, 0x00);
        write(&mut b, 0xC001, 0x00);
        write(&mut b, 0xE001, 0x00);
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        assert_eq!(cell_table(&mut b)[8].1, vec![0]);
        write(&mut b, 0xE000, 0x00);
        write(&mut b, 0xE001, 0x00);
        let p = event(&mut b, EVENT_HBLANK);
        assert_eq!(ops(&p), vec![op(OpKind::IrqBegin, 1, 0, 0)]);
        write(&mut b, 0x4100, 0x00);
        let c_before = cell_table(&mut b)[8].1.clone();
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        assert_eq!(cell_table(&mut b)[8].1, c_before);
        write(&mut b, 0x4102, 0x02);
        assert!(ops(&event(&mut b, EVENT_HBLANK)).is_empty());
        let p = write(&mut b, 0x4100, 0x01);
        assert!(!ops(&p).is_empty());
        assert!(ops(&write(&mut b, 0xE001, 0x00)).is_empty());
        assert_eq!(ops(&write(&mut b, 0xE000, 0x00)), vec![op(OpKind::IrqEnd, 1, 0, 0)]);
        write(&mut b, 0xC010, 0x07);
        write(&mut b, 0xC011, 0x00);
        assert_eq!(cell_table(&mut b)[9].1, vec![7]);
        assert_eq!(cell_table(&mut b)[7].1, vec![1]);
        write(&mut b, 0xE011, 0x00);
        assert_eq!(cell_table(&mut b)[10].1, vec![1]);
    }

    #[test]
    fn m116_mode_write_mask_reset_and_resync() {
        let mut b = board(116);
        power(&mut b);
        assert!(ops(&write(&mut b, 0x5000, 0x02)).is_empty());
        assert_eq!(cell_table(&mut b)[0].1, vec![0]);
        write(&mut b, 0x4100, 0x03);
        assert_eq!(cell_table(&mut b)[11].1, vec![0x0C, 0, 0, 0]);
        write(&mut b, 0xC000, 1);
        assert_eq!(cell_table(&mut b)[12].1, vec![1]);
        assert_eq!(cell_table(&mut b)[13].1, vec![1]);
        let p = write(&mut b, 0x4101, 0x04);
        assert_eq!(cell_table(&mut b)[11].1, vec![0x0C, 0, 0, 0]);
        assert_eq!(cell_table(&mut b)[12].1, vec![0]);
        assert_eq!(cell_table(&mut b)[13].1, vec![0]);
        assert_eq!(ops(&p)[0], op(OpKind::SetPrg8, 0, 0x8000, 0));
        write(&mut b, 0x7FFF, 0x00);
        assert_eq!(cell_table(&mut b)[0].1, vec![0]);
        write(&mut b, 0x4100, 0x05);
        write(&mut b, 0x8000, 0x00);
        write(&mut b, 0x8001, 0x12);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        let o = ops(&plan);
        assert_eq!(o.len(), 13);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0xFC));
        assert_eq!(o[4], op(OpKind::SetChr1, 0, 0x0000, 0x100 | 0x12));
        assert_eq!(o[12], op(OpKind::SetMirror, 0, 1, 0));
    }

    #[test]
    fn m33_m48_m91_power_keeps_state_and_resync_uses_it() {
        let mut b = board(33);
        power(&mut b);
        write(&mut b, 0x8000, 0x2A);
        let p = power(&mut b);
        assert_eq!(ops(&p)[0], op(OpKind::SetMirror, 0, 1, 0));
        assert_eq!(ops(&p)[1], op(OpKind::SetPrg8, 0, 0x8000, 0x2A));
        let mut b = board(91);
        power(&mut b);
        write(&mut b, 0x6000, 0x11);
        write(&mut b, 0x7000, 0x05);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        let o = ops(&plan);
        assert_eq!(o.len(), 8);
        assert_eq!(o[0], op(OpKind::SetPrg8, 0, 0x8000, 0x05));
        assert_eq!(o[4], op(OpKind::SetChr2, 0, 0x0000, 0x11));
    }
}
