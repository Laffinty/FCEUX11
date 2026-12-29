//! Mapper family F21 (origF21, current generator F18) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources: `src/boards/103.cpp` (iNES 103) and
//! `src/boards/ks7030.cpp` (UNIF KS7030, board code 611).
//!
//! * iNES 103: cells `WRAM` (16384), `REG0`, `REG1`, `REG2` in legacy
//!   registration order; Init calls `SetupCartPRGMapping(0x10, WRAM, 16384,
//!   1)` (begin() op 22).  Power zeroes reg0/reg1/reg2, Sync(), then
//!   installs the seven legacy windows.  Sync(): setchr8(0), setprg8($8000,
//!   0xC), setprg8($E000, 0xF); reg2 & 0x10 ? {setprg8($6000, reg0),
//!   setprg8($A000, 0xD), setprg8($C000, 0xE)} : {setprg8r(0x10, $6000, 0),
//!   setprg4($A000, 0x1A), setprg2($B000, 0x36), setprg2r(0x10, $B800, 4),
//!   setprg2r(0x10, $C000, 5), setprg2r(0x10, $C800, 6), setprg2r(0x10,
//!   $D000, 7), setprg2($D800, 0x3B)}; setmirror(reg1 ^ 1).
//!   The patchwork else branch is expressed with the existing op kinds only
//!   (same final 2 KiB page table, same is_ram bits):
//!     setprg8(0xA000, 0xD)             -> pages 0x34/0x35 at A000/A800
//!     setprg4r(0, 0xB000, 27)          -> page 0x36 at B000, 0x37 at B800
//!     setprg4r(0, 0xD000, 29)          -> page 0x3A at D000, 0x3B at D800
//!     setprg4r(0x10, 0xB800, 2)        -> WRAM pages 4/5 at B800/C000
//!     setprg4r(0x10, 0xC800, 3)        -> WRAM pages 6/7 at C800/D000
//!   (the fourth op's B800/C000 overwrite the temporary chip-0 pages and the
//!   fifth overwrites D000, leaving the exact legacy map).
//! * UNIF KS7030 (board 611): cells `WRAM` (8192), `REG0`, `REG1`; no
//!   SetupCartPRGMapping in legacy (begin() is empty).  Power sets
//!   reg0 = reg1 = 0xFF, Sync(), then installs the seven legacy windows.
//!   Sync(): setchr8(0), setprg32($8000, ~0), setprg4($B800, reg0),
//!   setprg4($C800, 8 + reg1).  Write0 (handler 221, $8000-$8FFF) stores
//!   `A & 7`; Write1 (handler 222, $9000-$9FFF) stores `A & 15`.
//! * resync (GameStateRestore): Sync() for both boards.
//! * no legacy Reset on either board; snapshot is the 16-byte StrategyA body.
//! * the RAM-write handlers (103: 214/215, KS: 219/220) and the 103 RAM
//!   windows are executed in the C++ bridge, which owns the direct cell
//!   buffer + CartBW forwarding (no op kind writes into a cell today).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F21_KS7030_RAM_READ0,
    HANDLER_P3_F21_KS7030_RAM_READ1, HANDLER_P3_F21_KS7030_RAM_WRITE0,
    HANDLER_P3_F21_KS7030_RAM_WRITE1, HANDLER_P3_F21_KS7030_WRITE0,
    HANDLER_P3_F21_KS7030_WRITE1, HANDLER_P3_F21_M103_RAM_WRITE0,
    HANDLER_P3_F21_M103_RAM_WRITE1, HANDLER_P3_F21_M103_WRITE0,
    HANDLER_P3_F21_M103_WRITE1, HANDLER_P3_F21_M103_WRITE2,
};
use crate::state_cells::StateCells;

/// iNES board 103.
pub const BOARD_M103: u32 = 103;
/// UNIF-only board code for KS7030 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_KS7030: u32 = 611;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy 103 WRAMSIZE = 16384.
pub const WRAM_LEN_103: usize = 16384;
/// Legacy KS7030 WRAMSIZE = 8192.
pub const WRAM_LEN_KS7030: usize = 8192;
/// PRG chip the 103 WRAM is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// Number of ex-state chunks on 103: WRAM, REG0, REG1, REG2.
pub const CELL_COUNT_103: usize = 4;
/// Number of ex-state chunks on KS7030: WRAM, REG0, REG1.
pub const CELL_COUNT_KS7030: usize = 3;

/// Whether the ABI spec's board belongs to the F21 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M103 | BOARD_UNIF_KS7030)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F21 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family F21 state machine (iNES 103 + UNIF KS7030).
pub struct F21 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    wram: *mut u8,
    reg0: *mut u8,
    reg1: *mut u8,
    reg2: *mut u8,
}

impl F21 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        if board == BOARD_M103 {
            // Legacy order: AddExState(WRAM, 16384, 0, "WRAM") then
            // AddExState(&StateRegs, ...) -> REG0, REG1, REG2.
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_103)?;
            let reg0 = add_cell(&mut cells, b"REG0\0", 1)?;
            let reg1 = add_cell(&mut cells, b"REG1\0", 1)?;
            let reg2 = add_cell(&mut cells, b"REG2\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                reg0,
                reg1,
                reg2,
            })
        } else {
            // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then
            // AddExState(&StateRegs, ...) -> REG0, REG1.
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_KS7030)?;
            let reg0 = add_cell(&mut cells, b"REG0\0", 1)?;
            let reg1 = add_cell(&mut cells, b"REG1\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                reg0,
                reg1,
                reg2: core::ptr::null_mut(),
            })
        }
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.board
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Stable address of the WRAM cell (bridge fill / tests).
    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    pub fn reg0(&self) -> u8 { rd(self.reg0) }
    pub fn reg1(&self) -> u8 { rd(self.reg1) }
    pub fn reg2(&self) -> u8 {
        if self.reg2.is_null() { 0 } else { rd(self.reg2) }
    }

    /// Legacy Sync() of 103.cpp.
    fn sync_103(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg0 = rd(self.reg0);
        let reg1 = rd(self.reg1);
        let reg2 = rd(self.reg2);
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, 0xC)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, 0xF)?;
        if (reg2 & 0x10) != 0 {
            emit(plan, OpKind::SetPrg8, 0, 0x6000, reg0 as u32)?;
            emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xD)?;
            emit(plan, OpKind::SetPrg8, 0, 0xC000, 0xE)?;
        } else {
            // setprg8r(0x10, 0x6000, 0)
            emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
            // setprg8(0xA000, 0xD) covers A000/A800 with chip-0 pages 0x34/0x35
            emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xD)?;
            // setprg4(0xB000, 27) covers B000 with chip-0 page 0x36 (and B800
            // with 0x37, overwritten by the WRAM setprg4r below)
            emit(plan, OpKind::SetPrg4r, 0, 0xB000, 27)?;
            // setprg4(0xD000, 29) covers D000/D800 with chip-0 pages 0x3A/0x3B
            emit(plan, OpKind::SetPrg4r, 0, 0xD000, 29)?;
            // setprg2r(0x10, B800/C000, 4/5) expressed as one setprg4r(2)
            emit(plan, OpKind::SetPrg4r, CHIP_WRAM, 0xB800, 2)?;
            // setprg2r(0x10, C800/D000, 6/7) expressed as one setprg4r(3)
            emit(plan, OpKind::SetPrg4r, CHIP_WRAM, 0xC800, 3)?;
        }
        emit(plan, OpKind::SetMirror, 0, (reg1 ^ 1) as u32, 0)?;
        Ok(())
    }

    /// Legacy Sync() of ks7030.cpp.
    fn sync_ks(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg0 = rd(self.reg0);
        let reg1 = rd(self.reg1);
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, !0u32)?;
        emit(plan, OpKind::SetPrg4r, 0, 0xB800, reg0 as u32)?;
        emit(plan, OpKind::SetPrg4r, 0, 0xC800, 8 + reg1 as u32)?;
        Ok(())
    }

    /// Legacy Init phase: 103 does SetupCartPRGMapping(0x10, WRAM, 16384, 1);
    /// KS7030 has no Init-phase mapping (begin() is empty).
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M103 {
            plan.push(PlanOp::setup_prg_mapping(
                CHIP_WRAM,
                mem_cell(0),
                WRAM_LEN_103 as u32,
                true,
            ))?;
        }
        Ok(())
    }

    /// Legacy M103Power / UNLKS7030Power.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M103 {
            wr(self.reg0, 0);
            wr(self.reg1, 0);
            wr(self.reg2, 0);
            self.sync_103(plan)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_M103_RAM_WRITE0, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_M103_RAM_WRITE1, 0xB800, 0xD7FF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_M103_WRITE0, 0x8000, 0x8FFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_M103_WRITE1, 0xE000, 0xEFFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_M103_WRITE2, 0xF000, 0xFFFF)?;
            return Ok(());
        }
        wr(self.reg0, 0xFF);
        wr(self.reg1, 0xFF);
        self.sync_ks(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3_F21_KS7030_RAM_READ0, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_KS7030_RAM_WRITE0, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_KS7030_WRITE0, 0x8000, 0x8FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_KS7030_WRITE1, 0x9000, 0x9FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3_F21_KS7030_RAM_READ1, 0xB800, 0xD7FF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F21_KS7030_RAM_WRITE1, 0xB800, 0xD7FF)?;
        Ok(())
    }

    /// Register-write handlers forwarded through the ABI:
    /// 103: 8000-8FFF -> reg0 = V & 0xf; E000-EFFF -> reg1 = (V >> 3) & 1;
    ///      F000-FFFF -> reg2 = V.
    /// KS7030: 8000-8FFF -> reg0 = A & 7; 9000-9FFF -> reg1 = A & 15.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M103 {
            match addr {
                0x8000..=0x8FFF => {
                    wr(self.reg0, val & 0x0F);
                    self.sync_103(plan)?;
                }
                0xE000..=0xEFFF => {
                    wr(self.reg1, (val >> 3) & 1);
                    self.sync_103(plan)?;
                }
                0xF000..=0xFFFF => {
                    wr(self.reg2, val);
                    self.sync_103(plan)?;
                }
                _ => {}
            }
            return Ok(());
        }
        match addr {
            0x8000..=0x8FFF => {
                wr(self.reg0, (addr & 7) as u8);
                self.sync_ks(plan)?;
            }
            0x9000..=0x9FFF => {
                wr(self.reg1, (addr & 15) as u8);
                self.sync_ks(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M103 {
            self.sync_103(plan)
        } else {
            self.sync_ks(plan)
        }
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
    use crate::plan::{OpKind, Plan};
    use crate::state::encode_snapshot;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: if board == BOARD_UNIF_KS7030 { 0 } else { board },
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

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn power(b: &mut F21) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F21, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn begin(b: &F21) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F21) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_103_and_611() {
        assert!(owns_board(103));
        assert!(owns_board(611));
        for board in [0u32, 102, 104, 77, 181, 610, 612] {
            assert!(!owns_board(board), "board {board} must not be owned by F21");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(F21::new(spec(610)).err(), Some(MapperError::BadSpec));
        assert_eq!(F21::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b = F21::new(spec(BOARD_M103)).unwrap();
        assert_eq!(b.cells.len(), CELL_COUNT_103);
        assert_eq!(b.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(WRAM_LEN_103 as u32));
        assert_eq!(b.cells.tag_at(1), Some(&b"REG0\0"[..]));
        assert_eq!(b.cells.len_at(1), Some(1));
        assert_eq!(b.cells.tag_at(2), Some(&b"REG1\0"[..]));
        assert_eq!(b.cells.len_at(2), Some(1));
        assert_eq!(b.cells.tag_at(3), Some(&b"REG2\0"[..]));
        assert_eq!(b.cells.len_at(3), Some(1));
        assert!(!b.wram_ptr().is_null());

        let k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        assert_eq!(k.cells.len(), CELL_COUNT_KS7030);
        assert_eq!(k.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(k.cells.len_at(0), Some(WRAM_LEN_KS7030 as u32));
        assert_eq!(k.cells.tag_at(1), Some(&b"REG0\0"[..]));
        assert_eq!(k.cells.len_at(1), Some(1));
        assert_eq!(k.cells.tag_at(2), Some(&b"REG1\0"[..]));
        assert_eq!(k.cells.len_at(2), Some(1));
    }

    #[test]
    fn begin_103_maps_the_wram_chip_and_ks7030_has_none() {
        let b = F21::new(spec(BOARD_M103)).unwrap();
        assert_eq!(
            begin(&b),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                WRAM_LEN_103 as u32 | 0x8000_0000
            )]
        );
        let k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        assert!(begin(&k).is_empty());
    }

    #[test]
    fn power_103_emits_sync_plus_seven_windows() {
        let mut b = F21::new(spec(BOARD_M103)).unwrap();
        write(&mut b, 0x8000, 0x0F);
        write(&mut b, 0xE000, 0x08);
        write(&mut b, 0xF000, 0x10);
        assert_eq!((b.reg0(), b.reg1(), b.reg2()), (0x0F, 1, 0x10));
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xC),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 27),
                (OpKind::SetPrg4r as u8, 0, 0xD000, 29),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xB800, 2),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xC800, 3),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_M103_RAM_WRITE0, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_M103_RAM_WRITE1, 0xB800, 0xD7FF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_M103_WRITE0, 0x8000, 0x8FFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_M103_WRITE1, 0xE000, 0xEFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_M103_WRITE2, 0xF000, 0xFFFF),
            ]
        );
        assert_eq!((b.reg0(), b.reg1(), b.reg2()), (0, 0, 0));
    }

    #[test]
    fn write_103_register_windows_and_branch_sync() {
        let mut b = F21::new(spec(BOARD_M103)).unwrap();
        power(&mut b);

        // reg0 = V & 0x0F, else branch (reg2 = 0): 10 ops.
        let got = write(&mut b, 0x8FFF, 0xFF);
        assert_eq!(b.reg0(), 0x0F);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xC),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 27),
                (OpKind::SetPrg4r as u8, 0, 0xD000, 29),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xB800, 2),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xC800, 3),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );

        // reg1 = (V >> 3) & 1 -> mirror = reg1 ^ 1.
        let got = write(&mut b, 0xE000, 0x00);
        assert_eq!(b.reg1(), 0);
        assert_eq!(got.last().copied(), Some((OpKind::SetMirror as u8, 0, 1, 0)));
        let got = write(&mut b, 0xE000, 0x08);
        assert_eq!(b.reg1(), 1);
        assert_eq!(got.last().copied(), Some((OpKind::SetMirror as u8, 0, 0, 0)));
        let got = write(&mut b, 0xEFFF, 0xF8);
        assert_eq!(b.reg1(), 1);
        assert_eq!(got.last().copied(), Some((OpKind::SetMirror as u8, 0, 0, 0)));

        // reg2 bit4 switches to the branch map (7 ops).
        let got = write(&mut b, 0xF000, 0x10);
        assert_eq!(b.reg2(), 0x10);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xC),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF),
                (OpKind::SetPrg8 as u8, 0, 0x6000, 0x0F),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0xE),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        // reg2 = V is stored unmasked; 0x0F keeps the else branch.
        let got = write(&mut b, 0xFFFF, 0x0F);
        assert_eq!(b.reg2(), 0x0F);
        assert!(got.contains(&(OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0)));
        // Outside the three windows nothing changes.
        assert!(write(&mut b, 0x9000, 0xAA).is_empty());
        assert!(write(&mut b, 0x6000, 0xAA).is_empty());
    }

    #[test]
    fn power_ks_sets_ff_regs_and_installs_the_seven_windows() {
        let mut k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        write(&mut k, 0x8001, 0); // reg0 = 1
        write(&mut k, 0x9000, 0); // reg1 = 0
        assert_eq!((k.reg0(), k.reg1()), (1, 0));
        assert_eq!(
            power(&mut k),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, !0u32),
                (OpKind::SetPrg4r as u8, 0, 0xB800, 0xFF),
                (OpKind::SetPrg4r as u8, 0, 0xC800, 0x107),
                (OpKind::InstallRead as u8, HANDLER_P3_F21_KS7030_RAM_READ0, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_KS7030_RAM_WRITE0, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_KS7030_WRITE0, 0x8000, 0x8FFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_KS7030_WRITE1, 0x9000, 0x9FFF),
                (OpKind::InstallRead as u8, HANDLER_P3_F21_KS7030_RAM_READ1, 0xB800, 0xD7FF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F21_KS7030_RAM_WRITE1, 0xB800, 0xD7FF),
            ]
        );
        assert_eq!((k.reg0(), k.reg1()), (0xFF, 0xFF));
    }

    #[test]
    fn write_ks_uses_the_address_masks() {
        let mut k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        power(&mut k);
        // $8001 -> reg0 = A & 7 = 1.
        assert_eq!(
            write(&mut k, 0x8001, 0x00),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, !0u32),
                (OpKind::SetPrg4r as u8, 0, 0xB800, 1),
                (OpKind::SetPrg4r as u8, 0, 0xC800, 8 + 0xFF),
            ]
        );
        assert_eq!(k.reg0(), 1);
        // $8FFF -> reg0 = 7 (address bits only, V ignored).
        assert_eq!(write(&mut k, 0x8FFF, 0xAB)[2], (OpKind::SetPrg4r as u8, 0, 0xB800, 7));
        assert_eq!(k.reg0(), 7);
        // $9005 -> reg1 = A & 15 = 5 -> 8 + 5 = 13.
        assert_eq!(write(&mut k, 0x9005, 0xCD)[3], (OpKind::SetPrg4r as u8, 0, 0xC800, 13));
        assert_eq!(k.reg1(), 5);
        // $9FFF -> reg1 = 15 -> 8 + 15 = 23.
        assert_eq!(write(&mut k, 0x9FFF, 0x00)[3], (OpKind::SetPrg4r as u8, 0, 0xC800, 23));
        assert_eq!(k.reg1(), 15);
        // Outside the two windows nothing changes.
        assert!(write(&mut k, 0xA000, 0x99).is_empty());
        assert!(write(&mut k, 0x6000, 0x99).is_empty());
    }

    #[test]
    fn resync_replays_sync_and_reset_is_empty() {
        let mut b = F21::new(spec(BOARD_M103)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x03);
        write(&mut b, 0xE000, 0x00);
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xC),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 27),
                (OpKind::SetPrg4r as u8, 0, 0xD000, 29),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xB800, 2),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xC800, 3),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        let mut plan = Plan::new();
        plan.len = 2;
        MapperBoard::reset(&mut b, &mut plan).unwrap();
        assert_eq!(plan.len, 0);

        let mut k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        power(&mut k);
        write(&mut k, 0x8002, 0);
        assert_eq!(
            resync(&k),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, !0u32),
                (OpKind::SetPrg4r as u8, 0, 0xB800, 2),
                (OpKind::SetPrg4r as u8, 0, 0xC800, 8 + 0xFF),
            ]
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let k = F21::new(spec(BOARD_UNIF_KS7030)).unwrap();
        let mut snap = [0u8; 16];
        assert_eq!(k.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(0, 0, 0, 0, &mut want);
        assert_eq!(snap, want);

        let b = F21::new(spec(BOARD_M103)).unwrap();
        let mut snap2 = [0u8; 16];
        assert_eq!(b.snapshot_into(&mut snap2).unwrap(), 16);
        let mut want2 = [0u8; 16];
        encode_snapshot(103, 0, 0, 0, &mut want2);
        assert_eq!(snap2, want2);
        let mut small = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
    }
}
