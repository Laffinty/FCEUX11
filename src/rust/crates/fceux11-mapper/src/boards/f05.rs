//! F05 family — eight simple A-class boards (P3 batch 1).
//!
//! Boards: 27 (mihunche / UNIF CC-21), 36, 41, 46, 51, 53 (supervision /
//! UNIF Supervision16in1), 57, 170.  One state machine, one profile per board
//! (selected by `spec.board`), legacy line-by-line ports:
//!
//! * 27  — `UNLCC21Power / Sync / UNLCC21Write1 / UNLCC21Write2`
//!         (src/boards/mihunche.cpp).  Two write windows share two handler
//!         ids: $8001-$FFFF stores the ADDRESS in the 16-bit latch, $8000
//!         stores the value.  CHR has two shapes (8 KiB -> setchr4 x2,
//!         otherwise setchr8).
//! * 36  — `M36Power / Sync / M36Write / M36Read` (src/boards/36.cpp).
//!         Write window $8000-$FFFE; `(A >> 12) & 7` selects MI_V (case 0) /
//!         MI_H (case 4); read handler at $4100 returns the latch.
//! * 41  — `M41Power / Sync / M41Write0 / M41Write1` (src/boards/41.cpp).
//!         Both writes use the ADDRESS (not the value).
//! * 46  — `M46Power / M46Reset / Sync / M46Write0 / M46Write1` (46.cpp).
//! * 51  — `M51Power / M51Reset / Sync / M51WriteMode / M51WriteBank` (51.cpp).
//! * 53  — `SuperPower / SuperReset / Sync / SuperWriteLo / SuperWriteHi`
//!         (src/boards/supervision.cpp).  The legacy Sync branches on
//!         `fceu11::g_bus.prg_ptr()[1]` and `[4]` (whether chip 1 / chip 4
//!         were mapped at load time).  The bridge carries those two booleans
//!         in the frozen `MapperSpec` fields `split_prg_chip` and `_pad2`
//!         (no struct/layout change); this module reads them as
//!         `prg_chip1` / `prg_chip4`.
//! * 57  — `M57Power / M57Reset / Sync / M57Read / M57Write` (57.cpp).
//!         Read at $6000 returns hrd_flag; Reset advances it mod 4 (no Sync).
//! * 170 — `M170Power / Sync / M170ProtW / M170ProtR` (170.cpp).  The read
//!         handler ORs the DB low 7 bits in C++ (see mapper_f05_rust.cpp).
//!
//! Savestate chunks mirror each legacy `StateRegs` in order and exposed
//! length:
//!   27  LATC(2)                           (uint16 LE on the shipped hosts)
//!   36  LATC(1), MIRR(1)
//!   41  MREG(1), CREG(1), MIRR(1)
//!   46  REG0(1), REG1(1)
//!   51  BANK(1), MODE(1)
//!   53  L1(1), L2(1)
//!   57  DPSW(1), PRG(1), CHR(1)
//!   170 REGS(1)
//!
//! Legacy parity notes:
//!
//! * 36's `mirr` and 41's `mirror` are file-scope statics that Power does not
//!   reset.  A fresh Rust context starts them at 0 (the same value a fresh
//!   legacy process has); within one load the behaviour is identical.
//! * The 16-byte cart-state body is the MapperStrategyA default
//!   (`mapper_number, mirror, wram_size, battery_wram_size`, all u32 LE).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F05_M170_WRITE, HANDLER_F05_M27_WRITE_A,
    HANDLER_F05_M27_WRITE_B, HANDLER_F05_M36_READ, HANDLER_F05_M36_WRITE,
    HANDLER_F05_M41_WRITE0, HANDLER_F05_M41_WRITE1, HANDLER_F05_M46_WRITE0,
    HANDLER_F05_M46_WRITE1, HANDLER_F05_M51_WRITE_BANK, HANDLER_F05_M51_WRITE_MODE,
    HANDLER_F05_M53_WRITE_HI, HANDLER_F05_M53_WRITE_LO, HANDLER_F05_M57_READ,
    HANDLER_F05_M57_WRITE, HANDLER_F05_M170_READ,
};
use crate::state_cells::StateCells;

/// The eight iNES boards owned by this family.
pub const BOARDS: [u32; 8] = [27, 36, 41, 46, 51, 53, 57, 170];

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Whether the ABI spec's board belongs to F05.
pub fn owns_board(board: u32) -> bool {
    matches!(board, 27 | 36 | 41 | 46 | 51 | 53 | 57 | 170)
}

/// MI_H = 0, MI_V = 1, MI_0 = 2, MI_1 = 3 (cart_class.h MirrorMode).
const MI_H: u32 = 0;
const MI_V: u32 = 1;
const MI_0: u32 = 2;

/// Family view of the ABI spec.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct F05Spec {
    pub board: u32,
    pub mapper_number: u32,
    pub mirror: u32,
    pub wram_size_hdr: i32,
    pub bat_wram_hdr: i32,
    pub battery: bool,
    /// CHR chip 0 size in KiB (mapper 27: 8 means legacy `CHRsize[0] == 8192`).
    pub chr_kb: u32,
    /// Mapper 53: legacy `fceu11::g_bus.prg_ptr()[1] != nullptr` (via
    /// `MapperSpec::split_prg_chip`).
    pub prg_chip1: bool,
    /// Mapper 53: legacy `fceu11::g_bus.prg_ptr()[4] != nullptr` (via the
    /// reserved `MapperSpec::_pad2` byte).
    pub prg_chip4: bool,
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer is a StateCells buffer owned by this F05 and
    // valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay within the cell's backing capacity.
    unsafe { p.add(i) }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

/// One F05 family board.
pub struct F05 {
    spec: F05Spec,
    cells: StateCells,
    /// Primary cell (per-board meaning in the module docs).
    c0: *mut u8,
    /// Second cell or null.
    c1: *mut u8,
    /// Third cell or null.
    c2: *mut u8,
}

impl F05 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let fam = F05Spec {
            board: spec.board,
            mapper_number: spec.mapper_number,
            mirror: spec.mirror,
            wram_size_hdr: spec.wram_size_hdr,
            bat_wram_hdr: spec.bat_wram_hdr,
            battery: spec.battery != 0,
            chr_kb: spec.chr_kb,
            prg_chip1: spec.split_prg_chip != 0,
            prg_chip4: spec._pad2 != 0,
        };
        let mut cells = StateCells::new();
        let null = core::ptr::null_mut();
        let (c0, c1, c2) = match fam.board {
            27 => (add_cell(&mut cells, b"LATC\0", 2)?, null, null),
            36 => {
                let a = add_cell(&mut cells, b"LATC\0", 1)?;
                let b = add_cell(&mut cells, b"MIRR\0", 1)?;
                (a, b, null)
            }
            41 => {
                let a = add_cell(&mut cells, b"MREG\0", 1)?;
                let b = add_cell(&mut cells, b"CREG\0", 1)?;
                let c = add_cell(&mut cells, b"MIRR\0", 1)?;
                (a, b, c)
            }
            46 => {
                let a = add_cell(&mut cells, b"REG0\0", 1)?;
                let b = add_cell(&mut cells, b"REG1\0", 1)?;
                (a, b, null)
            }
            51 => {
                let a = add_cell(&mut cells, b"BANK\0", 1)?;
                let b = add_cell(&mut cells, b"MODE\0", 1)?;
                (a, b, null)
            }
            53 => {
                let a = add_cell(&mut cells, b"L1\0", 1)?;
                let b = add_cell(&mut cells, b"L2\0", 1)?;
                (a, b, null)
            }
            57 => {
                let a = add_cell(&mut cells, b"DPSW\0", 1)?;
                let b = add_cell(&mut cells, b"PRG\0", 1)?;
                let c = add_cell(&mut cells, b"CHR\0", 1)?;
                (a, b, c)
            }
            170 => (add_cell(&mut cells, b"REGS\0", 1)?, null, null),
            _ => return Err(MapperError::BadSpec),
        };
        Ok(Self {
            spec: fam,
            cells,
            c0,
            c1,
            c2,
        })
    }

    pub fn spec(&self) -> &F05Spec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Mapper 27's 16-bit latch, stored little-endian in its 2-byte cell.
    fn latche16(&self) -> u16 {
        let lo = rd(self.c0);
        let hi = rd(off(self.c0, 1));
        u16::from_le_bytes([lo, hi])
    }

    fn set_latche16(&mut self, v: u16) {
        let b = v.to_le_bytes();
        wr(self.c0, b[0]);
        wr(off(self.c0, 1), b[1]);
    }

    // ---- legacy Sync() for each board ---------------------------------------

    pub fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.spec.board {
            27 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                let l = self.latche16();
                let bank = (l & 1) as u32;
                if self.spec.chr_kb == 8 {
                    emit(plan, OpKind::SetChr4, 0, 0x0000, bank)?;
                    emit(plan, OpKind::SetChr4, 0, 0x1000, bank)?;
                } else {
                    emit(plan, OpKind::SetChr8, 0, 0, bank)?;
                }
                emit(plan, OpKind::SetMirror, 0, MI_0 + bank, 0)?;
            }
            36 => {
                let l = rd(self.c0);
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (l >> 4) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, (l & 0x0F) as u32)?;
            }
            41 => {
                let mreg = rd(self.c0);
                let creg = rd(self.c1);
                let mirr = rd(self.c2);
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (mreg & 7) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, creg as u32)?;
                emit(plan, OpKind::SetMirror, 0, mirr as u32, 0)?;
            }
            46 => {
                let reg0 = rd(self.c0);
                let reg1 = rd(self.c1);
                let prg = ((reg1 & 1) as u32) + (((reg0 & 0x0F) as u32) << 1);
                let chr = (((reg1 >> 4) & 7) as u32) + (((reg0 & 0xF0) >> 1) as u32);
                emit(plan, OpKind::SetPrg32, 0, 0x8000, prg)?;
                emit(plan, OpKind::SetChr8, 0, 0, chr)?;
            }
            51 => {
                let bank = rd(self.c0) as u32;
                let mode = rd(self.c1);
                if mode & 2 != 0 {
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, ((bank & 7) << 2) | 0x23)?;
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, (bank << 1) | 0)?;
                    emit(plan, OpKind::SetPrg16, 0, 0xC000, (bank << 1) | 1)?;
                } else {
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, ((bank & 4) << 2) | 0x2F)?;
                    emit(
                        plan,
                        OpKind::SetPrg16,
                        0,
                        0x8000,
                        (bank << 1) | ((mode >> 4) as u32),
                    )?;
                    emit(
                        plan,
                        OpKind::SetPrg16,
                        0,
                        0xC000,
                        ((bank & 0xC) << 1) | 7,
                    )?;
                }
                if mode == 0x12 {
                    emit(plan, OpKind::SetMirror, 0, MI_H, 0)?;
                } else {
                    emit(plan, OpKind::SetMirror, 0, MI_V, 0)?;
                }
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            53 => {
                let cmd0 = rd(self.c0);
                let cmd1 = rd(self.c1);
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                if self.spec.prg_chip1 {
                    emit(
                        plan,
                        OpKind::SetPrg8r,
                        (cmd0 & 0xC) >> 2,
                        0x6000,
                        (((cmd0 & 3) as u32) << 4) | 0x0F,
                    )?;
                } else {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x6000,
                        ((((cmd0 & 0x0F) as u32) << 4) | 0x0F) + 4,
                    )?;
                }
                if cmd0 & 0x10 != 0 {
                    let chip = (cmd0 & 0xC) >> 2;
                    if self.spec.prg_chip1 {
                        emit(
                            plan,
                            OpKind::SetPrg16r,
                            chip,
                            0x8000,
                            (((cmd0 & 0x03) as u32) << 3) | ((cmd1 & 7) as u32),
                        )?;
                        emit(
                            plan,
                            OpKind::SetPrg16r,
                            chip,
                            0xC000,
                            (((cmd0 & 0x03) as u32) << 3) | 7,
                        )?;
                    } else {
                        emit(
                            plan,
                            OpKind::SetPrg16,
                            0,
                            0x8000,
                            ((((cmd0 & 0x0F) as u32) << 3) | ((cmd1 & 7) as u32)) + 2,
                        )?;
                        emit(
                            plan,
                            OpKind::SetPrg16,
                            0,
                            0xC000,
                            ((((cmd0 & 0x0F) as u32) << 3) | 7) + 2,
                        )?;
                    }
                } else if self.spec.prg_chip4 {
                    emit(plan, OpKind::SetPrg32r, 4, 0x8000, 0)?;
                } else {
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                }
                emit(
                    plan,
                    OpKind::SetMirror,
                    0,
                    (((cmd0 & 0x20) >> 5) ^ 1) as u32,
                    0,
                )?;
            }
            57 => {
                let prg_reg = rd(self.c1);
                let chr_reg = rd(self.c2);
                if prg_reg & 0x80 != 0 {
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, (prg_reg >> 6) as u32)?;
                } else {
                    let bank = ((prg_reg >> 5) & 3) as u32;
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                    emit(plan, OpKind::SetPrg16, 0, 0xC000, bank)?;
                }
                emit(
                    plan,
                    OpKind::SetMirror,
                    0,
                    ((prg_reg & 8) >> 3) as u32,
                    0,
                )?;
                emit(
                    plan,
                    OpKind::SetChr8,
                    0,
                    0,
                    ((chr_reg & 3) | (prg_reg & 7) | ((prg_reg & 0x10) >> 1)) as u32,
                )?;
            }
            170 => {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, 0xFFFF_FFFF)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            _ => return Err(MapperError::BadSpec),
        }
        Ok(())
    }

    // ---- phase entry points ------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.spec.board {
            27 => {
                self.set_latche16(0);
                self.sync(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M27_WRITE_A,
                    0x8001,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M27_WRITE_B,
                    0x8000,
                    0x8000,
                )?;
            }
            36 => {
                wr(self.c0, 0);
                self.sync(plan)?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_F05_M36_READ,
                    0x4100,
                    0x4100,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M36_WRITE,
                    0x8000,
                    0xFFFE,
                )?;
            }
            41 => {
                wr(self.c0, 0);
                wr(self.c1, 0);
                self.sync(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M41_WRITE0,
                    0x6000,
                    0x67FF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M41_WRITE1,
                    0x8000,
                    0xFFFF,
                )?;
            }
            46 => {
                wr(self.c0, 0);
                wr(self.c1, 0);
                self.sync(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M46_WRITE0,
                    0x6000,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M46_WRITE1,
                    0x8000,
                    0xFFFF,
                )?;
            }
            51 => {
                wr(self.c0, 0);
                wr(self.c1, 2);
                self.sync(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M51_WRITE_MODE,
                    0x6000,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M51_WRITE_BANK,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
            }
            53 => {
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M53_WRITE_LO,
                    0x6000,
                    0x7FFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M53_WRITE_HI,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                wr(self.c0, 0);
                wr(self.c1, 0);
                self.sync(plan)?;
            }
            57 => {
                wr(self.c1, 0);
                wr(self.c2, 0);
                wr(self.c0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M57_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_F05_M57_READ,
                    0x6000,
                    0x6000,
                )?;
                self.sync(plan)?;
            }
            170 => {
                self.sync(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M170_WRITE,
                    0x6502,
                    0x6502,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F05_M170_WRITE,
                    0x7000,
                    0x7000,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_F05_M170_READ,
                    0x7001,
                    0x7001,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_F05_M170_READ,
                    0x7777,
                    0x7777,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            }
            _ => return Err(MapperError::BadSpec),
        }
        Ok(())
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.spec.board {
            46 => {
                wr(self.c0, 0);
                wr(self.c1, 0);
                self.sync(plan)?;
            }
            51 => {
                wr(self.c0, 0);
                wr(self.c1, 2);
                self.sync(plan)?;
            }
            53 => {
                wr(self.c0, 0);
                wr(self.c1, 0);
                self.sync(plan)?;
            }
            57 => {
                let next = rd(self.c0).wrapping_add(1) & 3;
                wr(self.c0, next);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match self.spec.board {
            27 => {
                if addr == 0x8000 {
                    self.set_latche16(val as u16);
                } else if (0x8001..=0xFFFF).contains(&addr) {
                    self.set_latche16(addr as u16);
                } else {
                    return Err(MapperError::BadSpec);
                }
                self.sync(plan)
            }
            36 => {
                if !(0x8000..=0xFFFE).contains(&addr) {
                    return Err(MapperError::BadSpec);
                }
                match (addr >> 12) & 7 {
                    0 => {
                        wr(self.c1, MI_V as u8);
                        emit(plan, OpKind::SetMirror, 0, MI_V, 0)?;
                    }
                    4 => {
                        wr(self.c1, MI_H as u8);
                        emit(plan, OpKind::SetMirror, 0, MI_H, 0)?;
                    }
                    _ => {}
                }
                wr(self.c0, val);
                self.sync(plan)
            }
            41 => match addr {
                0x6000..=0x67FF => {
                    wr(self.c0, (addr & 0xFF) as u8);
                    wr(self.c2, ((((addr >> 5) & 1) ^ 1) as u8));
                    let creg = (rd(self.c1) & 3) | (((addr >> 1) & 0xC) as u8);
                    wr(self.c1, creg);
                    self.sync(plan)
                }
                0x8000..=0xFFFF => {
                    if rd(self.c0) & 4 != 0 {
                        let creg = (rd(self.c1) & 0xC) | ((addr & 3) as u8);
                        wr(self.c1, creg);
                        self.sync(plan)
                    } else {
                        Ok(())
                    }
                }
                _ => Err(MapperError::BadSpec),
            },
            46 => match addr {
                0x6000..=0x7FFF => {
                    wr(self.c0, val);
                    self.sync(plan)
                }
                0x8000..=0xFFFF => {
                    wr(self.c1, val);
                    self.sync(plan)
                }
                _ => Err(MapperError::BadSpec),
            },
            51 => match addr {
                0x6000..=0x7FFF => {
                    wr(self.c1, val & 0x12);
                    self.sync(plan)
                }
                0x8000..=0xFFFF => {
                    wr(self.c0, val & 0x0F);
                    if addr & 0x4000 != 0 {
                        let mode = (rd(self.c1) & 2) | (val & 0x10);
                        wr(self.c1, mode);
                    }
                    self.sync(plan)
                }
                _ => Err(MapperError::BadSpec),
            },
            53 => match addr {
                0x6000..=0x7FFF => {
                    if rd(self.c0) & 0x10 == 0 {
                        wr(self.c0, val);
                        self.sync(plan)
                    } else {
                        Ok(())
                    }
                }
                0x8000..=0xFFFF => {
                    wr(self.c1, val);
                    self.sync(plan)
                }
                _ => Err(MapperError::BadSpec),
            },
            57 => {
                if !(0x8000..=0xFFFF).contains(&addr) {
                    return Err(MapperError::BadSpec);
                }
                if (addr & 0x8800) == 0x8800 {
                    wr(self.c1, val);
                } else {
                    wr(self.c2, val);
                }
                self.sync(plan)
            }
            170 => {
                if addr == 0x6502 || addr == 0x7000 {
                    let reg = (((val as u32) << 1) & 0x80) as u8;
                    wr(self.c0, reg);
                    Ok(())
                } else {
                    Err(MapperError::BadSpec)
                }
            }
            _ => Err(MapperError::BadSpec),
        }
    }

    // ---- snapshot (MapperStrategyA 16-byte default) ------------------------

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
            prg_banks_16k: 16,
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
            chr_kb: 8,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn mk(board: u32) -> F05 {
        F05::new(spec(board)).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut F05) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.power_into(&mut p).unwrap();
        ops(&p)
    }

    fn write(b: &mut F05, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.write_into(addr, val, &mut p).unwrap();
        ops(&p)
    }

    fn reset(b: &mut F05) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.reset_into(&mut p).unwrap();
        ops(&p)
    }

    fn resync(b: &F05) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.resync_into(&mut p).unwrap();
        ops(&p)
    }

    fn prg32(bank: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetPrg32 as u8, 0, 0x8000, bank)
    }
    fn prg16(addr: u32, bank: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetPrg16 as u8, 0, addr, bank)
    }
    fn prg8(addr: u32, bank: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetPrg8 as u8, 0, addr, bank)
    }
    fn chr8(bank: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetChr8 as u8, 0, 0, bank)
    }
    fn chr4(addr: u32, bank: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetChr4 as u8, 0, addr, bank)
    }
    fn mirror(m: u32) -> (u8, u8, u32, u32) {
        (OpKind::SetMirror as u8, 0, m, 0)
    }
    fn install_w(id: u8, a: u32, b: u32) -> (u8, u8, u32, u32) {
        (OpKind::InstallWrite as u8, id, a, b)
    }
    fn install_r(id: u8, a: u32, b: u32) -> (u8, u8, u32, u32) {
        (OpKind::InstallRead as u8, id, a, b)
    }

    #[test]
    fn owns_exactly_the_eight_f05_boards() {
        for b in BOARDS {
            assert!(owns_board(b), "board {b} must be owned");
            assert!(F05::new(spec(b)).is_ok());
        }
        for b in [0u32, 2, 4, 24, 25u32, 26, 58, 90, 999] {
            assert!(!owns_board(b), "board {b} must not be owned");
            assert_eq!(F05::new(spec(b)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(41);
        s.mapper_number = 41;
        s.mirror = 2;
        s.wram_size_hdr = 0;
        s.bat_wram_hdr = 0;
        let m = F05::new(s).unwrap();
        let mut dst = [0u8; 16];
        assert_eq!(m.snapshot_into(&mut dst).unwrap(), 16);
        assert_eq!(&dst[0..4], &41u32.to_le_bytes());
        assert_eq!(&dst[4..8], &2u32.to_le_bytes());
        assert_eq!(&dst[8..12], &0u32.to_le_bytes());
        assert_eq!(&dst[12..16], &0u32.to_le_bytes());
        let mut small = [0u8; 15];
        assert_eq!(
            m.snapshot_into(&mut small).err(),
            Some(MapperError::BadState)
        );
    }

    #[test]
    fn m27_chr8k_sync_uses_two_setchr4_and_mi0_offset() {
        let mut s = spec(27);
        s.chr_kb = 8;
        let mut m = F05::new(s).unwrap();
        let p = power(&mut m);
        assert_eq!(
            p[..4].to_vec(),
            vec![prg32(0), chr4(0x0000, 0), chr4(0x1000, 0), mirror(MI_0)]
        );
        // Write value at $8000: latche = 1 -> chr4 bank 1, MI_1 mirror.
        let w = write(&mut m, 0x8000, 1);
        assert_eq!(
            w,
            vec![prg32(0), chr4(0x0000, 1), chr4(0x1000, 1), mirror(MI_0 + 1)]
        );
        // Power installed read CartBR $8000-$FFFF and the two write windows.
        assert_eq!(
            p[4..].to_vec(),
            vec![
                install_r(HANDLER_CART_BR, 0x8000, 0xFFFF),
                install_w(HANDLER_F05_M27_WRITE_A, 0x8001, 0xFFFF),
                install_w(HANDLER_F05_M27_WRITE_B, 0x8000, 0x8000),
            ]
        );
    }

    #[test]
    fn m27_chr16k_sync_uses_setchr8() {
        let mut s = spec(27);
        s.chr_kb = 16;
        let mut m = F05::new(s).unwrap();
        let p = power(&mut m);
        assert_eq!(p[..3].to_vec(), vec![prg32(0), chr8(0), mirror(MI_0)]);
        let w = write(&mut m, 0x8000, 1);
        assert_eq!(w, vec![prg32(0), chr8(1), mirror(MI_0 + 1)]);
    }

    #[test]
    fn m27_write_a_stores_the_address_and_write_b_the_value() {
        let mut m = mk(27);
        let mut p = Plan::new();
        m.write_into(0xABCD, 0x99, &mut p).unwrap();
        assert_eq!(m.latche16(), 0xABCD);
        let mut l = [0u8; 2];
        l.copy_from_slice(unsafe { core::slice::from_raw_parts(m.c0, 2) });
        assert_eq!(l, [0xCD, 0xAB], "LATC is uint16 LE");
        let mut p2 = Plan::new();
        m.write_into(0x8000, 0x12, &mut p2).unwrap();
        assert_eq!(m.latche16(), 0x0012, "write B stores the value");
        assert_eq!(
            m.write_into(0x7FFF, 0, &mut p2).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m36_mirror_cases_latche_sync_and_window_end() {
        let mut m = mk(36);
        assert_eq!(
            power(&mut m)[..2].to_vec(),
            vec![prg32(0), chr8(0)],
            "power syncs latche=0"
        );
        // case 0 ((A >> 12) & 7 == 0) selects MI_V before the latch sync.
        let w = write(&mut m, 0x8000, 0x12);
        assert_eq!(w, vec![mirror(MI_V), prg32(1), chr8(2)]);
        // case 4 (A in $C000-$CFFF) selects MI_H.
        let w = write(&mut m, 0xC000, 0x34);
        assert_eq!(w, vec![mirror(MI_H), prg32(3), chr8(4)]);
        // Other windows do not touch the mirror.
        let w = write(&mut m, 0xD123, 0xF1);
        assert_eq!(w, vec![prg32(0xF), chr8(1)]);
        let w = write(&mut m, 0xFFFE, 0x05);
        assert_eq!(w, vec![prg32(0), chr8(5)]);
        // $FFFF is outside the write window (legacy upper bound 0xFFFE).
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0xFFFF, 0xAA, &mut p).err(),
            Some(MapperError::BadSpec)
        );
        assert_eq!(rd(m.c1), 0, "MIRR cell holds MI_H after case 4");
    }

    #[test]
    fn m41_write0_uses_address_even_fields_and_write1_gates_on_bit2() {
        let mut m = mk(41);
        assert_eq!(
            power(&mut m)[..3].to_vec(),
            vec![prg32(0), chr8(0), mirror(0)],
            "mirror static starts at 0"
        );
        // Write0 consumes A (not V): A=$6000 -> mainreg 0, mirror 1, chr high 0.
        let w = write(&mut m, 0x6000, 0x99);
        assert_eq!(w, vec![prg32(0), chr8(0), mirror(1)]);
        // Upper bound $67FF -> mainreg 0xFF, mirror 0, chrreg 0xC.
        let w = write(&mut m, 0x67FF, 0x00);
        assert_eq!(w, vec![prg32(7), chr8(0xC), mirror(0)]);
        // Write1 with mainreg bit2 set updates the low 2 CHR bits from A & 3.
        let w = write(&mut m, 0x8002, 0x00);
        assert_eq!(w, vec![prg32(7), chr8(0xE), mirror(0)]);
        // mainreg bit2 clear (A=$6100 -> mainreg 0) -> Write1 is a no-op.
        let w = write(&mut m, 0x6100, 0x00);
        assert_eq!(w, vec![prg32(0), chr8(2), mirror(1)]);
        let w = write(&mut m, 0x8001, 0x00);
        assert!(w.is_empty(), "mainreg & 4 == 0 leaves chrreg untouched");
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0x6800, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m46_sync_and_reset_clear_both_registers() {
        let mut m = mk(46);
        let p = power(&mut m);
        assert_eq!(p[..2].to_vec(), vec![prg32(0), chr8(0)]);
        assert_eq!(
            p[2..].to_vec(),
            vec![
                install_r(HANDLER_CART_BR, 0x8000, 0xFFFF),
                install_w(HANDLER_F05_M46_WRITE0, 0x6000, 0x7FFF),
                install_w(HANDLER_F05_M46_WRITE1, 0x8000, 0xFFFF),
            ]
        );
        let w = write(&mut m, 0x6000, 0x21);
        assert_eq!(w, vec![prg32(2), chr8(0x10)]);
        let w = write(&mut m, 0x7FFF, 0x0F);
        assert_eq!(w, vec![prg32(0x1E), chr8(0)]);
        let w = write(&mut m, 0x8000, 0x51);
        assert_eq!(w, vec![prg32(0x1F), chr8(5)]);
        let w = write(&mut m, 0xFFFF, 0xF7);
        assert_eq!(w, vec![prg32(0x1F), chr8(7)]);
        let r = reset(&mut m);
        assert_eq!(r, vec![prg32(0), chr8(0)]);
        assert_eq!(rd(m.c0), 0);
        assert_eq!(rd(m.c1), 0);
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0x5FFF, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m51_mode_and_bank_branches_mirror_and_reset() {
        let mut m = mk(51);
        let p = power(&mut m);
        assert_eq!(
            p[..5].to_vec(),
            vec![
                prg8(0x6000, 0x23),
                prg16(0x8000, 0),
                prg16(0xC000, 1),
                mirror(MI_V),
                chr8(0),
            ]
        );
        let w = write(&mut m, 0x6000, 0x12);
        assert_eq!(
            w,
            vec![
                prg8(0x6000, 0x23),
                prg16(0x8000, 0),
                prg16(0xC000, 1),
                mirror(MI_H),
                chr8(0),
            ]
        );
        // $8000 (address bit 14 clear): bank = 5, mode stays 0x12.
        let w = write(&mut m, 0x8000, 0x05);
        assert_eq!(
            w,
            vec![
                prg8(0x6000, 0x37),
                prg16(0x8000, 10),
                prg16(0xC000, 11),
                mirror(MI_H),
                chr8(0),
            ]
        );
        // $C000 (bit 14 set): bank 0xB, mode = (mode & 2) | (V & 0x10) = 2.
        let w = write(&mut m, 0xC000, 0x0B);
        assert_eq!(
            w,
            vec![
                prg8(0x6000, 0x2F),
                prg16(0x8000, 0x16),
                prg16(0xC000, 0x17),
                mirror(MI_V),
                chr8(0),
            ]
        );
        // $FFFF: bank = 0x15 & 0xF = 5, mode = 2 | 0x10 = 0x12 -> MI_H.
        let w = write(&mut m, 0xFFFF, 0x15);
        assert_eq!(
            w,
            vec![
                prg8(0x6000, 0x37),
                prg16(0x8000, 10),
                prg16(0xC000, 11),
                mirror(MI_H),
                chr8(0),
            ]
        );
        // Mode write masks with 0x12: V=0x01 -> mode 0 (the else branch).
        let w = write(&mut m, 0x6000, 0x01);
        assert_eq!(
            w,
            vec![
                prg8(0x6000, 0x3F),
                prg16(0x8000, 0x0A),
                prg16(0xC000, 0x0F),
                mirror(MI_V),
                chr8(0),
            ]
        );
        // Reset restores bank = 0, mode = 2 -> the power sync.
        assert_eq!(
            reset(&mut m),
            vec![
                prg8(0x6000, 0x23),
                prg16(0x8000, 0),
                prg16(0xC000, 1),
                mirror(MI_V),
                chr8(0),
            ]
        );
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0x5FFF, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m53_single_chip_sync_all_branches() {
        let mut m = mk(53);
        let p = power(&mut m);
        assert_eq!(
            p,
            vec![
                install_w(HANDLER_F05_M53_WRITE_LO, 0x6000, 0x7FFF),
                install_w(HANDLER_F05_M53_WRITE_HI, 0x8000, 0xFFFF),
                install_r(HANDLER_CART_BR, 0x6000, 0xFFFF),
                chr8(0),
                prg8(0x6000, 0x13),
                prg32(0),
                mirror(1),
            ]
        );
        // cmd0 = 0x07 (bit 4 clear): setprg16 branch not taken.
        let w = write(&mut m, 0x6000, 0x07);
        assert_eq!(
            w,
            vec![chr8(0), prg8(0x6000, 0x83), prg32(0), mirror(1)]
        );
        // cmd1 write alone re-syncs with the same result (cmd0 bit4 clear).
        let w = write(&mut m, 0x8000, 0x02);
        assert_eq!(
            w,
            vec![chr8(0), prg8(0x6000, 0x83), prg32(0), mirror(1)]
        );
        // cmd0 = 0x30 (bit 4 set): setprg16 branch, bank +2.
        let w = write(&mut m, 0x6000, 0x30);
        assert_eq!(
            w,
            vec![
                chr8(0),
                prg8(0x6000, 0x13),
                prg16(0x8000, 4),
                prg16(0xC000, 9),
                mirror(0),
            ]
        );
        // Write lo is ignored while cmd0 bit 4 is set.
        let w = write(&mut m, 0x6000, 0x52);
        assert!(w.is_empty());
        let w = write(&mut m, 0x8000, 0x05);
        assert_eq!(
            w,
            vec![
                chr8(0),
                prg8(0x6000, 0x13),
                prg16(0x8000, 7),
                prg16(0xC000, 9),
                mirror(0),
            ]
        );
        assert_eq!(reset(&mut m)[0], chr8(0));
    }

    #[test]
    fn m53_chip1_and_chip4_branches_follow_the_spec_flags() {
        let make = |c1: u8, c4: u8| {
            let mut s = spec(53);
            s.split_prg_chip = c1;
            s._pad2 = c4;
            F05::new(s).unwrap()
        };
        // chip1 only, cmd0 = 0x07 -> setprg8r chip 1 bank 0x3F.
        let mut m = make(1, 0);
        {
            wr(m.c0, 0x07);
            wr(m.c1, 0x02);
        }
        assert_eq!(
            resync(&m),
            vec![
                chr8(0),
                (OpKind::SetPrg8r as u8, 1, 0x6000, 0x3F),
                prg32(0),
                mirror(1),
            ]
        );
        // chip4 only -> the non-chip1 setprg8 path plus setprg32r chip 4.
        let mut m4 = make(0, 1);
        {
            wr(m4.c0, 0x07);
            wr(m4.c1, 0x02);
        }
        assert_eq!(
            resync(&m4),
            vec![
                chr8(0),
                prg8(0x6000, 0x83),
                (OpKind::SetPrg32r as u8, 4, 0x8000, 0),
                mirror(1),
            ]
        );
        // default (no chips) keeps the +4 / setprg32 chain.
        let m0 = make(0, 0);
        assert_eq!(
            resync(&m0),
            vec![chr8(0), prg8(0x6000, 0x13), prg32(0), mirror(1)]
        );
        // chip1 + chip4, cmd0 = 0x30 bit4 set: setprg8r + two setprg16r.
        let mut mb = make(1, 1);
        {
            wr(mb.c0, 0x30);
            wr(mb.c1, 0x02);
        }
        assert_eq!(
            resync(&mb),
            vec![
                chr8(0),
                (OpKind::SetPrg8r as u8, 0, 0x6000, 0x0F),
                (OpKind::SetPrg16r as u8, 0, 0x8000, 2),
                (OpKind::SetPrg16r as u8, 0, 0xC000, 7),
                mirror(0),
            ]
        );
        // chip1 + chip4, cmd0 = 0x27 -> chip 1 in setprg8r, and chip4 32K.
        {
            wr(mb.c0, 0x27);
            wr(mb.c1, 0x03);
        }
        assert_eq!(
            resync(&mb),
            vec![
                chr8(0),
                (OpKind::SetPrg8r as u8, 1, 0x6000, 0x3F),
                (OpKind::SetPrg32r as u8, 4, 0x8000, 0),
                mirror(0),
            ]
        );
        // chip bits 0xC -> chip 3 (the legacy formula can name chips > 1).
        {
            wr(mb.c0, 0x2F);
            wr(mb.c1, 0x01);
        }
        assert_eq!(
            resync(&mb)[1],
            (OpKind::SetPrg8r as u8, 3, 0x6000, 0x3F)
        );
    }

    #[test]
    fn m57_sync_reset_cycles_dpsw_and_write_decodes_address() {
        let mut m = mk(57);
        let p = power(&mut m);
        assert_eq!(
            p,
            vec![
                install_r(HANDLER_CART_BR, 0x8000, 0xFFFF),
                install_w(HANDLER_F05_M57_WRITE, 0x8000, 0xFFFF),
                install_r(HANDLER_F05_M57_READ, 0x6000, 0x6000),
                prg16(0x8000, 0),
                prg16(0xC000, 0),
                mirror(0),
                chr8(0),
            ]
        );
        // (A & 0x8800) == 0x8800 -> PRG register; otherwise CHR register.
        let w = write(&mut m, 0x8000, 0x1F);
        assert_eq!(
            w,
            vec![prg16(0x8000, 0), prg16(0xC000, 0), mirror(0), chr8(3)]
        );
        let w = write(&mut m, 0x8800, 0x20);
        assert_eq!(
            w,
            vec![prg16(0x8000, 1), prg16(0xC000, 1), mirror(0), chr8(3)]
        );
        let w = write(&mut m, 0x8FFF, 0x9D);
        assert_eq!(
            w,
            vec![prg32(2), mirror(1), chr8(0x0F)],
            "prg bit 0x80 selects setprg32; chr8 merges chr/ prg low bits"
        );
        let w = write(&mut m, 0xA000, 0x02);
        assert_eq!(w, vec![prg32(2), mirror(1), chr8(0x0F)]);
        let w = write(&mut m, 0x87FF, 0x10);
        assert_eq!(w, vec![prg32(2), mirror(1), chr8(0x0D)]);
        assert_eq!(rd(m.c1), 0x9D);
        assert_eq!(rd(m.c2), 0x10);
        // Reset advances hrd_flag mod 4 with no Sync ops.
        for want in [1u8, 2, 3, 0] {
            assert!(reset(&mut m).is_empty());
            assert_eq!(rd(m.c0), want);
        }
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0x7FFF, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn m170_write_masks_and_reset_is_a_noop() {
        let mut m = mk(170);
        let p = power(&mut m);
        assert_eq!(
            p,
            vec![
                prg16(0x8000, 0),
                prg16(0xC000, 0xFFFF_FFFF),
                chr8(0),
                install_w(HANDLER_F05_M170_WRITE, 0x6502, 0x6502),
                install_w(HANDLER_F05_M170_WRITE, 0x7000, 0x7000),
                install_r(HANDLER_F05_M170_READ, 0x7001, 0x7001),
                install_r(HANDLER_F05_M170_READ, 0x7777, 0x7777),
                install_r(HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );
        // reg = (V << 1) & 0x80: only V bit 6 reaches bit 7.
        let w = write(&mut m, 0x6502, 0x41);
        assert!(w.is_empty(), "write does not sync");
        assert_eq!(rd(m.c0), 0x80);
        write(&mut m, 0x7000, 0x3F);
        assert_eq!(rd(m.c0), 0x00);
        write(&mut m, 0x6502, 0x40);
        assert_eq!(rd(m.c0), 0x80);
        write(&mut m, 0x7000, 0xBF);
        assert_eq!(rd(m.c0), 0x00);
        write(&mut m, 0x6502, 0x00);
        assert_eq!(rd(m.c0), 0x00);
        // No legacy Reset: Rust reset emits nothing and leaves the register.
        write(&mut m, 0x6502, 0x40);
        assert!(reset(&mut m).is_empty());
        assert_eq!(rd(m.c0), 0x80);
        let mut p = Plan::new();
        assert_eq!(
            m.write_into(0x6503, 0x40, &mut p).err(),
            Some(MapperError::BadSpec)
        );
        assert_eq!(
            m.write_into(0x7001, 0x40, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn cells_order_tags_and_lengths_match_the_legacy_state_regs() {
        let expect: [(u32, &[(&[u8], u32)]); 8] = [
            (27, &[(b"LATC\0", 2)]),
            (36, &[(b"LATC\0", 1), (b"MIRR\0", 1)]),
            (41, &[(b"MREG\0", 1), (b"CREG\0", 1), (b"MIRR\0", 1)]),
            (46, &[(b"REG0\0", 1), (b"REG1\0", 1)]),
            (51, &[(b"BANK\0", 1), (b"MODE\0", 1)]),
            (53, &[(b"L1\0", 1), (b"L2\0", 1)]),
            (57, &[(b"DPSW\0", 1), (b"PRG\0", 1), (b"CHR\0", 1)]),
            (170, &[(b"REGS\0", 1)]),
        ];
        for (board, tags) in expect {
            let mut m = mk(board);
            let table = m.cells.build_ffi();
            assert_eq!(table.len(), tags.len(), "board {board} cell count");
            for (i, (tag, len)) in tags.iter().enumerate() {
                // Compare tag C strings.
                let raw = unsafe { core::ffi::CStr::from_ptr(table[i].tag) };
                assert_eq!(raw.to_bytes(), &tag[..tag.len() - 1], "board {board} cell {i}");
                assert_eq!(table[i].len, *len, "board {board} cell {i} len");
            }
        }
    }

    #[test]
    fn cells_are_the_live_state_the_savestate_writes() {
        // 27: LATC is the 2-byte LE address latch.
        let mut m27 = mk(27);
        write(&mut m27, 0xABCD, 0x11);
        let table = m27.cells.build_ffi();
        assert_eq!(unsafe { *table[0].ptr }, 0xCD);
        assert_eq!(unsafe { *table[0].ptr.add(1) }, 0xAB);
        // 36: LATC and MIRR reflect the last write.
        let mut m36 = mk(36);
        write(&mut m36, 0xC000, 0x34);
        let table = m36.cells.build_ffi();
        assert_eq!(unsafe { *table[0].ptr }, 0x34);
        assert_eq!(unsafe { *table[1].ptr }, 0);
        // 57: DPSW advances on reset.
        let mut m57 = mk(57);
        reset(&mut m57);
        let table = m57.cells.build_ffi();
        assert_eq!(unsafe { *table[0].ptr }, 1);
        // 170: REGS holds the masked bit.
        let mut m170 = mk(170);
        write(&mut m170, 0x7000, 0x40);
        let table = m170.cells.build_ffi();
        assert_eq!(unsafe { *table[0].ptr }, 0x80);
    }

    #[test]
    fn power_installs_the_legacy_handler_windows_for_all_eight_boards() {
        let cases: [(u32, &[(u8, u8, u32, u32)]); 8] = [
            (
                27,
                &[
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M27_WRITE_A, 0x8001, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M27_WRITE_B, 0x8000, 0x8000),
                ],
            ),
            (
                36,
                &[
                    (OpKind::InstallRead as u8, HANDLER_F05_M36_READ, 0x4100, 0x4100),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M36_WRITE, 0x8000, 0xFFFE),
                ],
            ),
            (
                41,
                &[
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M41_WRITE0, 0x6000, 0x67FF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M41_WRITE1, 0x8000, 0xFFFF),
                ],
            ),
            (
                46,
                &[
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M46_WRITE0, 0x6000, 0x7FFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M46_WRITE1, 0x8000, 0xFFFF),
                ],
            ),
            (
                51,
                &[
                    (OpKind::InstallWrite as u8, HANDLER_F05_M51_WRITE_MODE, 0x6000, 0x7FFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M51_WRITE_BANK, 0x8000, 0xFFFF),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                ],
            ),
            (
                53,
                &[
                    (OpKind::InstallWrite as u8, HANDLER_F05_M53_WRITE_LO, 0x6000, 0x7FFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M53_WRITE_HI, 0x8000, 0xFFFF),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                ],
            ),
            (
                57,
                &[
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M57_WRITE, 0x8000, 0xFFFF),
                    (OpKind::InstallRead as u8, HANDLER_F05_M57_READ, 0x6000, 0x6000),
                ],
            ),
            (
                170,
                &[
                    (OpKind::InstallWrite as u8, HANDLER_F05_M170_WRITE, 0x6502, 0x6502),
                    (OpKind::InstallWrite as u8, HANDLER_F05_M170_WRITE, 0x7000, 0x7000),
                    (OpKind::InstallRead as u8, HANDLER_F05_M170_READ, 0x7001, 0x7001),
                    (OpKind::InstallRead as u8, HANDLER_F05_M170_READ, 0x7777, 0x7777),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                ],
            ),
        ];
        for (board, installs) in cases {
            let mut m = mk(board);
            let p = power(&mut m);
            let got: Vec<(u8, u8, u32, u32)> = p
                .iter()
                .copied()
                .filter(|o| {
                    o.0 == OpKind::InstallRead as u8 || o.0 == OpKind::InstallWrite as u8
                })
                .collect();
            assert_eq!(got.as_slice(), installs, "board {board} power handler installs");
        }
    }

    #[test]
    fn resync_reapplies_each_boards_sync_without_touching_handlers() {
        // 27 latch=1 (chr8 scene) -> 4 sync ops.
        let mut m27 = mk(27);
        write(&mut m27, 0x8000, 1);
        assert_eq!(
            resync(&m27),
            vec![prg32(0), chr4(0x0000, 1), chr4(0x1000, 1), mirror(MI_0 + 1)]
        );
        // 41 registers preset directly.
        let mut m41 = mk(41);
        {
            wr(m41.c0, 0x85);
            wr(m41.c1, 0x0A);
            wr(m41.c2, 1);
        }
        assert_eq!(
            resync(&m41),
            vec![prg32(5), chr8(0x0A), mirror(1)]
        );
        // 46 reg0/reg1 preset.
        let mut m46 = mk(46);
        {
            wr(m46.c0, 0x35);
            wr(m46.c1, 0x61);
        }
        assert_eq!(resync(&m46), vec![prg32(0x0B), chr8(0x1E)]);
        // 51 bank/mode preset (mode bit1 set).
        let mut m51 = mk(51);
        {
            wr(m51.c0, 0x0A);
            wr(m51.c1, 0x12);
        }
        assert_eq!(
            resync(&m51),
            vec![
                prg8(0x6000, 0x2B),
                prg16(0x8000, 0x14),
                prg16(0xC000, 0x15),
                mirror(MI_H),
                chr8(0),
            ]
        );
        // 170 sync is constant.
        let m170 = mk(170);
        assert_eq!(
            resync(&m170),
            vec![prg16(0x8000, 0), prg16(0xC000, 0xFFFF_FFFF), chr8(0)]
        );
    }
}
