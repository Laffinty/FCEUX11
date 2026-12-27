//! Mapper 90 (HUMMER/JY BOARD) on the Rust backend (P2-1).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! P2-0 D3 = A: only mapper 90 moves here; mapper 209 / 211 stay on the C++
//! backend in src/boards/90.cpp.  UNIF TEK90 shares the Mapper90_Init entry
//! and therefore runs through this module too.
//!
//! The state machine is a line-by-line port of the legacy mapper 90 body
//! (src/boards/90.cpp with is209 = is211 = 0):
//!
//! * 8 write windows: $5000-$5FFF (multiplier / regie), $8000-$8FF0 (PRG
//!   bank registers), $9000-$9FFF and $A000-$AFFF (CHR low / high),
//!   $B000-$BFFF (16-bit nametable registers), $C000-$CFFF (IRQ registers),
//!   $D000-$D5FF (tkcom mode registers) and $E000-$FFFF (dummy);
//! * 2 read windows: $5000-$5FFF (M90TekRead, computed in the C++ thin
//!   shell from the MUL / REGI / TEKR cells) and $6000-$FFFF (CartBR);
//! * one CPU tick hook (CPUWrap: IRQMode & 3 == 0 clocks cycles counters);
//! * one second-scanline hook (SLWrap: IRQMode & 3 == 1 clocks 8 counters);
//! * one full-address PPU hook (M90PPU: IRQMode & 3 == 2 clocks twice when
//!   the address changes; board 90 always sets chr[0] = 0, chr[1] = 4);
//! * reset (togglie: advance tekker, clear tkcom, prgb = 0xFF, re-sync PRG
//!   and CHR, no mira);
//! * state restore (M90Restore: tekprom + tekvrom + mira).
//!
//! The 18 savestate chunks mirror legacy Tek_StateRegs exactly, in order:
//! IRQM, IRQP, IRQR, IRQC, IRQX, IRQA (1 each), MUL (2), REGI (1),
//! TKCO (4), PRGB (4), CLTC (2), CHRL (4 exposed / 8 backing), CHRH (8),
//! NMS0..NMS3 (2 each), TEKR (1).
//!
//! Legacy parity notes:
//!
//! * CHRL exposes only the first 4 of the 8 chrlow bytes (legacy AddExState
//!   length is 4), while tekvrom in 2K / 1K mode reads chrlow[0..8).  The
//!   cell therefore uses StateCells::add_view(tag, 4, 8): the savestate
//!   writes 4 bytes and the backing buffer still holds 8.
//! * The legacy names[] entries are registered with FCEUSTATE_RLSB; on the
//!   little-endian hosts this emulator targets, the savestate stores the
//!   native little-endian bytes of the uint16.  The NMS cells therefore hold
//!   the little-endian encoding and names are read/written with from_le_bytes
//!   / to_le_bytes (matching the legacy savestate bytes byte for byte).
//! * power() does NOT reset the IRQ registers, chr[2] (CLTC) or lastread in
//!   legacy: they are file-scope statics that keep their value across loads
//!   and reset.  A fresh Rust context starts them at zero.  Within one load
//!   the behaviour is identical (the probe pins it); the cross-load
//!   retention of legacy statics is the one deliberate difference (recorded
//!   in the P2-1 delivery note).
//! * power() does not call mira() (legacy M90Power does not); reset() does
//!   not call mira() either (legacy togglie does not).

use crate::core::{MapperError, MapperSpec};
use crate::events::{EVENT_PPU_FULL, EVENT_SCANLINE2};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_M90_CHRHI_WRITE, HANDLER_M90_CHRLOW_WRITE,
    HANDLER_M90_DUMMY_WRITE, HANDLER_M90_IRQ_WRITE, HANDLER_M90_MODE_WRITE, HANDLER_M90_NT_WRITE,
    HANDLER_M90_PRG_WRITE, HANDLER_M90_TEK_READ, HANDLER_M90_TEK_WRITE,
};
use crate::state_cells::StateCells;

/// The only iNES board this module owns (P2-0 D3 = A).
pub const BOARD_M90: u32 = 90;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Whether the ABI spec's board is the one this module owns.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M90
}

/// Family view of the ABI spec.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct M90Spec {
    pub mapper_number: u32,
    pub mirror: u32,
    pub battery: u8,
    pub wram_size_hdr: i32,
    pub bat_wram_hdr: i32,
    /// CHR chip 0 size in KiB (from the engine's SetupCartCHRMapping).
    pub chr_kb: u32,
}

/// MI_H = 0, MI_V = 1, MI_0 = 2, MI_1 = 3 (cart_class.h MirrorMode).
const MI_H: u32 = 0;
const MI_V: u32 = 1;
const MI_0: u32 = 2;
const MI_1: u32 = 3;

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same M90 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay inside the cell they own (bounded by the
    // accessor masks / backing capacities).
    unsafe { p.add(i) }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

/// Mapper 90 state machine.
pub struct M90 {
    spec: M90Spec,
    cells: StateCells,
    irqm: *mut u8,
    irqp: *mut u8,
    irqr: *mut u8,
    irqc: *mut u8,
    irqx: *mut u8,
    irqa: *mut u8,
    mul: *mut u8,
    regi: *mut u8,
    tkco: *mut u8,
    prgb: *mut u8,
    cltc: *mut u8,
    chrl: *mut u8,
    chrh: *mut u8,
    nms: [*mut u8; 4],
    tekr: *mut u8,
    /// CHRmask1[0] = (chr_size >> 10) - 1 with the legacy size-0 clamp.
    /// Board 90 never uses it (mira takes the mirror branch); kept so the
    /// spec's chr_kb field has the documented parity formula and future
    /// 209/211 work can share the module.
    chr_mask1: u32,
    /// Legacy file-static lastread (runtime only, never saved).
    lastread: u32,
}

impl M90 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if spec.board != BOARD_M90 {
            return Err(MapperError::BadSpec);
        }
        let fam = M90Spec {
            mapper_number: spec.mapper_number,
            mirror: spec.mirror,
            battery: spec.battery,
            wram_size_hdr: spec.wram_size_hdr,
            bat_wram_hdr: spec.bat_wram_hdr,
            chr_kb: spec.chr_kb,
        };
        let chr_mask1 = if fam.chr_kb == 0 { 0 } else { fam.chr_kb - 1 };
        let mut cells = StateCells::new();
        // Exact legacy Tek_StateRegs order and lengths (90.cpp:59-78).
        let irqm = add_cell(&mut cells, b"IRQM\0", 1)?;
        let irqp = add_cell(&mut cells, b"IRQP\0", 1)?;
        let irqr = add_cell(&mut cells, b"IRQR\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        let irqx = add_cell(&mut cells, b"IRQX\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let mul = add_cell(&mut cells, b"MUL\0", 2)?;
        let regi = add_cell(&mut cells, b"REGI\0", 1)?;
        let tkco = add_cell(&mut cells, b"TKCO\0", 4)?;
        let prgb = add_cell(&mut cells, b"PRGB\0", 4)?;
        let cltc = add_cell(&mut cells, b"CLTC\0", 2)?;
        // Legacy AddExState length is 4; tekvrom reads chrlow[0..8).
        let chrl = cells
            .add_view(b"CHRL\0", 4, 8)
            .map_err(|_| MapperError::BadSpec)?;
        let chrh = add_cell(&mut cells, b"CHRH\0", 8)?;
        let nms = [
            add_cell(&mut cells, b"NMS0\0", 2)?,
            add_cell(&mut cells, b"NMS1\0", 2)?,
            add_cell(&mut cells, b"NMS2\0", 2)?,
            add_cell(&mut cells, b"NMS3\0", 2)?,
        ];
        let tekr = add_cell(&mut cells, b"TEKR\0", 1)?;
        Ok(Self {
            spec: fam,
            cells,
            irqm,
            irqp,
            irqr,
            irqc,
            irqx,
            irqa,
            mul,
            regi,
            tkco,
            prgb,
            cltc,
            chrl,
            chrh,
            nms,
            tekr,
            chr_mask1,
            lastread: 0,
        })
    }

    pub fn spec(&self) -> &M90Spec {
        &self.spec
    }

    pub fn chr_mask1(&self) -> u32 {
        self.chr_mask1
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    // ---- raw cell accessors ------------------------------------------------

    fn tkcom(&self, i: usize) -> u8 {
        rd(off(self.tkco, i & 3))
    }

    fn prgb(&self, i: usize) -> u8 {
        rd(off(self.prgb, i & 3))
    }

    fn chrlow(&self, i: usize) -> u8 {
        // The backing buffer holds 8 bytes (exposed length 4).
        rd(off(self.chrl, i & 7))
    }

    fn chrhigh(&self, i: usize) -> u8 {
        rd(off(self.chrh, i & 7))
    }

    fn chr(&self, i: usize) -> u8 {
        rd(off(self.cltc, i & 1))
    }

    fn names(&self, i: usize) -> u16 {
        let p = self.nms[i & 3];
        let lo = rd(p);
        // SAFETY: every NMS cell is 2 bytes wide.
        let hi = rd(unsafe { p.add(1) });
        u16::from_le_bytes([lo, hi])
    }

    fn set_names(&mut self, i: usize, v: u16) {
        let p = self.nms[i & 3];
        let bytes = v.to_le_bytes();
        wr(p, bytes[0]);
        // SAFETY: every NMS cell is 2 bytes wide.
        wr(unsafe { p.add(1) }, bytes[1]);
    }

    fn chr_word(&self, i: usize) -> u32 {
        (self.chrlow(i) as u32) | ((self.chrhigh(i) as u32) << 8)
    }

    // ---- legacy mira() / tekprom() / tekvrom() -----------------------------

    pub fn mira(&self, plan: &mut Plan) -> Result<(), MapperError> {
        // Board 90 (is209 == is211 == 0): the legacy else branch.
        match self.tkcom(1) & 3 {
            0 => emit(plan, OpKind::SetMirror, 0, MI_V, 0)?,
            1 => emit(plan, OpKind::SetMirror, 0, MI_H, 0)?,
            2 => emit(plan, OpKind::SetMirror, 0, MI_0, 0)?,
            3 => emit(plan, OpKind::SetMirror, 0, MI_1, 0)?,
            _ => {}
        }
        Ok(())
    }

    pub fn tekprom(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let tk0 = self.tkcom(0);
        let tk3 = self.tkcom(3);
        let bankmode = ((tk3 & 6) as u32) << 5;
        let bit7 = (tk0 & 0x80) != 0;
        match tk0 & 7 {
            0 => {
                if bit7 {
                    let bank = ((((self.prgb(3) as u32) << 2) + 3) & 0x3F) | bankmode;
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, bank)?;
                }
                emit(
                    plan,
                    OpKind::SetPrg32,
                    0,
                    0x8000,
                    0x0F | (((tk3 & 6) as u32) << 3),
                )?;
            }
            1 => {
                if bit7 {
                    let bank = ((((self.prgb(3) as u32) << 1) + 1) & 0x3F) | bankmode;
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, bank)?;
                }
                let base = ((tk3 & 6) as u32) << 4;
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0x8000,
                    ((self.prgb(1) & 0x1F) as u32) | base,
                )?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, 0x1F | base)?;
            }
            2 | 3 => {
                if bit7 {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x6000,
                        ((self.prgb(3) & 0x3F) as u32) | bankmode,
                    )?;
                }
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0x8000,
                    ((self.prgb(0) & 0x3F) as u32) | bankmode,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xA000,
                    ((self.prgb(1) & 0x3F) as u32) | bankmode,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xC000,
                    ((self.prgb(2) & 0x3F) as u32) | bankmode,
                )?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, 0x3F | bankmode)?;
            }
            4 => {
                if bit7 {
                    let bank = ((((self.prgb(3) as u32) << 2) + 3) & 0x3F) | bankmode;
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, bank)?;
                }
                emit(
                    plan,
                    OpKind::SetPrg32,
                    0,
                    0x8000,
                    ((self.prgb(3) & 0x0F) as u32) | (((tk3 & 6) as u32) << 3),
                )?;
            }
            5 => {
                if bit7 {
                    let bank = ((((self.prgb(3) as u32) << 1) + 1) & 0x3F) | bankmode;
                    emit(plan, OpKind::SetPrg8, 0, 0x6000, bank)?;
                }
                let base = ((tk3 & 6) as u32) << 4;
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0x8000,
                    ((self.prgb(1) & 0x1F) as u32) | base,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0xC000,
                    ((self.prgb(3) & 0x1F) as u32) | base,
                )?;
            }
            6 | 7 => {
                if bit7 {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x6000,
                        ((self.prgb(3) & 0x3F) as u32) | bankmode,
                    )?;
                }
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0x8000,
                    ((self.prgb(0) & 0x3F) as u32) | bankmode,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xA000,
                    ((self.prgb(1) & 0x3F) as u32) | bankmode,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xC000,
                    ((self.prgb(2) & 0x3F) as u32) | bankmode,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg8,
                    0,
                    0xE000,
                    ((self.prgb(3) & 0x3F) as u32) | bankmode,
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn tekvrom(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let tk0 = self.tkcom(0);
        let tk3 = self.tkcom(3);
        let mut bank: u32 = 0;
        let mut mask: u32 = 0xFFFF;
        if (tk3 & 0x20) == 0 {
            bank = ((tk3 & 1) as u32) | (((tk3 & 0x18) as u32) >> 2);
            match tk0 & 0x18 {
                0x00 => {
                    bank <<= 5;
                    mask = 0x1F;
                }
                0x08 => {
                    bank <<= 6;
                    mask = 0x3F;
                }
                0x10 => {
                    bank <<= 7;
                    mask = 0x7F;
                }
                0x18 => {
                    bank <<= 8;
                    mask = 0xFF;
                }
                _ => {}
            }
        }
        match tk0 & 0x18 {
            0x00 => {
                let v = (self.chr_word(0) & mask) | bank;
                emit(plan, OpKind::SetChr8, 0, 0, v)?;
            }
            0x08 => {
                // Legacy indexes chrlow[chr[0]] / chrlow[chr[1]]; the reachable
                // values are 0/2/4/6 for 90 (0/4) and 209, so & 7 is identical.
                let i0 = (self.chr(0) & 7) as usize;
                let i1 = (self.chr(1) & 7) as usize;
                let v0 = (self.chr_word(i0) & mask) | bank;
                let v1 = (self.chr_word(i1) & mask) | bank;
                emit(plan, OpKind::SetChr4, 0, 0x0000, v0)?;
                emit(plan, OpKind::SetChr4, 0, 0x1000, v1)?;
            }
            0x10 => {
                let mut x = 0usize;
                while x < 8 {
                    let v = (self.chr_word(x) & mask) | bank;
                    emit(plan, OpKind::SetChr2, 0, (x << 10) as u32, v)?;
                    x += 2;
                }
            }
            0x18 => {
                let mut x = 0usize;
                while x < 8 {
                    let v = (self.chr_word(x) & mask) | bank;
                    emit(plan, OpKind::SetChr1, 0, (x << 10) as u32, v)?;
                    x += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ---- phase entry points ------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_TEK_WRITE, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_PRG_WRITE, 0x8000, 0x8FF0)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_CHRLOW_WRITE, 0x9000, 0x9FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_CHRHI_WRITE, 0xA000, 0xAFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_NT_WRITE, 0xB000, 0xBFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_IRQ_WRITE, 0xC000, 0xCFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_MODE_WRITE, 0xD000, 0xD5FF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_M90_DUMMY_WRITE, 0xE000, 0xFFFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_M90_TEK_READ, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;

        wr(self.mul, 0xFF);
        // SAFETY: MUL is a 2-byte cell.
        wr(unsafe { self.mul.add(1) }, 0xFF);
        wr(self.regi, 0xFF);
        for i in 0..4 {
            wr(unsafe { self.tkco.add(i) }, 0);
            wr(unsafe { self.prgb.add(i) }, 0xFF);
        }
        for i in 0..8 {
            wr(unsafe { self.chrl.add(i) }, 0xFF);
            wr(unsafe { self.chrh.add(i) }, 0xFF);
        }
        for i in 0..4 {
            self.set_names(i, 0);
        }
        wr(self.tekr, 0);

        self.tekprom(plan)?;
        self.tekvrom(plan)?;
        Ok(())
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        let t = rd(self.tekr).wrapping_add(0x40) & 0xC0;
        wr(self.tekr, t);
        for i in 0..4 {
            wr(unsafe { self.tkco.add(i) }, 0);
            wr(unsafe { self.prgb.add(i) }, 0xFF);
        }
        self.tekprom(plan)?;
        self.tekvrom(plan)?;
        Ok(())
    }

    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.tekprom(plan)?;
        self.tekvrom(plan)?;
        self.mira(plan)?;
        Ok(())
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match addr {
            0x5000..=0x5FFF => {
                match addr & 0x5C03 {
                    0x5800 => wr(self.mul, val),
                    0x5801 => wr(unsafe { self.mul.add(1) }, val),
                    0x5803 => wr(self.regi, val),
                    _ => {}
                }
                Ok(())
            }
            0x8000..=0x8FF0 => {
                wr(unsafe { self.prgb.add((addr & 3) as usize) }, val);
                self.tekprom(plan)
            }
            0x9000..=0x9FFF => {
                wr(unsafe { self.chrl.add((addr & 7) as usize) }, val);
                self.tekvrom(plan)
            }
            0xA000..=0xAFFF => {
                wr(unsafe { self.chrh.add((addr & 7) as usize) }, val);
                self.tekvrom(plan)
            }
            0xB000..=0xBFFF => {
                let idx = (addr & 3) as usize;
                let cur = self.names(idx);
                let next = if (addr & 4) != 0 {
                    (cur & 0x00FF) | ((val as u16) << 8)
                } else {
                    (cur & 0xFF00) | (val as u16)
                };
                self.set_names(idx, next);
                self.mira(plan)
            }
            0xC000..=0xCFFF => {
                match addr & 7 {
                    0 => {
                        wr(self.irqa, val & 1);
                        if (val & 1) == 0 {
                            emit(plan, OpKind::IrqEnd, 1, 0, 0)?;
                        }
                    }
                    2 => {
                        wr(self.irqa, 0);
                        emit(plan, OpKind::IrqEnd, 1, 0, 0)?;
                    }
                    3 => wr(self.irqa, 1),
                    1 => wr(self.irqm, val),
                    4 => {
                        let x = rd(self.irqx);
                        wr(self.irqp, val ^ x);
                    }
                    5 => {
                        let x = rd(self.irqx);
                        wr(self.irqc, val ^ x);
                    }
                    6 => wr(self.irqx, val),
                    7 => wr(self.irqr, val),
                    _ => {}
                }
                Ok(())
            }
            0xD000..=0xD5FF => {
                wr(unsafe { self.tkco.add((addr & 3) as usize) }, val);
                self.tekprom(plan)?;
                self.tekvrom(plan)?;
                self.mira(plan)
            }
            0xE000..=0xFFFF => Ok(()),
            _ => Err(MapperError::BadSpec),
        }
    }

    // ---- IRQ counter (CCL / ClockCounter) ----------------------------------

    fn ccl(&self) -> bool {
        let mode = rd(self.irqm);
        if (mode >> 6) == 1 {
            let c = rd(self.irqc).wrapping_add(1);
            wr(self.irqc, c);
            if c == 0 && rd(self.irqa) != 0 {
                return true;
            }
        } else if (mode >> 6) == 2 {
            let c = rd(self.irqc).wrapping_sub(1);
            wr(self.irqc, c);
            if c == 0xFF && rd(self.irqa) != 0 {
                return true;
            }
        }
        false
    }

    fn clock_counter(&self) -> bool {
        let mode = rd(self.irqm);
        let premask: u8 = if (mode & 0x4) != 0 { 0x7 } else { 0xFF };
        if (mode >> 6) == 1 {
            let pre = rd(self.irqp).wrapping_add(1);
            wr(self.irqp, pre);
            if (pre & premask) == 0 {
                return self.ccl();
            }
        } else if (mode >> 6) == 2 {
            let pre = rd(self.irqp).wrapping_sub(1);
            wr(self.irqp, pre);
            if (pre & premask) == premask {
                return self.ccl();
            }
        }
        false
    }

    /// CPU tick hook (legacy CPUWrap).  Pure by construction (guard G13):
    /// count and IRQ decision only; no plan, no bus, no allocation.
    pub fn tick(&mut self, cycles: u32) -> bool {
        let mut raised = false;
        let mode = rd(self.irqm);
        if (mode & 3) == 0 && cycles > 0 {
            let premask: u8 = if (mode & 0x4) != 0 { 0x7 } else { 0xFF };
            let ud = mode >> 6;
            if ud == 1 {
                let irqa = rd(self.irqa) != 0;
                let mut pre = rd(self.irqp);
                let mut cnt = rd(self.irqc);
                let mut n = 0u32;
                while n < cycles {
                    pre = pre.wrapping_add(1);
                    if (pre & premask) == 0 {
                        cnt = cnt.wrapping_add(1);
                        if cnt == 0 && irqa {
                            raised = true;
                        }
                    }
                    n += 1;
                }
                wr(self.irqp, pre);
                wr(self.irqc, cnt);
            } else if ud == 2 {
                let irqa = rd(self.irqa) != 0;
                let mut pre = rd(self.irqp);
                let mut cnt = rd(self.irqc);
                let mut n = 0u32;
                while n < cycles {
                    pre = pre.wrapping_sub(1);
                    if (pre & premask) == premask {
                        cnt = cnt.wrapping_sub(1);
                        if cnt == 0xFF && irqa {
                            raised = true;
                        }
                    }
                    n += 1;
                }
                wr(self.irqp, pre);
                wr(self.irqc, cnt);
            }
        }
        raised
    }

    pub fn event_into(
        &mut self,
        kind: u32,
        a: u32,
        _b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_SCANLINE2 => {
                if (rd(self.irqm) & 3) == 1 {
                    let mut raised = false;
                    let mut i = 0;
                    while i < 8 {
                        if self.clock_counter() {
                            raised = true;
                        }
                        i += 1;
                    }
                    if raised {
                        emit(plan, OpKind::IrqBegin, 1, 0, 0)?;
                    }
                }
                Ok(())
            }
            EVENT_PPU_FULL => {
                let mut raised = false;
                if (rd(self.irqm) & 3) == 2 {
                    if self.lastread != a {
                        if self.clock_counter() {
                            raised = true;
                        }
                        if self.clock_counter() {
                            raised = true;
                        }
                    }
                    self.lastread = a;
                }
                // Legacy M90PPU is209 == 0 branch: every call sets these.
                wr(self.cltc, 0);
                wr(unsafe { self.cltc.add(1) }, 4);
                if raised {
                    emit(plan, OpKind::IrqBegin, 1, 0, 0)?;
                }
                Ok(())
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
    use crate::events::{EVENT_HBLANK, EVENT_PPU_CHR_READ};
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

    fn spec() -> MapperSpec {
        MapperSpec {
            board: 90,
            mapper_number: 90,
            prg_banks_16k: 32,
            chr_banks_8k: 32,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 512,
            chr_kb: 2048,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn b() -> M90 {
        M90::new(spec()).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn write(b: &mut M90, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.write_into(addr, val, &mut p).unwrap();
        ops(&p)
    }

    fn power(b: &mut M90) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.power_into(&mut p).unwrap();
        ops(&p)
    }

    fn cell_len(b: &M90, idx: usize) -> u32 {
        b.cells.len_at(idx).unwrap()
    }

    fn cell_cap(b: &M90, idx: usize) -> u32 {
        b.cells.capacity_at(idx).unwrap()
    }

    fn cell_tag(b: &M90, idx: usize) -> String {
        let t = b.cells.tag_at(idx).unwrap();
        String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
    }

    #[test]
    fn board_ownership_is_only_board_90() {
        assert_eq!(BOARD_M90, 90);
        assert!(owns_board(90));
        assert!(!owns_board(209), "mapper 209 stays legacy (P2-0 D3 = A)");
        assert!(!owns_board(211), "mapper 211 stays legacy (P2-0 D3 = A)");
        assert!(!owns_board(0));
        let mut s = spec();
        s.board = 209;
        assert_eq!(M90::new(s).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_tek_state_regs_order_and_lengths() {
        let m = b();
        let expected: [(&str, u32); 18] = [
            ("IRQM", 1),
            ("IRQP", 1),
            ("IRQR", 1),
            ("IRQC", 1),
            ("IRQX", 1),
            ("IRQA", 1),
            ("MUL", 2),
            ("REGI", 1),
            ("TKCO", 4),
            ("PRGB", 4),
            ("CLTC", 2),
            ("CHRL", 4),
            ("CHRH", 8),
            ("NMS0", 2),
            ("NMS1", 2),
            ("NMS2", 2),
            ("NMS3", 2),
            ("TEKR", 1),
        ];
        assert_eq!(m.cells.len(), expected.len());
        for (i, (tag, len)) in expected.iter().enumerate() {
            assert_eq!(cell_tag(&m, i), *tag, "cell {i} tag");
            assert_eq!(cell_len(&m, i), *len, "cell {tag} exposed length");
        }
        // CHRL exposes 4 bytes but owns 8 (chrlow[0..8) is used by tekvrom).
        assert_eq!(cell_cap(&m, 11), 8);
        assert_eq!(m.chr_mask1(), 2047);
        let mut zero = spec();
        zero.chr_kb = 0;
        assert_eq!(M90::new(zero).unwrap().chr_mask1(), 0);
    }

    #[test]
    fn power_plan_installs_every_window_and_initialises_the_mappings() {
        let mut m = b();
        let p = power(&mut m);
        // 8 write installs + 2 read installs + setprg32 + setchr8 = 12 ops.
        assert_eq!(p.len(), 12);
        let expected_installs: [(u8, u8, u32, u32); 8] = [
            (OpKind::InstallWrite as u8, HANDLER_M90_TEK_WRITE, 0x5000, 0x5FFF),
            (OpKind::InstallWrite as u8, HANDLER_M90_PRG_WRITE, 0x8000, 0x8FF0),
            (OpKind::InstallWrite as u8, HANDLER_M90_CHRLOW_WRITE, 0x9000, 0x9FFF),
            (OpKind::InstallWrite as u8, HANDLER_M90_CHRHI_WRITE, 0xA000, 0xAFFF),
            (OpKind::InstallWrite as u8, HANDLER_M90_NT_WRITE, 0xB000, 0xBFFF),
            (OpKind::InstallWrite as u8, HANDLER_M90_IRQ_WRITE, 0xC000, 0xCFFF),
            (OpKind::InstallWrite as u8, HANDLER_M90_MODE_WRITE, 0xD000, 0xD5FF),
            (OpKind::InstallWrite as u8, HANDLER_M90_DUMMY_WRITE, 0xE000, 0xFFFF),
        ];
        for (i, want) in expected_installs.iter().enumerate() {
            assert_eq!(p[i], *want, "write install {i}");
        }
        assert_eq!(p[8], (OpKind::InstallRead as u8, HANDLER_M90_TEK_READ, 0x5000, 0x5FFF));
        assert_eq!(p[9], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        // tkcom[0] = 0: setprg32($8000, 0x0F); tkcom[0]&0x18 == 0 and
        // chrlow/high[0] = 0xFF: setchr8((0xFFFF & 0x1F) | 0) = 0x1F.
        assert_eq!(p[10], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0F));
        assert_eq!(p[11], (OpKind::SetChr8 as u8, 0, 0, 0x1F));
        // Power does not call mira(); TEKR = 0, REGI = FF, MUL = FF FF.
        assert!(p.iter().all(|o| o.0 != OpKind::SetMirror as u8));
        assert_eq!(unsafe { *m.tekr }, 0);
        assert_eq!(cell_len(&m, 6), 2);
        assert_eq!(unsafe { *m.regi }, 0xFF);
        assert_eq!(unsafe { *m.mul }, 0xFF);
        assert_eq!(unsafe { *m.mul.add(1) }, 0xFF);
    }

    #[test]
    fn tek_register_writes_use_the_5c03_mask() {
        let mut m = b();
        let p = write(&mut m, 0x5800, 0x12);
        assert!(p.is_empty(), "register writes emit no mapping plan");
        write(&mut m, 0x5801, 0x34);
        write(&mut m, 0x5803, 0x77);
        assert_eq!(unsafe { *m.mul }, 0x12);
        assert_eq!(unsafe { *m.mul.add(1) }, 0x34);
        assert_eq!(unsafe { *m.regi }, 0x77);
        // (A & 0x5C03) == 0x5C00 / 0x5C03 / 0x5802 do not hit any case.
        write(&mut m, 0x5C00, 0xAA);
        write(&mut m, 0x5C03, 0x55);
        write(&mut m, 0x5802, 0x99);
        assert_eq!(unsafe { *m.mul }, 0x12);
        assert_eq!(unsafe { *m.regi }, 0x77);
    }

    #[test]
    fn tekprom_covers_every_branch_and_the_bit7_gate() {
        let mut m = b();
        // prgb = [0x05, 0x0A, 0x15, 0x2A].
        write(&mut m, 0x8000, 0x05);
        write(&mut m, 0x8001, 0x0A);
        write(&mut m, 0x8002, 0x15);
        write(&mut m, 0x8003, 0x2A);
        write(&mut m, 0x9000, 0x01); // chrlow[0] = 1
        write(&mut m, 0xA000, 0x00);

        // mode 0, bit7 on: 6000 + setprg32; chr 8K bank 1; mirror MI_V.
        let p = write(&mut m, 0xD000, 0x80);
        assert_eq!(
            &p[..3],
            &[
                (OpKind::SetPrg8 as u8, 0, 0x6000, 0x2B),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0F),
                (OpKind::SetChr8 as u8, 0, 0, 0x01),
            ]
        );
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, MI_V, 0));

        // mode 0, bit7 off: no 6000 op.
        let p = write(&mut m, 0xD000, 0x00);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0F));

        // mode 1: 6000 + two setprg16.
        let p = write(&mut m, 0xD000, 0x81);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x15));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0A));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x1F));

        // mode 2: 6000 + four setprg8 + fixed e000.
        let p = write(&mut m, 0xD000, 0x82);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x2A));
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x05));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x0A));
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x15));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x3F));

        // mode 3 is the same branch as mode 2.
        let p = write(&mut m, 0xD000, 0x83);
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x05));

        // mode 4: 6000 + setprg32 from prgb[3] & 0x0F.
        let p = write(&mut m, 0xD000, 0x84);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x2B));
        assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0A));

        // mode 5: 6000 + setprg16 with c000 from prgb[3].
        let p = write(&mut m, 0xD000, 0x85);
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0A));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x0A));

        // mode 6 / 7: e000 switches to prgb[3].
        let p = write(&mut m, 0xD000, 0x86);
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x2A));
        let p = write(&mut m, 0xD000, 0x87);
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x2A));

        // tkcom[3] & 6 bankmode: mode 2 + 0x02 -> bankmode 0x40.
        write(&mut m, 0xD000, 0x82);
        let p = write(&mut m, 0xD003, 0x02);
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x45));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x7F));
        // ... and tkcom[3] & 6 shifts setprg32 in modes 0 / 4.
        write(&mut m, 0xD000, 0x00);
        assert_eq!(
            write(&mut m, 0xD003, 0x02)[0],
            (OpKind::SetPrg32 as u8, 0, 0x8000, 0x1F)
        );
    }

    #[test]
    fn tekvrom_covers_all_four_modes_and_the_256k_switch() {
        let mut m = b();
        let lows = [0x01u8, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
        let highs = [0x00u8, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70];
        for i in 0..8 {
            write(&mut m, 0x9000 + i as u32, lows[i]);
            write(&mut m, 0xA000 + i as u32, highs[i]);
        }

        // 8K mode, tkcom[3] = 0: bank = 0; value = word(0) & 0x1F = 1.
        let p = write(&mut m, 0xD000, 0x80);
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0x01));

        // 8K mode, tkcom[3] = 1: bank = 1 << 5 = 0x20; mask 0x1F keeps low.
        write(&mut m, 0xD003, 0x01);
        let p = write(&mut m, 0xD000, 0x80);
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0x21));

        // 8K mode, tkcom[3] = 0x20 (256K switch): bank = 0, mask = 0xFFFF.
        write(&mut m, 0xD003, 0x20);
        let p = write(&mut m, 0xD000, 0x80);
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0x0001));

        // 4K mode uses chrlow[chr[0]] / chrlow[chr[1]]; before any PPU hook
        // both are 0 (legacy statics), so both halves use index 0.
        write(&mut m, 0xD003, 0x00);
        let p = write(&mut m, 0xD000, 0x88);
        let chr4: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr4 as u8).collect();
        assert_eq!(chr4.len(), 2);
        assert_eq!(*chr4[0], (OpKind::SetChr4 as u8, 0, 0x0000, 0x01));
        assert_eq!(*chr4[1], (OpKind::SetChr4 as u8, 0, 0x1000, 0x01));

        // After an EVENT_PPU_FULL call chr[1] becomes 4: the second half now
        // uses word(4) = 0x4005 & 0x3F = 0x05.
        let mut plan = Plan::new();
        m.event_into(EVENT_PPU_FULL, 0x2000, 0, &mut plan).unwrap();
        let p = write(&mut m, 0xD000, 0x88);
        let chr4: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr4 as u8).collect();
        assert_eq!(*chr4[1], (OpKind::SetChr4 as u8, 0, 0x1000, 0x05));
        assert_eq!(cell_len(&m, 10), 2, "CLTC stays 2 bytes wide");

        // 2K mode, tkcom[3] = 0x01: bank = 1 << 7 = 0x80; mask 0x7F.
        write(&mut m, 0xD003, 0x01);
        let p = write(&mut m, 0xD000, 0x90);
        let chr2: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr2 as u8).collect();
        assert_eq!(chr2.len(), 4);
        assert_eq!(*chr2[0], (OpKind::SetChr2 as u8, 0, 0x0000, 0x81));
        assert_eq!(*chr2[1], (OpKind::SetChr2 as u8, 0, 0x0800, 0x83));
        assert_eq!(*chr2[2], (OpKind::SetChr2 as u8, 0, 0x1000, 0x85));
        assert_eq!(*chr2[3], (OpKind::SetChr2 as u8, 0, 0x1800, 0x87));

        // 1K mode, tkcom[3] = 0x01: bank = 0x100; mask 0xFF.
        let p = write(&mut m, 0xD000, 0x98);
        let chr1: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr1 as u8).collect();
        assert_eq!(chr1.len(), 8);
        assert_eq!(*chr1[0], (OpKind::SetChr1 as u8, 0, 0x0000, 0x101));
        assert_eq!(*chr1[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x102));
        assert_eq!(*chr1[7], (OpKind::SetChr1 as u8, 0, 0x1C00, 0x108));

        // 1K mode, tkcom[3] = 0x1F: bits 0 / 3 / 4 give bank = 7 << 8 = 0x700.
        write(&mut m, 0xD003, 0x1F);
        let p = write(&mut m, 0xD000, 0x98);
        let chr1: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr1 as u8).collect();
        assert_eq!(*chr1[0], (OpKind::SetChr1 as u8, 0, 0x0000, 0x701));

        // 1K mode with tkcom[3] bit 5 set: bank = 0, mask 0xFFFF.
        write(&mut m, 0xD003, 0x20);
        let p = write(&mut m, 0xD000, 0x98);
        let chr1: Vec<_> = p.iter().filter(|o| o.0 == OpKind::SetChr1 as u8).collect();
        assert_eq!(*chr1[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x1002));
    }

    #[test]
    fn nt_writes_merge_16_bits_and_mira_selects_the_mirror() {
        let mut m = b();
        write(&mut m, 0xB000, 0x34);
        write(&mut m, 0xB004, 0x12);
        // names[0] = 0x1234, stored little-endian in the NMS0 cell.
        assert_eq!(m.names(0), 0x1234);
        assert_eq!(unsafe { *m.nms[0] }, 0x34);
        assert_eq!(unsafe { *m.nms[0].add(1) }, 0x12);
        // Address alias: A & 4 selects the high byte, A & 3 the register.
        write(&mut m, 0xB00C, 0x99);
        assert_eq!(m.names(0), 0x9934);

        for (tk1, want) in [(0u8, MI_V), (1, MI_H), (2, MI_0), (3, MI_1)] {
            write(&mut m, 0xD001, tk1);
            let p = write(&mut m, 0xB000, 0x00);
            assert_eq!(p[0], (OpKind::SetMirror as u8, 0, want, 0));
        }
        // 0x83 masks to 3.
        write(&mut m, 0xD001, 0x83);
        assert_eq!(
            write(&mut m, 0xB000, 0x00)[0],
            (OpKind::SetMirror as u8, 0, MI_1, 0)
        );
    }

    #[test]
    fn irq_write_cases_emit_end_only_on_disable_paths() {
        let mut m = b();
        assert_eq!(write(&mut m, 0xC000, 0x01), vec![]);
        assert_eq!(unsafe { *m.irqa }, 1);
        assert_eq!(
            write(&mut m, 0xC000, 0x00),
            vec![(OpKind::IrqEnd as u8, 1, 0, 0)]
        );
        assert_eq!(unsafe { *m.irqa }, 0);
        assert_eq!(
            write(&mut m, 0xC002, 0x00),
            vec![(OpKind::IrqEnd as u8, 1, 0, 0)]
        );
        write(&mut m, 0xC003, 0x00);
        assert_eq!(unsafe { *m.irqa }, 1);
        // XOR load: C006 first, then C004/C005.
        write(&mut m, 0xC006, 0x5A);
        write(&mut m, 0xC004, 0x0F);
        write(&mut m, 0xC005, 0xF0);
        assert_eq!(unsafe { *m.irqp }, 0x55);
        assert_eq!(unsafe { *m.irqc }, 0xAA);
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC007, 0x03);
        assert_eq!(unsafe { *m.irqm }, 0x40);
        assert_eq!(unsafe { *m.irqr }, 0x03);
    }

    #[test]
    fn cpu_tick_counts_up_and_down_with_both_prescalers() {
        let mut m = b();
        // Count up, 8-bit prescaler: FF -> 00 triggers CCL, FF -> 00 IRQ.
        write(&mut m, 0xC006, 0x00);
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        write(&mut m, 0xC003, 0x00);
        assert!(m.tick(1));
        // Second tick: pre 00 -> 01, no CCL.
        assert!(!m.tick(1));

        // Count up, 3-bit prescaler: premask 7, 7 ticks quiet + 8th wraps.
        write(&mut m, 0xC001, 0x44);
        write(&mut m, 0xC004, 0xF8);
        write(&mut m, 0xC005, 0xFF);
        assert!(!m.tick(7));
        assert_eq!(unsafe { *m.irqp }, 0xFF);
        assert!(m.tick(1));

        // Count down, 8-bit: pre 00 -> FF triggers CCL, count 00 -> FF -> IRQ.
        write(&mut m, 0xC001, 0x80);
        write(&mut m, 0xC004, 0x00);
        write(&mut m, 0xC005, 0x00);
        assert!(m.tick(1));

        // Count down, 3-bit: pre 08 -> 07 (7 & 7 == 7) triggers.
        write(&mut m, 0xC001, 0x84);
        write(&mut m, 0xC004, 0x08);
        write(&mut m, 0xC005, 0x00);
        assert!(m.tick(1));

        // Main counter does not wrap to 0: no IRQ.
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFE);
        assert!(!m.tick(1));

        // IRQa = 0 suppresses the IRQ.
        write(&mut m, 0xC002, 0x00);
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        assert!(!m.tick(1));

        // Mode != 0: the CPU tick is inert (cycles not consumed).
        write(&mut m, 0xC001, 0x41);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        write(&mut m, 0xC003, 0x00);
        assert!(!m.tick(5));
        assert_eq!(unsafe { *m.irqp }, 0xFF);
    }

    #[test]
    fn scanline2_and_ppu_events_follow_the_mode_and_lastread_rules() {
        let mut m = b();
        let mut p = Plan::new();

        // Mode 1 (hook2): 8 clocks per event; F8 -> 00 wraps -> IRQ.
        write(&mut m, 0xC001, 0x41);
        write(&mut m, 0xC004, 0xF8);
        write(&mut m, 0xC005, 0xFF);
        write(&mut m, 0xC003, 0x00);
        m.event_into(EVENT_SCANLINE2, 0, 0, &mut p).unwrap();
        assert_eq!(ops(&p), vec![(OpKind::IrqBegin as u8, 1, 0, 0)]);

        // Mode 0: the scanline hook is inert.
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        m.event_into(EVENT_SCANLINE2, 0, 0, &mut p).unwrap();
        assert!(ops(&p).is_empty());

        // Mode 2 (PPU): lastread starts 0; first A=0x2000 differs (2 clocks),
        // second call with the same A does not clock.
        write(&mut m, 0xC001, 0x42);
        write(&mut m, 0xC004, 0xFE);
        write(&mut m, 0xC005, 0xFF);
        m.event_into(EVENT_PPU_FULL, 0x2000, 0, &mut p).unwrap();
        assert_eq!(ops(&p), vec![(OpKind::IrqBegin as u8, 1, 0, 0)]);
        // Every PPU event sets chr[0] = 0, chr[1] = 4 (legacy else branch).
        assert_eq!(unsafe { *m.cltc }, 0);
        assert_eq!(unsafe { *m.cltc.add(1) }, 4);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        m.event_into(EVENT_PPU_FULL, 0x2000, 0, &mut p).unwrap();
        assert!(ops(&p).is_empty(), "same address does not clock");
        m.event_into(EVENT_PPU_FULL, 0x2001, 0, &mut p).unwrap();
        assert_eq!(ops(&p), vec![(OpKind::IrqBegin as u8, 1, 0, 0)]);

        // Non-mode-2 PPU call neither clocks nor updates lastread.
        write(&mut m, 0xC001, 0x40);
        write(&mut m, 0xC004, 0xFF);
        write(&mut m, 0xC005, 0xFF);
        m.event_into(EVENT_PPU_FULL, 0x2002, 0, &mut p).unwrap();
        assert!(ops(&p).is_empty());
        // lastread is still 0x2001: A=0x2001 must still be "same address".
        m.event_into(EVENT_PPU_FULL, 0x2001, 0, &mut p).unwrap();
        assert!(ops(&p).is_empty());

        // Unknown / unimplemented event kinds are hard errors.
        assert_eq!(
            m.event_into(EVENT_HBLANK, 0, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
        assert_eq!(
            m.event_into(EVENT_PPU_CHR_READ, 0, 0, &mut p).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn reset_advances_tekker_and_resets_only_tkcom_and_prgb() {
        let mut m = b();
        write(&mut m, 0x5800, 0x12);
        write(&mut m, 0x5801, 0x34);
        write(&mut m, 0x5803, 0x77);
        write(&mut m, 0x8000, 0x05);
        write(&mut m, 0x9000, 0x01);
        write(&mut m, 0xB000, 0x34);
        write(&mut m, 0xB004, 0x12);
        write(&mut m, 0xD000, 0x82);
        write(&mut m, 0xD001, 0x03); // mirror MI_1
        write(&mut m, 0xC001, 0x42);
        write(&mut m, 0xC005, 0xFF);

        let mut p = Plan::new();
        m.reset_into(&mut p).unwrap();
        let got = ops(&p);
        assert_eq!(unsafe { *m.tekr }, 0x40);
        assert_eq!(unsafe { *m.tkco }, 0);
        assert_eq!(unsafe { *m.tkco.add(3) }, 0);
        assert_eq!(unsafe { *m.prgb }, 0xFF);
        assert_eq!(unsafe { *m.prgb.add(3) }, 0xFF);
        // Not touched by reset.
        assert_eq!(unsafe { *m.mul }, 0x12);
        assert_eq!(unsafe { *m.mul.add(1) }, 0x34);
        assert_eq!(unsafe { *m.regi }, 0x77);
        assert_eq!(m.names(0), 0x1234);
        assert_eq!(unsafe { *m.irqm }, 0x42);
        assert_eq!(unsafe { *m.irqc }, 0xFF);
        // Reset calls tekprom + tekvrom, never mira.
        assert!(got.iter().all(|o| o.0 != OpKind::SetMirror as u8));
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0F));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0x01));
        // Four resets cycle tekker 0x40 / 0x80 / 0xC0 / 0x00.
        for want in [0x80u8, 0xC0, 0x00, 0x40] {
            m.reset_into(&mut p).unwrap();
            assert_eq!(unsafe { *m.tekr }, want);
        }
    }

    #[test]
    fn resync_reapplies_prg_chr_and_mira_without_changing_state() {
        let mut m = b();
        power(&mut m);
        write(&mut m, 0x8000, 0x05);
        write(&mut m, 0x8001, 0x0A);
        write(&mut m, 0x8002, 0x15);
        write(&mut m, 0x8003, 0x2A);
        write(&mut m, 0xD000, 0x82);
        write(&mut m, 0xD003, 0x02); // bankmode 0x40
        write(&mut m, 0xD001, 0x02); // MI_0
        let mut p = Plan::new();
        m.resync_into(&mut p).unwrap();
        let got = ops(&p);
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x6A));
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x45));
        assert_eq!(got.last().copied(), Some((OpKind::SetMirror as u8, 0, MI_0, 0)));
    }

    #[test]
    fn writes_outside_the_eight_windows_are_a_hard_error() {
        let mut m = b();
        let mut p = Plan::new();
        assert_eq!(m.write_into(0x7000, 0, &mut p).err(), Some(MapperError::BadSpec));
        assert_eq!(m.write_into(0x8FF1, 0, &mut p).err(), Some(MapperError::BadSpec));
        assert_eq!(m.write_into(0xD600, 0, &mut p).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let m = b();
        let mut dst = [0u8; 16];
        assert_eq!(m.snapshot_into(&mut dst).unwrap(), 16);
        assert_eq!(&dst[0..4], &90u32.to_le_bytes());
        assert_eq!(&dst[4..8], &0u32.to_le_bytes());
        let mut too_small = [0u8; 15];
        assert_eq!(
            m.snapshot_into(&mut too_small).err(),
            Some(MapperError::BadState)
        );
    }
}
