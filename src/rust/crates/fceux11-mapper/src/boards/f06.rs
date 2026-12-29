//! Mapper family origF06 (current F06) on the Rust backend
//! (P3 batch 2, migration worker A).
//!
//! Boards: 175, 193, 221 (UNIF N625092), 232, 234 and the UNIF-only sentinels
//! 601 (AC08), 602 (BMC 64-in-1 no-repeat) and 603 (KS7010).  Legacy sources:
//! src/boards/175.cpp, src/boards/193.cpp, src/boards/n625092.cpp,
//! src/boards/232.cpp, src/boards/234.cpp, src/boards/ac-08.cpp,
//! src/boards/bmc64in1nr.cpp, src/boards/ks7010.cpp.
//!
//! Each board is a line-by-line port of its legacy body:
//!
//! * 175: write $8000 latches MIRR = V and sets delay = 1; write
//!   $A000 latches REG = V & 0x0F and sets delay = 1; the read window
//!   $8000-$FFFF clears delay and re-syncs on A == $FFFC before returning
//!   CartBR(A); sync maps CHR8 REG, and while delay == 0 PRG16 $8000 = REG
//!   + PRG8 $C000 = REG << 1, then PRG8 $E000 = (REG << 1) + 1 and mirror
//!   ((MIRR & 4) >> 2) ^ 1.
//! * 193: write $6000-$6003 latches REGS[A & 3] = V; sync maps mirror
//!   MIRR ^ 1, PRG8 $8000 = REGS[3], fixed $A000/$C000/$E000 = 0xD/0xE/0xF,
//!   CHR4 $0000 = REGS[0] >> 2, CHR2 $1000 = REGS[1] >> 1 and CHR2
//!   $1800 = REGS[2] >> 1.  Power clears only BANK (and does not clear
//!   REGS/MIRR/CMD); Reset is an empty body but still installed.
//! * 221 (700-in-1 / 400-in-1, UNIF N625092): CMD/BANK are 16-bit
//!   little-endian cells; write $8000-$BFFF latches CMD = A (a write to
//!   exactly $80F8 maps ass to both PRG16 halves with no generic Sync),
//!   write $C000-$FFFF latches BANK = A & 7; sync mirrors (CMD & 1) ^ 1,
//!   CHR8 0 and splits PRG16 by the CMD & 2 / CMD & 0x100 branches.  Reset
//!   clears CMD/BANK, bumps the runtime-only ass counter (not part of the
//!   ex-state) and does NOT Sync (the legacy FCEU_printf is omitted).
//! * 232: write $8000-$BFFF latches BANK, $C000-$FFFF latches PREG; sync
//!   maps bbank = ((BANK & 0x10) >> 2) | (BANK & 8), PRG16 $8000 = bbank |
//!   (PREG & 3), $C000 = bbank | 3, CHR8 0.
//! * 234: no write handler; $FF80-$FF9F reads latch BANK from the bus byte
//!   only while BANK == 0, $FFE8-$FFF7 reads latch PREG always; sync maps
//!   PRG32/CHR8 by the BANK & 0x40 branch and mirror (BANK >> 7) ^ 1.
//!   Power and Reset both clear BANK/PREG and sync.
//! * 601 (AC08): $4025 latches MIRR = ((V >> 3) & 1) ^ 1; $8000-$FFFF
//!   latches REG = (V >> 1) & 0xF at exactly $8001, else V & 0xF; sync maps
//!   PRG8 $6000 = REG, PRG32 $8000 = 0 on PRG chip 1 (setprg32r(1, 0x8000,
//!   0)), CHR8 0, mirror MIRR.  Power clears only REG (not MIRR).
//! * 602 (BMC 64-in-1 no-repeat): write $5000-$5003 latches REGS[A & 3],
//!   $8000-$FFFF latches REGS[3]; sync maps PRG32/PRG16 by the
//!   REGS[0] & 0x80 / REGS[1] & 0x80 branches, mirror MI_H when
//!   REGS[0] & 0x20 else MI_V, CHR8 (REGS[2] << 2) | ((REGS[0] >> 1) & 3).
//!   Power seeds REGS = {0x80, 0x43, 0, 0}.
//! * 603 (KS7010): write $4020-$FFFF reacts only to $4025
//!   (MIRR = ((V >> 3) & 1) ^ 1), others are ignored with the legacy
//!   FCEU_printf omitted; sync maps PRG8 $6000 = PREG[0], fixed
//!   $8000/$A000/$C000/$E000 = 0xA/0xB/0x6/0x7, CHR8 0x0C, mirror MIRR.
//!   Reset bumps the PREG[0]/PREG[1]/PREG[2] BCD-like counter (wrapping u8)
//!   and syncs; Power clears PREG[0..3) only.
//!
//! # Parity notes
//!
//! * The ex-state cells mirror the legacy SFORMAT StateRegs[] arrays
//!   verbatim, in registration order and length: 175 REG(1), MIRR(1); 193
//!   CMD(1), MIRR(1), BANK(1), REGS(8); 221 CMD(2), BANK(2); 232/234 BANK(1),
//!   PREG(1); 601 REG(1), MIRR(1); 602 REGS(4); 603 PREG(4), CREG(1),
//!   MIRR(1).
//! * Runtime-only fields (never in any savestate): 175 delay; 221 ass (the
//!   legacy file-scope static that Reset increments).
//! * Only boards 193 / 221 / 234 / 603 install info->Reset in legacy; the
//!   C++ bridge mirrors that.  All boards install GameStateRestore.
//! * The CMD/BANK cells of board 221 are the legacy uint16 values on the
//!   little-endian hosts this emulator targets.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW, HANDLER_F06_AC08_MIRR,
    HANDLER_F06_AC08_WRITE, HANDLER_F06_BMC64_WRITE_HI, HANDLER_F06_BMC64_WRITE_LO,
    HANDLER_F06_KS7010_WRITE, HANDLER_F06_M175_READ, HANDLER_F06_M175_WRITE1,
    HANDLER_F06_M175_WRITE2, HANDLER_F06_M193_WRITE, HANDLER_F06_M221_WRITE_BANK,
    HANDLER_F06_M221_WRITE_CMD, HANDLER_F06_M232_WRITE_BANK, HANDLER_F06_M232_WRITE_PREG,
    HANDLER_F06_M234_READ_BANK, HANDLER_F06_M234_READ_PREG,
};
use crate::state_cells::StateCells;

/// Legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Mirror modes (cart_class.h): MI_H = 0, MI_V = 1.
const MI_H: u32 = 0;
const MI_V: u32 = 1;

/// Board codes owned by this family (601..603 are the P3 batch 2 sentinels).
pub const BOARD_M175: u32 = 175;
pub const BOARD_M193: u32 = 193;
pub const BOARD_M221: u32 = 221;
pub const BOARD_M232: u32 = 232;
pub const BOARD_M234: u32 = 234;
pub const BOARD_AC08: u32 = 601;
pub const BOARD_BMC64: u32 = 602;
pub const BOARD_KS7010: u32 = 603;

/// Whether this family owns the board.
pub fn owns_board(board: u32) -> bool {
    matches!(
        board,
        BOARD_M175
            | BOARD_M193
            | BOARD_M221
            | BOARD_M232
            | BOARD_M234
            | BOARD_AC08
            | BOARD_BMC64
            | BOARD_KS7010
    )
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F06 and stays valid for the context lifetime.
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

/// Mapper family origF06 state machine.
pub struct F06 {
    board: u32,
    spec: MapperSpec,
    cells: StateCells,
    /// Stable pointers to the cells in legacy registration order.
    ptrs: [*mut u8; 4],
    /// Mapper 175 legacy static delay (never saved).
    delay: u8,
    /// Mapper 221 legacy static ass counter (never saved).
    ass: u16,
}

impl F06 {
    /// Create the cartridge for a supported board, with the legacy cells.
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let board = spec.board;
        if !owns_board(board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 4];
        match board {
            BOARD_M175 => {
                ptrs[0] = add_cell(&mut cells, b"REG\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
            }
            BOARD_M193 => {
                ptrs[0] = add_cell(&mut cells, b"CMD\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
                ptrs[2] = add_cell(&mut cells, b"BANK\0", 1)?;
                ptrs[3] = add_cell(&mut cells, b"REGS\0", 8)?;
            }
            BOARD_M221 => {
                ptrs[0] = add_cell(&mut cells, b"CMD\0", 2)?;
                ptrs[1] = add_cell(&mut cells, b"BANK\0", 2)?;
            }
            BOARD_M232 | BOARD_M234 => {
                ptrs[0] = add_cell(&mut cells, b"BANK\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"PREG\0", 1)?;
            }
            BOARD_AC08 => {
                ptrs[0] = add_cell(&mut cells, b"REG\0", 1)?;
                ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
            }
            BOARD_BMC64 => {
                ptrs[0] = add_cell(&mut cells, b"REGS\0", 4)?;
            }
            BOARD_KS7010 => {
                ptrs[0] = add_cell(&mut cells, b"PREG\0", 4)?;
                ptrs[1] = add_cell(&mut cells, b"CREG\0", 1)?;
                ptrs[2] = add_cell(&mut cells, b"MIRR\0", 1)?;
            }
            _ => return Err(MapperError::BadSpec),
        }
        Ok(Self {
            board,
            spec,
            cells,
            ptrs,
            delay: 0,
            ass: 0,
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

    fn sync175(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg = u32::from(self.u8_at(0, 0));
        let mirr = self.u8_at(1, 0);
        emit(plan, OpKind::SetChr8, 0, 0, reg)?;
        if self.delay == 0 {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, reg)?;
            emit(plan, OpKind::SetPrg8, 0, 0xC000, reg << 1)?;
        }
        emit(plan, OpKind::SetPrg8, 0, 0xE000, (reg << 1) + 1)?;
        emit(
            plan,
            OpKind::SetMirror,
            0,
            u32::from(((mirr & 4) >> 2) ^ 1),
            0,
        )?;
        Ok(())
    }

    fn sync193(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let mirror = u32::from(self.u8_at(1, 0));
        let r = |i: usize| u32::from(self.u8_at(3, i & 7));
        emit(plan, OpKind::SetMirror, 0, mirror ^ 1, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, r(3))?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xD)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, 0xE)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, 0xF)?;
        emit(plan, OpKind::SetChr4, 0, 0x0000, r(0) >> 2)?;
        emit(plan, OpKind::SetChr2, 0, 0x1000, r(1) >> 1)?;
        emit(plan, OpKind::SetChr2, 0, 0x1800, r(2) >> 1)?;
        Ok(())
    }

    fn sync221(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let cmd = u32::from(self.u16_cell(0));
        let bank = u32::from(self.u16_cell(1));
        emit(plan, OpKind::SetMirror, 0, (cmd & 1) ^ 1, 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        let base = (cmd & 0xFC) >> 2;
        if (cmd & 2) != 0 {
            if (cmd & 0x100) != 0 {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, base | bank)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, base | 7)?;
            } else {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, base | (bank & 6))?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, base | ((bank & 6) | 1))?;
            }
        } else {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, base | bank)?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, base | bank)?;
        }
        Ok(())
    }

    fn sync232(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let bank = self.u8_at(0, 0);
        let preg = self.u8_at(1, 0);
        let bbank = u32::from(((bank & 0x10) >> 2) | (bank & 8));
        emit(plan, OpKind::SetPrg16, 0, 0x8000, bbank | u32::from(preg & 3))?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, bbank | 3)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    fn sync234(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let bank = u32::from(self.u8_at(0, 0));
        let preg = u32::from(self.u8_at(1, 0));
        if (bank & 0x40) != 0 {
            emit(plan, OpKind::SetPrg32, 0, 0x8000, (bank & 0xE) | (preg & 1))?;
            emit(
                plan,
                OpKind::SetChr8,
                0,
                0,
                ((bank & 0xE) << 2) | ((preg >> 4) & 7),
            )?;
        } else {
            emit(plan, OpKind::SetPrg32, 0, 0x8000, bank & 0xF)?;
            emit(
                plan,
                OpKind::SetChr8,
                0,
                0,
                ((bank & 0xF) << 2) | ((preg >> 4) & 3),
            )?;
        }
        emit(plan, OpKind::SetMirror, 0, (bank >> 7) ^ 1, 0)?;
        Ok(())
    }

    fn sync_ac08(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg = u32::from(self.u8_at(0, 0));
        let mirr = u32::from(self.u8_at(1, 0));
        emit(plan, OpKind::SetPrg8, 0, 0x6000, reg)?;
        emit(plan, OpKind::SetPrg32r, 1, 0x8000, 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetMirror, 0, mirr, 0)?;
        Ok(())
    }

    fn sync_bmc64(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let r = |i: usize| self.u8_at(0, i & 3);
        let r0 = r(0);
        let r1 = r(1);
        if (r0 & 0x80) != 0 {
            if (r1 & 0x80) != 0 {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, u32::from(r1 & 0x1F))?;
            } else {
                let bank = u32::from(((r1 & 0x1F) << 1) | ((r1 >> 6) & 1));
                emit(plan, OpKind::SetPrg16, 0, 0x8000, bank)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, bank)?;
            }
        } else {
            let bank = u32::from(((r1 & 0x1F) << 1) | ((r1 >> 6) & 1));
            emit(plan, OpKind::SetPrg16, 0, 0xC000, bank)?;
        }
        emit(
            plan,
            OpKind::SetMirror,
            0,
            if (r0 & 0x20) != 0 { MI_H } else { MI_V },
            0,
        )?;
        emit(
            plan,
            OpKind::SetChr8,
            0,
            0,
            (u32::from(r(2)) << 2) | u32::from((r0 >> 1) & 3),
        )?;
        Ok(())
    }

    fn sync_ks7010(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let preg0 = u32::from(self.u8_at(0, 0));
        let mirr = u32::from(self.u8_at(2, 0));
        emit(plan, OpKind::SetPrg8, 0, 0x6000, preg0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, 0xA)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xB)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, 0x6)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, 0x7)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0x0C)?;
        emit(plan, OpKind::SetMirror, 0, mirr, 0)?;
        Ok(())
    }

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.board {
            BOARD_M175 => self.sync175(plan),
            BOARD_M193 => self.sync193(plan),
            BOARD_M221 => self.sync221(plan),
            BOARD_M232 => self.sync232(plan),
            BOARD_M234 => self.sync234(plan),
            BOARD_AC08 => self.sync_ac08(plan),
            BOARD_BMC64 => self.sync_bmc64(plan),
            BOARD_KS7010 => self.sync_ks7010(plan),
            _ => Err(MapperError::BadSpec),
        }
    }

    // ---- phase entry points ------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M175 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.delay = 0;
                emit(plan, OpKind::InstallRead, HANDLER_F06_M175_READ, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M175_WRITE1, 0x8000, 0x8000)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M175_WRITE2, 0xA000, 0xA000)?;
                self.sync_into(plan)
            }
            BOARD_M193 => {
                // Legacy M193Power clears BANK only.
                self.set_u8_at(2, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M193_WRITE, 0x6000, 0x6003)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M221 => {
                self.set_u16_cell(0, 0);
                self.set_u16_cell(1, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M221_WRITE_CMD, 0x8000, 0xBFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M221_WRITE_BANK, 0xC000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M232 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M232_WRITE_BANK, 0x8000, 0xBFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_M232_WRITE_PREG, 0xC000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_M234 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_F06_M234_READ_BANK, 0xFF80, 0xFF9F)?;
                emit(plan, OpKind::InstallRead, HANDLER_F06_M234_READ_PREG, 0xFFE8, 0xFFF7)?;
                Ok(())
            }
            BOARD_AC08 => {
                // Legacy AC08Power clears REG only (not MIRR).
                self.set_u8_at(0, 0, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_AC08_MIRR, 0x4025, 0x4025)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_AC08_WRITE, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_BMC64 => {
                self.set_u8_at(0, 0, 0x80);
                self.set_u8_at(0, 1, 0x43);
                self.set_u8_at(0, 2, 0);
                self.set_u8_at(0, 3, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_BMC64_WRITE_LO, 0x5000, 0x5003)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_BMC64_WRITE_HI, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                Ok(())
            }
            BOARD_KS7010 => {
                // Legacy UNLKS7010Power clears PREG[0..3) only.
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(0, 1, 0);
                self.set_u8_at(0, 2, 0);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_F06_KS7010_WRITE, 0x4020, 0xFFFF)?;
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M193 => Ok(()),
            BOARD_M221 => {
                self.set_u16_cell(0, 0);
                self.set_u16_cell(1, 0);
                self.ass = self.ass.wrapping_add(1);
                // Legacy does not Sync here.
                Ok(())
            }
            BOARD_M234 => {
                self.set_u8_at(0, 0, 0);
                self.set_u8_at(1, 0, 0);
                self.sync_into(plan)
            }
            BOARD_KS7010 => {
                let mut p0 = self.u8_at(0, 0).wrapping_add(1);
                if p0 == 0x10 {
                    p0 = 0;
                    let mut p1 = self.u8_at(0, 1).wrapping_add(1);
                    if p1 == 0x10 {
                        p1 = 0;
                        let p2 = self.u8_at(0, 2).wrapping_add(1);
                        self.set_u8_at(0, 2, p2);
                    }
                    self.set_u8_at(0, 1, p1);
                }
                self.set_u8_at(0, 0, p0);
                self.sync_into(plan)
            }
            _ => Ok(()),
        }
    }

    pub fn read_into(
        &mut self,
        addr: u32,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            BOARD_M175 => {
                if addr == 0xFFFC {
                    self.delay = 0;
                    self.sync_into(plan)?;
                }
                Ok(())
            }
            BOARD_M234 => {
                let a = addr & 0xFFFF;
                if (0xFF80..=0xFF9F).contains(&a) {
                    if self.u8_at(0, 0) == 0 {
                        self.set_u8_at(0, 0, bus_value);
                        self.sync_into(plan)?;
                    }
                } else if (0xFFE8..=0xFFF7).contains(&a) {
                    self.set_u8_at(1, 0, bus_value);
                    self.sync_into(plan)?;
                }
                Ok(())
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
            BOARD_M175 => match addr & 0xFFFF {
                0x8000 => {
                    self.set_u8_at(1, 0, val);
                    self.delay = 1;
                    self.sync_into(plan)
                }
                0xA000 => {
                    self.set_u8_at(0, 0, val & 0x0F);
                    self.delay = 1;
                    self.sync_into(plan)
                }
                _ => Ok(()),
            },
            BOARD_M193 => {
                let i = (addr & 3) as usize;
                self.set_u8_at(3, i, val);
                self.sync_into(plan)
            }
            BOARD_M221 => {
                let a = addr & 0xFFFF;
                if a < 0xC000 {
                    self.set_u16_cell(0, a as u16);
                    if a == 0x80F8 {
                        let ass = u32::from(self.ass);
                        emit(plan, OpKind::SetPrg16, 0, 0x8000, ass)?;
                        emit(plan, OpKind::SetPrg16, 0, 0xC000, ass)?;
                        Ok(())
                    } else {
                        self.sync_into(plan)
                    }
                } else {
                    self.set_u16_cell(1, (a & 7) as u16);
                    self.sync_into(plan)
                }
            }
            BOARD_M232 => {
                if addr < 0xC000 {
                    self.set_u8_at(0, 0, val);
                } else {
                    self.set_u8_at(1, 0, val);
                }
                self.sync_into(plan)
            }
            BOARD_M234 => Ok(()),
            BOARD_AC08 => {
                if addr == 0x4025 {
                    self.set_u8_at(1, 0, ((val >> 3) & 1) ^ 1);
                } else if addr == 0x8001 {
                    self.set_u8_at(0, 0, (val >> 1) & 0x0F);
                } else {
                    self.set_u8_at(0, 0, val & 0x0F);
                }
                self.sync_into(plan)
            }
            BOARD_BMC64 => {
                if (0x5000..=0x5003).contains(&addr) {
                    let i = (addr & 3) as usize;
                    self.set_u8_at(0, i, val);
                } else if addr >= 0x8000 {
                    self.set_u8_at(0, 3, val);
                } else {
                    return Ok(());
                }
                self.sync_into(plan)
            }
            BOARD_KS7010 => {
                if addr == 0x4025 {
                    self.set_u8_at(2, 0, ((val >> 3) & 1) ^ 1);
                    self.sync_into(plan)
                } else {
                    Ok(())
                }
            }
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

    fn b(board: u32) -> F06 {
        F06::new(spec(board)).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(m: &mut F06) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.power_into(&mut p).unwrap();
        ops(&p)
    }

    fn write(m: &mut F06, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.write_into(addr, val, 0, &mut p).unwrap();
        ops(&p)
    }

    fn read(m: &mut F06, addr: u32, bus: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.read_into(addr, bus, &mut p).unwrap();
        ops(&p)
    }

    fn resync(m: &F06) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.resync_into(&mut p).unwrap();
        ops(&p)
    }

    fn reset(m: &mut F06) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.reset_into(&mut p).unwrap();
        ops(&p)
    }

    fn cell_tag(m: &F06, idx: usize) -> String {
        let t = m.cells.tag_at(idx).unwrap();
        String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
    }

    #[test]
    fn owns_only_the_f06_boards() {
        for code in [175u32, 193, 221, 232, 234, 601, 602, 603] {
            assert!(owns_board(code), "board {code}");
            assert!(F06::new(spec(code)).is_ok(), "create board {code}");
        }
        for code in [0u32, 174, 176, 192, 220, 233, 244, 600, 604] {
            assert!(!owns_board(code), "board {code} must not be owned");
            assert_eq!(F06::new(spec(code)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn cells_match_the_legacy_state_regs_order_and_lengths() {
        let expected: [(u32, &[(&str, u32)]); 8] = [
            (175, &[("REG", 1), ("MIRR", 1)]),
            (193, &[("CMD", 1), ("MIRR", 1), ("BANK", 1), ("REGS", 8)]),
            (221, &[("CMD", 2), ("BANK", 2)]),
            (232, &[("BANK", 1), ("PREG", 1)]),
            (234, &[("BANK", 1), ("PREG", 1)]),
            (601, &[("REG", 1), ("MIRR", 1)]),
            (602, &[("REGS", 4)]),
            (603, &[("PREG", 4), ("CREG", 1), ("MIRR", 1)]),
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
    fn board_175_delay_and_read_resync() {
        let mut m = b(175);
        let p = power(&mut m);
        assert_eq!(
            &p[..3],
            &[
                (OpKind::InstallRead as u8, HANDLER_F06_M175_READ, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F06_M175_WRITE1, 0x8000, 0x8000),
                (OpKind::InstallWrite as u8, HANDLER_F06_M175_WRITE2, 0xA000, 0xA000),
            ]
        );
        assert_eq!(
            &p[3..],
            &[
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 1),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        let p = write(&mut m, 0x8000, 0x04);
        assert_eq!(
            p,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 1),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        let p = write(&mut m, 0xA000, 0xF5);
        assert_eq!(m.u8_at(0, 0), 0x05);
        assert_eq!(
            p,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0x05),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0x0B),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        assert!(read(&mut m, 0xFFFB, 0).is_empty());
        let p = read(&mut m, 0xFFFC, 0x60);
        assert_eq!(
            p,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0x05),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0x05),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0x0A),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0x0B),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
    }

    #[test]
    fn board_193_power_write_and_empty_reset() {
        let mut m = b(193);
        m.set_u8_at(3, 3, 0xAB);
        let p = power(&mut m);
        // MIRR cell starts at 0, so Sync maps mirror (0 ^ 1) = 1.
        assert_eq!(p[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xAB));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD));
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xE));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF));
        assert_eq!(p[5], (OpKind::SetChr4 as u8, 0, 0x0000, 0));
        assert_eq!(p[6], (OpKind::SetChr2 as u8, 0, 0x1000, 0));
        assert_eq!(p[7], (OpKind::SetChr2 as u8, 0, 0x1800, 0));
        assert_eq!(
            &p[8..],
            &[
                (OpKind::InstallWrite as u8, HANDLER_F06_M193_WRITE, 0x6000, 0x6003),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!(m.u8_at(2, 0), 0);
        assert_eq!(m.u8_at(3, 3), 0xAB);
        write(&mut m, 0x6001, 0x40);
        assert_eq!(m.u8_at(3, 1), 0x40);
        let p = resync(&m);
        assert_eq!(p[6], (OpKind::SetChr2 as u8, 0, 0x1000, 0x20));
        assert!(reset(&mut m).is_empty());
        assert_eq!(m.u8_at(3, 1), 0x40);
    }

    #[test]
    fn board_221_sync_branches_and_reset_ass() {
        let mut m = b(221);
        let p = power(&mut m);
        assert_eq!(
            &p[..4],
            &[
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
            ]
        );
        write(&mut m, 0xC005, 0);
        assert_eq!(m.u16_cell(1), 5);
        assert_eq!(m.u16_cell(0), 0);
        let p = write(&mut m, 0x8006, 0);
        assert_eq!(m.u16_cell(0), 0x8006);
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 5));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 5));
        write(&mut m, 0x8106, 0);
        let p = resync(&m);
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 5));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        let p = write(&mut m, 0x80F8, 0);
        assert_eq!(
            p,
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
            ]
        );
        assert_eq!(m.u16_cell(0), 0x80F8);
        let p = reset(&mut m);
        assert!(p.is_empty());
        assert_eq!(m.u16_cell(0), 0);
        assert_eq!(m.u16_cell(1), 0);
        let p = write(&mut m, 0x80F8, 0);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 1));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 1));
    }

    #[test]
    fn board_232_bank_formula_and_write_windows() {
        let mut m = b(232);
        let _ = power(&mut m);
        let p = write(&mut m, 0x8000, 0x18);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 12));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 15));
        let p = write(&mut m, 0xC000, 0x02);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 12 | 2));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 12 | 3));
    }

    #[test]
    fn board_234_sync_branches_and_read_latches() {
        let mut m = b(234);
        let p = power(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(
            &p[3..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_F06_M234_READ_BANK, 0xFF80, 0xFF9F),
                (OpKind::InstallRead as u8, HANDLER_F06_M234_READ_PREG, 0xFFE8, 0xFFF7),
            ]
        );
        let p = read(&mut m, 0xFF80, 0x41);
        assert_eq!(m.u8_at(0, 0), 0x41);
        // bank = 0x41: PRG32 = (0x41 & 0xE) | (preg & 1) = 0, CHR8 = 0,
        // mirror = (0x41 >> 7) ^ 1 = 1.
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert!(read(&mut m, 0xFF80, 0x00).is_empty());
        let p = read(&mut m, 0xFFE8, 0x37);
        assert_eq!(m.u8_at(1, 0), 0x37);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, ((0x41u32 & 0xE) << 2) | 3));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        let p = reset(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(m.u8_at(0, 0), 0);
        assert_eq!(m.u8_at(1, 0), 0);
    }

    #[test]
    fn board_ac08_shift_and_mirror() {
        let mut m = b(601);
        let p = power(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0));
        assert_eq!(p[1], (OpKind::SetPrg32r as u8, 1, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
        let p = write(&mut m, 0x8000, 0xFF);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x0F));
        let p = write(&mut m, 0x8001, 0x1F);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x0F));
        write(&mut m, 0x4025, 0x00);
        assert_eq!(m.u8_at(1, 0), 1);
        let p = write(&mut m, 0x4025, 0x08);
        assert_eq!(m.u8_at(1, 0), 0);
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
        write(&mut m, 0x4025, 0x08);
        write(&mut m, 0x8000, 0x05);
        let p = power(&mut m);
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(m.u8_at(0, 0), 0);
        assert_eq!(m.u8_at(1, 0), 0);
    }

    #[test]
    fn board_bmc64_power_seed_and_branches() {
        let mut m = b(602);
        let p = power(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 7));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, MI_V, 0));
        assert_eq!(p[3], (OpKind::SetChr8 as u8, 0, 0, 0));
        let p = write(&mut m, 0x5001, 0x81);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        write(&mut m, 0x5002, 0x3F);
        let p = write(&mut m, 0x5000, 0xA1);
        assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(p[1], (OpKind::SetMirror as u8, 0, MI_H, 0));
        assert_eq!(
            p[2],
            (OpKind::SetChr8 as u8, 0, 0, (0x3Fu32 << 2) | ((0xA1u32 >> 1) & 3))
        );
        let p = write(&mut m, 0x5000, 0x07);
        // r0 = 0x07: PRG16 $C000 only, bank = ((0x81 & 0x1F) << 1) | ((0x81 >> 6) & 1) = 2.
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0xC000, 2));
        assert_eq!(p[1], (OpKind::SetMirror as u8, 0, MI_V, 0));
        assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, (0x3Fu32 << 2) | ((0x07u32 >> 1) & 3)));
        let p = write(&mut m, 0x8000, 0xAB);
        assert_eq!(m.u8_at(0, 3), 0xAB);
        assert_eq!(
            p[2],
            (OpKind::SetChr8 as u8, 0, 0, (0x3Fu32 << 2) | ((0x07u32 >> 1) & 3))
        );
    }

    #[test]
    fn board_ks7010_reset_carry_and_write_filter() {
        let mut m = b(603);
        let p = power(&mut m);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0));
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xA));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0xB));
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x6));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0x7));
        assert_eq!(p[5], (OpKind::SetChr8 as u8, 0, 0, 0x0C));
        assert_eq!(p[6], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(
            &p[7..],
            &[
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F06_KS7010_WRITE, 0x4020, 0xFFFF),
            ]
        );
        assert!(write(&mut m, 0x4020, 0x55).is_empty());
        let p = write(&mut m, 0x4025, 0x00);
        assert_eq!(m.u8_at(2, 0), 1);
        assert_eq!(p[6], (OpKind::SetMirror as u8, 0, 1, 0));
        m.set_u8_at(0, 0, 0x0F);
        m.set_u8_at(0, 1, 0x05);
        m.set_u8_at(0, 2, 0x02);
        let p = reset(&mut m);
        assert_eq!(m.u8_at(0, 0), 0);
        assert_eq!(m.u8_at(0, 1), 6);
        assert_eq!(m.u8_at(0, 2), 2);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0));
        assert_eq!(p.len(), 7);
        m.set_u8_at(0, 0, 0x0F);
        m.set_u8_at(0, 1, 0x0F);
        let _ = reset(&mut m);
        assert_eq!(m.u8_at(0, 0), 0);
        assert_eq!(m.u8_at(0, 1), 0);
        assert_eq!(m.u8_at(0, 2), 3);
        m.set_u8_at(0, 3, 0x77);
        let _ = power(&mut m);
        assert_eq!(m.u8_at(0, 3), 0x77);
        assert_eq!(m.u8_at(1, 0), 0);
        assert_eq!(m.u8_at(2, 0), 1);
    }

    #[test]
    fn unaffected_boards_have_empty_reset_and_snapshot_is_strategy_a() {
        for code in [175u32, 232, 601, 602] {
            let mut m = b(code);
            assert!(reset(&mut m).is_empty(), "board {code} reset");
        }
        let m = b(193);
        let mut dst = [0u8; STATE_LEN];
        assert_eq!(m.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &193u32.to_le_bytes());
        assert_eq!(m.snapshot_into(&mut [0u8; 4]).err(), Some(MapperError::BadState));
    }
}
