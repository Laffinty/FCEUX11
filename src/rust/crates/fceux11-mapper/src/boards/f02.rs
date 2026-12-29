//! Mapper family origF02 (current generator F01) on the Rust backend
//! (P3 batch 2, migration worker A).
//!
//! Boards: 151, 166, 167, 206, 226, 233, 230, 244, 354 and UNIF-only 600
//! (BMC 12-in-1).  Legacy sources: `src/boards/151.cpp`,
//! `src/boards/subor.cpp` (166/167), `src/boards/206.cpp`,
//! `src/boards/bmc42in1r.cpp` (226/233), `src/boards/230.cpp`,
//! `src/boards/244.cpp`, `src/boards/354.cpp`, `src/boards/12in1.cpp`.
//!
//! Each board is a line-by-line port of its legacy body:
//!
//! * 151: write register `(A >> 12) & 7` latches V, Sync maps PRG8
//!   $8000/$A000/$C000 from regs 0/2/4, PRG8 $E000 = ~0, CHR4
//!   $0000/$1000 from regs 6/7.  Power does not reset the registers.
//! * 166/167 (SUBOR): `(A >> 13) & 3` selects one of four registers;
//!   Sync derives `base = ((regs[0] ^ regs[1]) & 0x10) << 1` and
//!   `bank = (regs[2] ^ regs[3]) & 0x1f`, then maps PRG16 by the
//!   `regs[1] & 0x08` / `0x04` / default branches; 167 swaps the 8000 /
//!   C000 pair in the `0x08` branch and uses 0x20 instead of 0x07 as the
//!   C000 default; CHR8 = 0.
//! * 206 (Namco 108 variant): `A & 0x8001` selects command (0x8000) or
//!   data (0x8001); data masks by command (<=5: 0x3F else 0x0F; <=1
//!   shifts right one) and latches `DREG[cmd & 7]`; Sync maps CHR2 x2,
//!   CHR1 x4, PRG8 $8000/$A000 from DREG 6/7, $C000 = ~1, $E000 = ~0.
//! * 226/233 (BMC 42-in-1): `latche[A & 1] = V`; Sync computes bank from
//!   latche[0]/latche[1] (233 also splices the toggle register into bit 5),
//!   maps PRG32 (latche[0] bit 5 clear) or PRG16 x2, mirror
//!   `(latche[0] >> 6) & 1`; 233 owns Reset (toggles the RST cell).
//! * 230: `latche = V`; Sync maps the reset branch (latche & 7 / 7 /
//!   MI_V) or the bank branch `(latche & 0x1F) + 8` (PRG16 x2 when bit 5
//!   set, else PRG32 bank >> 1), mirror `(latche >> 6) & 1`; Reset
//!   toggles the RST cell.
//! * 244: V bit 3 selects the CHR permutation table or the PRG
//!   permutation table; Sync maps PRG32 preg + CHR8 creg.
//! * 354: `latchData = V; latchAddr = A & 0xFFFF`; Sync builds
//!   `prg = (data & 0x3F) | ((addr << 2) & 0x40) | ((addr >> 5) & 0x80)`
//!   and switches on `addr & 7`; then re-runs
//!   `SetupCartCHRMapping(0, chr_ptr[0], CHRsize[0], (addr & 8) ? 0 : 1)`
//!   (op 15 `SetChrMappingWritable` with `spec.chr_kb * 1024`), CHR8 0,
//!   mirror MI_H when data bit 6 is set else MI_V.  Reset clears both
//!   cells.  Power installs the write window at $E000-$FFFF when
//!   `submapper == 1`, else $F000-$FFFF, and reads $6000-$FFFF.
//! * 600 (BMC 12-in-1): `A & 0xE000` selects `prgchr[0]` (0xA000),
//!   `prgchr[1]` (0xC000) or `ctrl = V & 0x0F` (0xE000); 0x8000 is a
//!   no-op with no Sync.  Sync maps CHR4 x2 from `(prgchr >> 3) | (bank << 2)`
//!   with `bank = (ctrl & 3) << 3`, PRG16 by the ctrl bit 3 branch, and
//!   mirror `((ctrl & 4) >> 2) ^ 1`.
//!
//! # Parity notes
//!
//! * The ex-state cells mirror the legacy `SFORMAT StateRegs[]` arrays
//!   verbatim, in registration order and with the legacy `AddExState`
//!   lengths: 151 `REGS(8)`; 166/167 `DREG(4)`; 206 `CMD(1), DREG(8)`;
//!   226/233 `RST(1), LATC(2)`; 230 `RST(1), LATC(1)`; 244 `PREG(1),
//!   CREG(1)`; 354 `ADDR(2), DATA(1)`; 600 `REGS(2), CTRL(1)`.
//! * Only boards 233 / 230 / 354 install `info->Reset` in legacy; the
//!   C++ bridge mirrors that.  All boards install `GameStateRestore` and
//!   it only re-runs Sync.
//! * Board 354's `SetupCartCHRMapping` size is the engine's CHRsize[0]
//!   at Power/Sync time.  The C++ bridge samples `g_bus.chr_size()[0] / 1024`
//!   at Init into `spec.chr_kb` (same precedent as F05 / M90); op 15
//!   `SetChrMappingWritable` then calls
//!   `SetupCartCHRMapping(0, chr_ptr[0], chr_kb * 1024, writable)`.
//! * 167 and 233 are separate board codes; 166/167 and 226/233 each share
//!   one legacy write handler but get one distinct trap per handler id in
//!   the bridge (148 and 150).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F02_M12IN1_WRITE, HANDLER_F02_M151_WRITE,
    HANDLER_F02_M166_WRITE, HANDLER_F02_M206_WRITE, HANDLER_F02_M226_WRITE,
    HANDLER_F02_M230_WRITE, HANDLER_F02_M244_WRITE, HANDLER_F02_M354_WRITE,
};
use crate::state_cells::StateCells;

/// Legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Mirror modes (cart_class.h): MI_H = 0, MI_V = 1.
const MI_H: u32 = 0;
const MI_V: u32 = 1;

/// Board codes owned by this family.
pub const BOARD_M151: u32 = 151;
pub const BOARD_M166: u32 = 166;
pub const BOARD_M167: u32 = 167;
pub const BOARD_M206: u32 = 206;
pub const BOARD_M226: u32 = 226;
pub const BOARD_M233: u32 = 233;
pub const BOARD_M230: u32 = 230;
pub const BOARD_M244: u32 = 244;
pub const BOARD_M354: u32 = 354;
pub const BOARD_M12IN1: u32 = 600;

/// Legacy mapper 244 CHR permutation table (8x8, verbatim).
const CHR_PERM: [[u8; 8]; 8] = [
    [0, 1, 2, 3, 4, 5, 6, 7],
    [0, 2, 1, 3, 4, 6, 5, 7],
    [0, 1, 4, 5, 2, 3, 6, 7],
    [0, 4, 1, 5, 2, 6, 3, 7],
    [0, 4, 2, 6, 1, 5, 3, 7],
    [0, 2, 4, 6, 1, 3, 5, 7],
    [7, 6, 5, 4, 3, 2, 1, 0],
    [7, 6, 5, 4, 3, 2, 1, 0],
];

/// Legacy mapper 244 PRG permutation table (4x4, verbatim).
const PRG_PERM: [[u8; 4]; 4] = [
    [0, 1, 2, 3],
    [3, 2, 1, 0],
    [0, 2, 1, 3],
    [3, 1, 2, 0],
];

/// Whether this family owns `board`.
pub fn owns_board(board: u32) -> bool {
    matches!(
        board,
        BOARD_M151
            | BOARD_M166
            | BOARD_M167
            | BOARD_M206
            | BOARD_M226
            | BOARD_M233
            | BOARD_M230
            | BOARD_M244
            | BOARD_M354
            | BOARD_M12IN1
    )
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F02 and stays valid for the context lifetime.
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

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family origF02 state machine.
pub struct F02 {
    board: u32,
    spec: MapperSpec,
    cells: StateCells,
    /// Stable pointers to the cells in legacy registration order.
    ptrs: [*mut u8; 8],
}

impl F02 {
    /// Create the cartridge for a supported board, with the legacy cells.
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let board = spec.board;
        if !owns_board(board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 8];
        match board {
            BOARD_M151 => {
                ptrs[0] = add_cell(&mut cells, b"REGS\0", 8)?;
            }
            BOARD_M166 | BOARD_M167 => {
                ptrs[0] = add_cell(&mut cells, b"DREG\0", 4)?;
            }
            BOARD_M206 => {
                ptrs[0] = add_cell(&mut cells, b"CMD\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"DREG\0", 8)?;
            }
            BOARD_M226 | BOARD_M233 => {
                ptrs[0] = add_cell(&mut cells, b"RST\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"LATC\0", 2)?;
            }
            BOARD_M230 => {
                ptrs[0] = add_cell(&mut cells, b"RST\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"LATC\0", 1)?;
            }
            BOARD_M244 => {
                ptrs[0] = add_cell(&mut cells, b"PREG\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"CREG\0", 1)?;
            }
            BOARD_M354 => {
                ptrs[0] = add_cell(&mut cells, b"ADDR\0", 2)?;
                ptrs[1] = add_cell(&mut cells, b"DATA\0", 1)?;
            }
            BOARD_M12IN1 => {
                ptrs[0] = add_cell(&mut cells, b"REGS\0", 2)?;
                ptrs[1] = add_cell(&mut cells, b"CTRL\0", 1)?;
            }
            _ => return Err(MapperError::BadSpec),
        }
        Ok(Self {
            board,
            spec,
            cells,
            ptrs,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn u8_at(&self, cell: usize, i: usize) -> u8 {
        rd(off(self.ptrs[cell], i))
    }

    fn set_u8_at(&self, cell: usize, i: usize, v: u8) {
        wr(off(self.ptrs[cell], i), v);
    }

    fn u16_cell(&self, cell: usize) -> u16 {
        let p = self.ptrs[cell];
        u16::from_le_bytes([rd(p), rd(off(p, 1))])
    }

    fn set_u16_cell(&self, cell: usize, v: u16) {
        let b = v.to_le_bytes();
        wr(self.ptrs[cell], b[0]);
        wr(off(self.ptrs[cell], 1), b[1]);
    }

    // ---- per-board sync bodies --------------------------------------------

    fn sync151(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let r = |i: usize| u32::from(self.u8_at(0, i & 7));
        emit(plan, OpKind::SetPrg8, 0, 0x8000, r(0))?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, r(2))?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, r(4))?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        emit(plan, OpKind::SetChr4, 0, 0x0000, r(6))?;
        emit(plan, OpKind::SetChr4, 0, 0x1000, r(7))?;
        Ok(())
    }

    fn sync166(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let r = |i: usize| self.u8_at(0, i & 3);
        let is167 = self.board == BOARD_M167;
        let base = u32::from((r(0) ^ r(1)) & 0x10) << 1;
        let mut bank = u32::from((r(2) ^ r(3)) & 0x1F);
        if (r(1) & 0x08) != 0 {
            bank &= 0xFE;
            if is167 {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, base + bank + 1)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, base + bank)?;
            } else {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, base + bank)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, base + bank + 1)?;
            }
        } else if (r(1) & 0x04) != 0 {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, 0x1F)?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, base + bank)?;
        } else {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, base + bank)?;
            emit(
                plan,
                OpKind::SetPrg16,
                0,
                0xC000,
                if is167 { 0x20 } else { 0x07 },
            )?;
        }
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    fn sync206(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let d = |i: usize| u32::from(self.u8_at(1, i & 7));
        emit(plan, OpKind::SetChr2, 0, 0x0000, d(0))?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, d(1))?;
        for x in 0..4usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                0x1000 + ((x as u32) << 10),
                d(2 + x),
            )?;
        }
        emit(plan, OpKind::SetPrg8, 0, 0x8000, d(6))?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, d(7))?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        Ok(())
    }

    fn sync226(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let l0 = self.u8_at(1, 0);
        let l1 = self.u8_at(1, 1);
        let reset = self.u8_at(0, 0);
        let isresetbased = self.board == BOARD_M233;
        let bank: u8 = if isresetbased {
            (l0 & 0x1F) | (reset << 5) | ((l1 & 1) << 6)
        } else {
            (l0 & 0x1F) | ((l0 & 0x80) >> 2) | ((l1 & 1) << 6)
        };
        if (l0 & 0x20) == 0 {
            emit(plan, OpKind::SetPrg32, 0, 0x8000, u32::from(bank >> 1))?;
        } else {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, u32::from(bank))?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, u32::from(bank))?;
        }
        emit(plan, OpKind::SetMirror, 0, u32::from((l0 >> 6) & 1), 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    fn sync230(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latche = self.u8_at(1, 0);
        let reset = self.u8_at(0, 0);
        if reset != 0 {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, u32::from(latche & 7))?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, 7)?;
            emit(plan, OpKind::SetMirror, 0, MI_V, 0)?;
        } else {
            let bank = u32::from(latche & 0x1F) + 8;
            if (latche & 0x20) != 0 {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, bank)?;
            } else {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, bank >> 1)?;
            }
            emit(
                plan,
                OpKind::SetMirror,
                0,
                u32::from((latche >> 6) & 1),
                0,
            )?;
        }
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    fn sync244(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let preg = u32::from(self.u8_at(0, 0));
        let creg = u32::from(self.u8_at(1, 0));
        emit(plan, OpKind::SetPrg32, 0, 0x8000, preg)?;
        emit(plan, OpKind::SetChr8, 0, 0, creg)?;
        Ok(())
    }

    fn sync354(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let la = u32::from(self.u16_cell(0));
        let ld = u32::from(self.u8_at(1, 0));
        let prg = (ld & 0x3F) | ((la << 2) & 0x40) | ((la >> 5) & 0x80);
        match la & 7 {
            0 | 4 => emit(plan, OpKind::SetPrg32, 0, 0x8000, prg >> 1)?,
            1 => {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, prg)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, prg | 7)?;
            }
            2 | 6 => {
                let b = (prg << 1) | (ld >> 7);
                for a in [0x8000u32, 0xA000, 0xC000, 0xE000] {
                    emit(plan, OpKind::SetPrg8, 0, a, b)?;
                }
            }
            3 | 7 => {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, prg)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, prg)?;
            }
            5 => {
                let b = (prg << 1) | (ld >> 7);
                emit(plan, OpKind::SetPrg8, 0, 0x6000, b)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (prg >> 1) | 3)?;
            }
            _ => {}
        }
        // Legacy SetupCartCHRMapping(0, chr_ptr[0], CHRsize[0],
        // (latchAddr & 8) ? 0 : 1).
        emit(
            plan,
            OpKind::SetChrMappingWritable,
            0,
            self.spec.chr_kb.saturating_mul(1024),
            if (la & 8) != 0 { 0 } else { 1 },
        )?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(
            plan,
            OpKind::SetMirror,
            0,
            if (ld & 0x40) != 0 { MI_H } else { MI_V },
            0,
        )?;
        Ok(())
    }

    fn sync600(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let p0 = u32::from(self.u8_at(0, 0));
        let p1 = u32::from(self.u8_at(0, 1));
        let ctrl = self.u8_at(1, 0);
        let bank = u32::from((ctrl & 3) << 3);
        emit(plan, OpKind::SetChr4, 0, 0x0000, (p0 >> 3) | (bank << 2))?;
        emit(plan, OpKind::SetChr4, 0, 0x1000, (p1 >> 3) | (bank << 2))?;
        if (ctrl & 8) != 0 {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, bank | (p0 & 6))?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, bank | (p0 & 6) | 1)?;
        } else {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, bank | (p0 & 7))?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, bank | 7)?;
        }
        emit(
            plan,
            OpKind::SetMirror,
            0,
            u32::from(((ctrl & 4) >> 2) ^ 1),
            0,
        )?;
        Ok(())
    }

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.board {
            BOARD_M151 => self.sync151(plan),
            BOARD_M166 | BOARD_M167 => self.sync166(plan),
            BOARD_M206 => self.sync206(plan),
            BOARD_M226 | BOARD_M233 => self.sync226(plan),
            BOARD_M230 => self.sync230(plan),
            BOARD_M244 => self.sync244(plan),
            BOARD_M354 => self.sync354(plan),
            BOARD_M12IN1 => self.sync600(plan),
            _ => Err(MapperError::BadSpec),
        }
    }

    // ---- phase entry points ------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M151 => {
                // Legacy M151Power does not clear regs.
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M151_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                Ok(())
            }
            BOARD_M166 | BOARD_M167 => {
                for i in 0..4 {
                    self.set_u8_at(0, i, 0);
                }
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M166_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                Ok(())
            }
            BOARD_M206 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 6, 0);
                self.set_u8_at(1, 7, 1);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M206_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                Ok(())
            }
            BOARD_M226 | BOARD_M233 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.set_u8_at(1, 1, 0);
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M226_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M230 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M230_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M244 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M244_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M354 => {
                self.set_u16_cell(0, 0);
                self.set_u8_at(1, 0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                let lo = if self.spec.submapper == 1 { 0xE000 } else { 0xF000 };
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M354_WRITE,
                    lo,
                    0xFFFF,
                )?;
                self.sync_into(plan)
            }
            BOARD_M12IN1 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(0, 1, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_F02_M12IN1_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M233 | BOARD_M230 => {
                let r = self.u8_at(0, 0) ^ 1;
                self.set_u8_at(0, 0, r);
                self.sync_into(plan)
            }
            BOARD_M354 => {
                self.set_u16_cell(0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)
            }
            _ => Ok(()),
        }
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M151 => {
                self.set_u8_at(0, ((addr >> 12) & 7) as usize, val);
                self.sync_into(plan)
            }
            BOARD_M166 | BOARD_M167 => {
                self.set_u8_at(0, ((addr >> 13) & 3) as usize, val);
                self.sync_into(plan)
            }
            BOARD_M206 => match addr & 0x8001 {
                0x8000 => {
                    self.set_u8_at(0, 0, val & 7);
                    Ok(())
                }
                0x8001 => {
                    let cmd = self.u8_at(0, 0) & 7;
                    let mut v = val;
                    if cmd <= 0x05 {
                        v &= 0x3F;
                    } else {
                        v &= 0x0F;
                    }
                    if cmd <= 0x01 {
                        v >>= 1;
                    }
                    self.set_u8_at(1, usize::from(cmd), v);
                    self.sync_into(plan)
                }
                _ => Ok(()),
            },
            BOARD_M226 | BOARD_M233 => {
                self.set_u8_at(1, (addr & 1) as usize, val);
                self.sync_into(plan)
            }
            BOARD_M230 => {
                self.set_u8_at(1, 0, val);
                self.sync_into(plan)
            }
            BOARD_M244 => {
                if (val & 8) != 0 {
                    let c = CHR_PERM[((val >> 4) & 7) as usize][(val & 7) as usize];
                    self.set_u8_at(1, 0, c);
                } else {
                    let p = PRG_PERM[((val >> 4) & 3) as usize][(val & 3) as usize];
                    self.set_u8_at(0, 0, p);
                }
                self.sync_into(plan)
            }
            BOARD_M354 => {
                self.set_u8_at(1, 0, val);
                self.set_u16_cell(0, (addr & 0xFFFF) as u16);
                self.sync_into(plan)
            }
            BOARD_M12IN1 => match addr & 0xE000 {
                0xA000 => {
                    self.set_u8_at(0, 0, val);
                    self.sync_into(plan)
                }
                0xC000 => {
                    self.set_u8_at(0, 1, val);
                    self.sync_into(plan)
                }
                0xE000 => {
                    self.set_u8_at(1, 0, val & 0x0F);
                    self.sync_into(plan)
                }
                _ => Ok(()),
            },
            _ => Err(MapperError::BadSpec),
        }
    }

    /// Legacy StateRestore(): Sync() only.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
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
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 32,
            chr_banks_8k: 16,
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

    fn b(board: u32) -> F02 {
        F02::new(spec(board)).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(m: &mut F02) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.power_into(&mut p).unwrap();
        ops(&p)
    }

    fn write(m: &mut F02, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.write_into(addr, val, 0, &mut p).unwrap();
        ops(&p)
    }

    fn resync(m: &F02) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.resync_into(&mut p).unwrap();
        ops(&p)
    }

    fn reset(m: &mut F02) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.reset_into(&mut p).unwrap();
        ops(&p)
    }

    fn cell_tag(m: &F02, idx: usize) -> String {
        let t = m.cells.tag_at(idx).unwrap();
        String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
    }

    #[test]
    fn owns_only_the_f02_boards() {
        for code in [151u32, 166, 167, 206, 226, 233, 230, 244, 354, 600] {
            assert!(owns_board(code), "board {code}");
            assert!(F02::new(spec(code)).is_ok(), "create board {code}");
        }
        for code in [0u32, 1, 150, 152, 168, 175, 221, 232, 234, 601, 604] {
            assert!(!owns_board(code), "board {code} must not be owned");
            assert_eq!(F02::new(spec(code)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn cells_match_the_legacy_state_regs_order_and_lengths() {
        let expected: [(u32, &[(&str, u32)]); 10] = [
            (151, &[("REGS", 8)]),
            (166, &[("DREG", 4)]),
            (167, &[("DREG", 4)]),
            (206, &[("CMD", 1), ("DREG", 8)]),
            (226, &[("RST", 1), ("LATC", 2)]),
            (233, &[("RST", 1), ("LATC", 2)]),
            (230, &[("RST", 1), ("LATC", 1)]),
            (244, &[("PREG", 1), ("CREG", 1)]),
            (354, &[("ADDR", 2), ("DATA", 1)]),
            (600, &[("REGS", 2), ("CTRL", 1)]),
        ];
        for (board, cells) in expected {
            let m = b(board);
            assert_eq!(m.cells.len(), cells.len(), "board {board} cell count");
            for (i, (tag, len)) in cells.iter().enumerate() {
                assert_eq!(cell_tag(&m, i), *tag, "board {board} cell {i} tag");
                assert_eq!(m.cells.len_at(i).unwrap(), *len, "board {board} {tag} len");
            }
        }
    }

    #[test]
    fn power_plans_install_the_legacy_windows_and_handlers() {
        let mut m = b(151);
        m.set_u8_at(0, 0, 0x12);
        let p = power(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x12));
        assert_eq!(
            &p[6..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F02_M151_WRITE, 0x8000, 0xFFFF),
            ]
        );
        // Power does not clear regs (legacy M151Power only Syncs).
        assert_eq!(m.u8_at(0, 0), 0x12);

        let p = power(&mut b(166));
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(
            &p[3..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F02_M166_WRITE, 0x8000, 0xFFFF),
            ]
        );

        let p = power(&mut b(167));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x20));

        let p = power(&mut b(206));
        assert_eq!(p[0], (OpKind::SetChr2 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::SetChr2 as u8, 0, 0x800, 0));
        assert_eq!(p[6], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(p[7], (OpKind::SetPrg8 as u8, 0, 0xA000, 1));
        assert_eq!(p[8], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE));
        assert_eq!(p[9], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        assert_eq!(
            &p[10..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F02_M206_WRITE, 0x8000, 0xFFFF),
            ]
        );

        let p = power(&mut b(226));
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(
            &p[3..],
            &[
                (OpKind::InstallWrite as u8, HANDLER_F02_M226_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );

        let p = power(&mut b(230));
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 4));
        assert_eq!(p[1], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(
            &p[3..],
            &[
                (OpKind::InstallWrite as u8, HANDLER_F02_M230_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );

        let p = power(&mut b(244));
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(
            &p[2..],
            &[
                (OpKind::InstallWrite as u8, HANDLER_F02_M244_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );

        let mut s = spec(354);
        s.submapper = 1;
        let mut m354s1 = F02::new(s).unwrap();
        let p = power(&mut m354s1);
        assert_eq!(p[0], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(
            p[1],
            (OpKind::InstallWrite as u8, HANDLER_F02_M354_WRITE, 0xE000, 0xFFFF)
        );
        // Sync: addr & 7 == 0 -> SetPrg32, then op15 CHR mapping, CHR8, mirror.
        assert_eq!(p[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(
            p[3],
            (
                OpKind::SetChrMappingWritable as u8,
                0,
                2048 * 1024,
                1
            )
        );
        assert_eq!(p[4], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[5], (OpKind::SetMirror as u8, 0, MI_V, 0));

        let p = power(&mut b(354));
        assert_eq!(
            p[1],
            (OpKind::InstallWrite as u8, HANDLER_F02_M354_WRITE, 0xF000, 0xFFFF)
        );

        let p = power(&mut b(600));
        // Sync: CHR4 x2 first, then PRG16 x2, then mirror (legacy order).
        assert_eq!(p[0], (OpKind::SetChr4 as u8, 0, 0x0000, 0));
        assert_eq!(p[1], (OpKind::SetChr4 as u8, 0, 0x1000, 0));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(
            &p[5..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F02_M12IN1_WRITE, 0x8000, 0xFFFF),
            ]
        );
    }

    #[test]
    fn board_151_write_latches_by_high_nibble_and_syncs() {
        let mut m = b(151);
        power(&mut m);
        write(&mut m, 0x8000, 0x0C);
        write(&mut m, 0xA000, 0x1C);
        write(&mut m, 0xC000, 0x2C);
        write(&mut m, 0xE000, 0x44);
        write(&mut m, 0xF000, 0x4C);
        assert_eq!(m.u8_at(0, 0), 0x0C);
        assert_eq!(m.u8_at(0, 2), 0x1C);
        assert_eq!(m.u8_at(0, 4), 0x2C);
        assert_eq!(m.u8_at(0, 6), 0x44);
        assert_eq!(m.u8_at(0, 7), 0x4C);
        let p = resync(&m);
        assert_eq!(
            p,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x0C),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x1C),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0x2C),
                (OpKind::SetPrg8 as u8, 0, 0x8000 | 0x6000, 0xFFFF_FFFF),
                (OpKind::SetChr4 as u8, 0, 0x0000, 0x44),
                (OpKind::SetChr4 as u8, 0, 0x1000, 0x4C),
            ]
        );
    }

    #[test]
    fn board_166_and_167_sync_branches_differ_by_is167() {
        let mut m166 = b(166);
        power(&mut m166);
        // regs[1] bit 3 set -> bank &= 0xFE, 166: 8000 = bank, C000 = bank+1.
        write(&mut m166, 0x8000, 0x10); // r0
        write(&mut m166, 0xA000, 0x08); // r1
        write(&mut m166, 0xC000, 0x03); // r2
        write(&mut m166, 0xE000, 0x05); // r3
        let p = resync(&m166);
        // base = ((0x10 ^ 0x08) & 0x10) << 1 = 0x20
        // bank = (0x03 ^ 0x05) & 0x1f = 6 -> &= 0xFE -> 6
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x26));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x27));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));

        let mut m167 = b(167);
        power(&mut m167);
        write(&mut m167, 0x8000, 0x10);
        write(&mut m167, 0xA000, 0x08);
        write(&mut m167, 0xC000, 0x03);
        write(&mut m167, 0xE000, 0x05);
        let p = resync(&m167);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x27));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x26));

        // Branch regs[1] & 0x04.
        write(&mut m166, 0xA000, 0x04);
        let p = resync(&m166);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x1F));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x26));

        // Default branch: C000 is 0x07 for 166 and 0x20 for 167.
        write(&mut m166, 0xA000, 0x00);
        let p = resync(&m166);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x26));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x07));
        write(&mut m167, 0xA000, 0x00);
        let p = resync(&m167);
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x20));
    }

    #[test]
    fn board_206_cmd_data_masking_and_no_sync_on_cmd_write() {
        let mut m = b(206);
        power(&mut m);
        // Command write 0x8000 only latches, emits nothing.
        assert!(write(&mut m, 0x8000, 0x03).is_empty());
        assert_eq!(m.u8_at(0, 0), 3);
        // cmd 3 <= 5 -> V &= 0x3F, stored at DREG[3]; triggers full Sync (12 ops).
        let p = write(&mut m, 0x8001, 0xFF);
        assert_eq!(m.u8_at(1, 3), 0x3F);
        assert_eq!(p.len(), 10);
        assert_eq!(p[6], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(p[7], (OpKind::SetPrg8 as u8, 0, 0xA000, 1));
        assert_eq!(p[8], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE));
        assert_eq!(p[9], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        // cmd 1 <= 1 -> V>>=1 after &0x3F.
        write(&mut m, 0x8000, 0x01);
        write(&mut m, 0x8001, 0xFE);
        assert_eq!(m.u8_at(1, 1), 0x1F);
        write(&mut m, 0x8000, 0x06);
        write(&mut m, 0x8001, 0xFF);
        assert_eq!(m.u8_at(1, 6), 0x0F);
        // A & 0x8001 picks cmd vs data regardless of other bits: this write
        // goes to the data branch for cmd 7 (0x0F mask, no shift).
        write(&mut m, 0x8000, 0x07);
        write(&mut m, 0xFFFF, 0xFF);
        assert_eq!(m.u8_at(1, 7), 0x0F);
    }

    #[test]
    fn board_226_and_233_bank_and_reset_toggle() {
        let mut m226 = b(226);
        power(&mut m226);
        // latche[0] bit 5 set -> PRG16 x2.
        let p = write(&mut m226, 0x8000, 0x20);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0));
        // latche[0] = 0xA0? no: 0x80 | 0x20 = 0xA0 -> bank = (0x20) | ((0x80)>>2=0x20) | (l1&1)<<6
        write(&mut m226, 0x8001, 0x01);
        write(&mut m226, 0x8000, 0xA0);
        let p = resync(&m226);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x60));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x60));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 0, 0));
        // latche[0] bit 5 clear -> PRG32 bank>>1: 0x80 -> bank = 0x60 -> 0x30.
        write(&mut m226, 0x8000, 0x80);
        let p = resync(&m226);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x30));
        assert_eq!(p[1], (OpKind::SetMirror as u8, 0, 0, 0));
        // 226 legacy has no Reset handler.
        assert!(reset(&mut m226).is_empty());

        let mut m233 = b(233);
        power(&mut m233);
        write(&mut m233, 0x8000, 0x00);
        write(&mut m233, 0x8001, 0x01);
        // bank = 0x40 | (reset << 5): toggle 0->1 -> 0x60 >> 1 = 0x30.
        let p = reset(&mut m233);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x30));
        assert_eq!(m233.u8_at(0, 0), 1);
        let p = reset(&mut m233);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x20));
        assert_eq!(m233.u8_at(0, 0), 0);
    }

    #[test]
    fn board_230_reset_branch_and_toggle() {
        let mut m = b(230);
        power(&mut m);
        // Default latche = 0 -> bank = 8, PRG32 4.
        let p = resync(&m);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 4));
        // latche bit 5 set -> PRG16 x2, bank = (latche & 0x1F) + 8.
        let p = write(&mut m, 0x8000, 0x25);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0D));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x0D));
        // Reset toggles into the reset branch: latche & 7, 7, MI_V, CHR8.
        write(&mut m, 0x8000, 0x2E);
        let p = reset(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 6));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, MI_V, 0));
        assert_eq!(p[3], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(m.u8_at(0, 0), 1);
        let p = reset(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x16));
        assert_eq!(m.u8_at(0, 0), 0);
    }

    #[test]
    fn board_244_permutation_tables() {
        let mut m = b(244);
        power(&mut m);
        // V bit 3 set -> CHR permutation.
        let p = write(&mut m, 0x8000, 0x08 | (2 << 4) | 3);
        assert_eq!(m.u8_at(1, 0), CHR_PERM[2][3]);
        assert_eq!(p.last().copied(), Some((OpKind::SetChr8 as u8, 0, 0, u32::from(CHR_PERM[2][3]))));
        // V bit 3 clear -> PRG permutation.
        let p = write(&mut m, 0x8000, (3 << 4) | 2);
        assert_eq!(m.u8_at(0, 0), PRG_PERM[3][2]);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, u32::from(PRG_PERM[3][2])));
        // All table rows stay within the 0..=7 CHR range.
        for row in CHR_PERM {
            for v in row {
                assert!(v < 8);
            }
        }
        for row in PRG_PERM {
            for v in row {
                assert!(v < 4);
            }
        }
    }

    /// Rows 4..=7 of `CHR_PERM` were not covered by the frozen golden/unit
    /// assertions: narrowing the row mask `& 7` to `& 3` left every gate green.
    /// Drive every row/column pair through the write path and pin both the
    /// cell value and the emitted plan op.
    #[test]
    fn board_244_every_permutation_row_is_indexed_verbatim() {
        let mut m = b(244);
        power(&mut m);
        for row in 0u8..8 {
            for col in 0u8..8 {
                let val = 0x08 | (row << 4) | col;
                let want = CHR_PERM[usize::from(row)][usize::from(col)];
                let p = write(&mut m, 0x8000, val);
                assert_eq!(m.u8_at(1, 0), want, "CHR row {row} col {col}");
                assert_eq!(
                    p.last().copied(),
                    Some((OpKind::SetChr8 as u8, 0, 0, u32::from(want))),
                    "CHR row {row} col {col} plan"
                );
            }
        }
        for row in 0u8..4 {
            for col in 0u8..4 {
                let val = (row << 4) | col;
                let want = PRG_PERM[usize::from(row)][usize::from(col)];
                let p = write(&mut m, 0x8000, val);
                assert_eq!(m.u8_at(0, 0), want, "PRG row {row} col {col}");
                assert_eq!(
                    p[0],
                    (OpKind::SetPrg32 as u8, 0, 0x8000, u32::from(want)),
                    "PRG row {row} col {col} plan"
                );
            }
        }
    }
    #[test]
    fn board_354_latch_branches_chr_mapping_and_reset() {
        let mut m = b(354);
        power(&mut m);
        // latchAddr & 7 == 1 -> PRG16 pair with low bits |7.
        let p = write(&mut m, 0xF001, 0x25);
        assert_eq!(m.u16_cell(0), 0xF001);
        assert_eq!(m.u8_at(1, 0), 0x25);
        // prg = 0x25 | ((0xF001 << 2) & 0x40) | ((0xF001 >> 5) & 0x80)
        //     = 0x25 | 0x00 | 0x80 = 0xA5
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0xA5));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 0xA5 | 7));
        // (addr & 8) == 0 -> writable 1; mirror MI_V unless data bit 6.
        assert_eq!(p[2], (OpKind::SetChrMappingWritable as u8, 0, 2048 * 1024, 1));
        assert_eq!(p[3], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, MI_V, 0));
        // addr & 7 == 2 -> four PRG8 banks with data bit 7.
        let p = write(&mut m, 0xE002, 0x85);
        // prg = 0x05? data & 0x3F = 0x05; addr bits: (0xE002<<2)&0x40 = 0;
        // (0xE002>>5)&0x80 = 0x80 -> prg = 0x85.
        // b = (0x85 << 1) | (0x85 >> 7) = 0x0A | 1 = 0x0B.
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x0B));
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x0B));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x0B));
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x0B));
        // addr & 7 == 5 -> PRG8 $6000 + PRG32 $8000 (prg>>1 | 3).
        let p = write(&mut m, 0xF005, 0x40);
        // prg = 0x00 | 0x00 | 0x80 = 0x80 -> b = 0x100; (prg>>1)|3 = 0x43
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x100));
        assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x43));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, MI_H, 0));
        // Reset clears both cells and Syncs.
        let p = reset(&mut m);
        assert_eq!(m.u16_cell(0), 0);
        assert_eq!(m.u8_at(1, 0), 0);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetChrMappingWritable as u8, 0, 2048 * 1024, 1));
    }

    #[test]
    fn board_600_ctrl_branches_and_8000_noop() {
        let mut m = b(600);
        power(&mut m);
        // 0x8000 is outside the three cases and emits nothing.
        assert!(write(&mut m, 0x8000, 0xFF).is_empty());
        // 0xA000 -> prgchr[0], 0xE000 -> ctrl.
        write(&mut m, 0xA000, 0x40);
        let p = write(&mut m, 0xE000, 0x0C); // ctrl bit3=1, bit2=1 -> mirror 0
        // bank = (ctrl & 3) << 3 = 0
        // CHR4 0000 = (0x40>>3) | 0 = 8; CHR4 1000 = 0
        assert_eq!(p[0], (OpKind::SetChr4 as u8, 0, 0x0000, 8));
        assert_eq!(p[1], (OpKind::SetChr4 as u8, 0, 0x1000, 0));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 1));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 0, 0));
        // ctrl bit3 clear: 8000 = bank | (p0 & 7), C000 = bank | 7.
        let p = write(&mut m, 0xE000, 0x07);
        // bank = (3) << 3 = 0x18; p0&7 = 0; mirror ((4>>2)^1)=0
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x18));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x1F));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 0, 0));
        // ctrl bit2 clear -> mirrored value 1.
        let p = write(&mut m, 0xE000, 0x03);
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 1, 0));
        // 0xC000 -> prgchr[1].
        write(&mut m, 0xC000, 0x48);
        assert_eq!(m.u8_at(0, 1), 0x48);
    }

    #[test]
    fn unaffected_boards_have_empty_reset_and_resync_matches_sync() {
        for board in [151u32, 166, 167, 206, 226, 244, 600] {
            let mut m = b(board);
            power(&mut m);
            let mut p = Plan::new();
            p.len = 3;
            m.reset_into(&mut p).unwrap();
            assert_eq!(p.len, 0, "board {board} has no legacy Reset");
            assert!(!resync(&m).is_empty(), "board {board} resync emits Sync");
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(354);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let m = F02::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = m.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &354u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        let mut short = [0xAAu8; 8];
        assert_eq!(m.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
