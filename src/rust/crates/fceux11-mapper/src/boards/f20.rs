//! Mapper family F20 (origF20, current generator F17) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources: `src/boards/77.cpp` (iNES 77) and
//! `src/boards/ghostbusters63in1.cpp` (UNIF Ghostbusters63in1, board code
//! 610).
//!
//! * iNES 77: ex-state cells `CRAM` (6144) then `LATC` (1); Init calls
//!   `SetupCartCHRMapping(0x10, CHRRAM, 6144, 1)` (begin() op 23).  Power
//!   resets LATC, Sync(), then installs CartBR read and write handler 211 on
//!   $8000-$FFFF.  Sync(): setprg32($8000, LATC & 7), setchr2($0000,
//!   LATC >> 4), setchr2r(0x10, $0800, 2), setchr4r(0x10, $1000, 0).
//! * UNIF Ghostbusters63in1 (board 610): cells `CROM` (8192, dummy PRG chip
//!   0x10, non-RAM), `REGS` (2), `BANK` (1); Init calls
//!   `SetupCartPRGMapping(0x10, CHRROM, 8192, 0)` (begin() op 22).  Power
//!   clears reg[0..1] (BANK is left alone, matching legacy), Sync(), then
//!   installs read handler 213 and write handler 212 on $8000-$FFFF.  Reset
//!   clears reg[0..1] only (no Sync).  Write: `reg[A & 1] = V; bank =
//!   ((reg0 & 0x80) >> 7) | ((reg1 & 1) << 1);` Sync().  Sync(): banks =
//!   [0, 0, 1, 2]; reg0 & 0x20 ? two setprg16r : one setprg32r on chip
//!   banks[bank]; reg1 & 2 ? setchr8r(0x10, 0) : setchr8(0); setmirror((reg0
//!   & 0x40) >> 6).
//! * resync (GameStateRestore): Sync() for both boards.
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F20_GHOST_READ,
    HANDLER_P3_F20_GHOST_WRITE, HANDLER_P3_F20_M77_WRITE,
};
use crate::state_cells::StateCells;

/// iNES board 77.
pub const BOARD_M77: u32 = 77;
/// UNIF-only board code for Ghostbusters63in1 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_GHOST: u32 = 610;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy 77 CHRRAMSIZE = 6 * 1024.
pub const CRAM_LEN: usize = 6 * 1024;
/// Legacy Ghostbusters63in1 CHRROMSIZE = 8192 (dummy CHRROM, VRAM disable).
pub const CROM_LEN: usize = 8192;

/// CHR chip the 77 CHR-RAM is mapped on (legacy chip 0x10).
pub const CHIP_CRAM: u8 = 0x10;
/// PRG chip the Ghostbusters63in1 dummy CROM is mapped on.
pub const CHIP_CROM: u8 = 0x10;

/// Number of ex-state chunks on 77: CRAM(6144), LATC(1).
pub const CELL_COUNT_77: usize = 2;
/// Number of ex-state chunks on 610: CROM(8192), REGS(2), BANK(1).
pub const CELL_COUNT_GHOST: usize = 3;

/// Whether the ABI spec's board belongs to the F20 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M77 | BOARD_UNIF_GHOST)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F20 and stays valid for the context lifetime.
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

/// Mapper family F20 state machine (iNES 77 + UNIF Ghostbusters63in1).
pub struct F20 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    // 77
    cram: *mut u8,
    latche: *mut u8,
    // 610
    crom: *mut u8,
    regs: *mut u8,
    bank: *mut u8,
}

impl F20 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        if board == BOARD_M77 {
            // Legacy order: AddExState(CHRRAM, 6144, 0, "CRAM") then
            // AddExState(&StateRegs, ...) -> LATC(1).
            let cram = add_cell(&mut cells, b"CRAM\0", CRAM_LEN)?;
            let latche = add_cell(&mut cells, b"LATC\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                cram,
                latche,
                crom: core::ptr::null_mut(),
                regs: core::ptr::null_mut(),
                bank: core::ptr::null_mut(),
            })
        } else {
            // Legacy order: AddExState(CHRROM, 8192, 0, "CROM") then
            // AddExState(&StateRegs, ...) -> REGS(2), BANK(1).
            let crom = add_cell(&mut cells, b"CROM\0", CROM_LEN)?;
            let regs = add_cell(&mut cells, b"REGS\0", 2)?;
            let bank = add_cell(&mut cells, b"BANK\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                cram: core::ptr::null_mut(),
                latche: core::ptr::null_mut(),
                crom,
                regs,
                bank,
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

    /// Stable address of the 77 CRAM cell (bridge fill / tests).
    pub fn cram_ptr(&self) -> *mut u8 {
        self.cram
    }

    /// Stable address of the 610 CROM cell (bridge fill / tests).
    pub fn crom_ptr(&self) -> *mut u8 {
        self.crom
    }

    pub fn latche(&self) -> u8 {
        if self.latche.is_null() { 0 } else { rd(self.latche) }
    }

    pub fn reg0(&self) -> u8 {
        if self.regs.is_null() { 0 } else { rd(self.regs) }
    }

    pub fn reg1(&self) -> u8 {
        if self.regs.is_null() { 0 } else { rd(off(self.regs, 1)) }
    }

    pub fn bank(&self) -> u8 {
        if self.bank.is_null() { 0 } else { rd(self.bank) }
    }

    /// Legacy Sync() of 77.cpp.
    fn sync_77(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latche = rd(self.latche);
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (latche & 7) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0000, (latche >> 4) as u32)?;
        emit(plan, OpKind::SetChr2r, CHIP_CRAM, 0x0800, 2)?;
        emit(plan, OpKind::SetChr4r, CHIP_CRAM, 0x1000, 0)?;
        Ok(())
    }

    /// Legacy Sync() of ghostbusters63in1.cpp.
    fn sync_ghost(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg0 = rd(self.regs);
        let reg1 = rd(off(self.regs, 1));
        let bank = rd(self.bank) as usize;
        const BANKS: [u8; 4] = [0, 0, 1, 2];
        let chip = BANKS[bank & 3];
        if (reg0 & 0x20) != 0 {
            emit(plan, OpKind::SetPrg16r, chip, 0x8000, (reg0 & 0x1F) as u32)?;
            emit(plan, OpKind::SetPrg16r, chip, 0xC000, (reg0 & 0x1F) as u32)?;
        } else {
            emit(plan, OpKind::SetPrg32r, chip, 0x8000, ((reg0 >> 1) & 0x0F) as u32)?;
        }
        if (reg1 & 2) != 0 {
            emit(plan, OpKind::SetChr8r, CHIP_CROM, 0, 0)?;
        } else {
            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        }
        emit(plan, OpKind::SetMirror, 0, ((reg0 & 0x40) >> 6) as u32, 0)?;
        Ok(())
    }

    /// Legacy Init phase: SetupCartCHRMapping for 77, SetupCartPRGMapping for
    /// Ghostbusters63in1.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M77 {
            plan.push(PlanOp::setup_chr_mapping(
                CHIP_CRAM,
                mem_cell(0),
                CRAM_LEN as u32,
                true,
            ))?;
        } else {
            plan.push(PlanOp::setup_prg_mapping(
                CHIP_CROM,
                mem_cell(0),
                CROM_LEN as u32,
                false,
            ))?;
        }
        Ok(())
    }

    /// Legacy M77Power / BMCGhostbusters63in1Power.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M77 {
            wr(self.latche, 0);
            self.sync_77(plan)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_P3_F20_M77_WRITE, 0x8000, 0xFFFF)?;
            return Ok(());
        }
        // Legacy BMCGhostbusters63in1Power: reg[0] = reg[1] = 0; Sync();
        // (BANK is deliberately not reset: legacy leaves it untouched.)
        wr(self.regs, 0);
        wr(off(self.regs, 1), 0);
        self.sync_ghost(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3_F20_GHOST_READ, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F20_GHOST_WRITE, 0x8000, 0xFFFF)?;
        Ok(())
    }

    /// Legacy M77Write / BMCGhostbusters63in1Write.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M77 {
            wr(self.latche, val);
            return self.sync_77(plan);
        }
        wr(off(self.regs, (addr & 1) as usize), val);
        let reg0 = rd(self.regs);
        let reg1 = rd(off(self.regs, 1));
        let bank = ((reg0 & 0x80) >> 7) | ((reg1 & 1) << 1);
        wr(self.bank, bank);
        self.sync_ghost(plan)
    }

    /// Legacy BMCGhostbusters63in1Reset: clear reg[0..1] only, no Sync.
    /// 77 has no legacy Reset, so its reset plan is always empty.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_UNIF_GHOST {
            wr(self.regs, 0);
            wr(off(self.regs, 1), 0);
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M77 {
            self.sync_77(plan)
        } else {
            self.sync_ghost(plan)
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
            mapper_number: if board == BOARD_UNIF_GHOST { 0 } else { board },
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

    fn power(b: &mut F20) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F20, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn begin(b: &F20) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F20) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_board_matches_only_77_and_610() {
        assert!(owns_board(77));
        assert!(owns_board(610));
        for board in [0u32, 1, 76, 78, 103, 181, 185, 609, 611, 616] {
            assert!(!owns_board(board), "board {board} must not be owned by F20");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(F20::new(spec(609)).err(), Some(MapperError::BadSpec));
        assert_eq!(F20::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b77 = F20::new(spec(BOARD_M77)).unwrap();
        assert_eq!(b77.cells.len(), CELL_COUNT_77);
        assert_eq!(b77.cells.tag_at(0), Some(&b"CRAM\0"[..]));
        assert_eq!(b77.cells.len_at(0), Some(CRAM_LEN as u32));
        assert_eq!(b77.cells.tag_at(1), Some(&b"LATC\0"[..]));
        assert_eq!(b77.cells.len_at(1), Some(1));
        assert!(!b77.cram_ptr().is_null());

        let g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        assert_eq!(g.cells.len(), CELL_COUNT_GHOST);
        assert_eq!(g.cells.tag_at(0), Some(&b"CROM\0"[..]));
        assert_eq!(g.cells.len_at(0), Some(CROM_LEN as u32));
        assert_eq!(g.cells.tag_at(1), Some(&b"REGS\0"[..]));
        assert_eq!(g.cells.len_at(1), Some(2));
        assert_eq!(g.cells.tag_at(2), Some(&b"BANK\0"[..]));
        assert_eq!(g.cells.len_at(2), Some(1));
        assert!(!g.crom_ptr().is_null());
    }

    #[test]
    fn begin_77_emits_the_init_phase_chr_mapping() {
        let b = F20::new(spec(BOARD_M77)).unwrap();
        assert_eq!(
            begin(&b),
            vec![(
                OpKind::SetupChrMapping as u8,
                CHIP_CRAM,
                mem_cell(0) as u32,
                CRAM_LEN as u32 | 0x8000_0000
            )]
        );
    }

    #[test]
    fn begin_610_emits_the_init_phase_prg_mapping() {
        let b = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        assert_eq!(
            begin(&b),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_CROM,
                mem_cell(0) as u32,
                CROM_LEN as u32
            )]
        );
    }

    #[test]
    fn power_77_resets_latche_and_installs_both_windows() {
        let mut b = F20::new(spec(BOARD_M77)).unwrap();
        write(&mut b, 0x8000, 0xAB);
        assert_eq!(b.latche(), 0xAB);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2r as u8, CHIP_CRAM, 0x0800, 2),
                (OpKind::SetChr4r as u8, CHIP_CRAM, 0x1000, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F20_M77_WRITE, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!(b.latche(), 0);
    }

    #[test]
    fn write_77_latches_the_value_and_syncs() {
        let mut b = F20::new(spec(BOARD_M77)).unwrap();
        power(&mut b);
        assert_eq!(
            write(&mut b, 0xBFFF, 0x5A),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x5A & 7),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0x5A >> 4),
                (OpKind::SetChr2r as u8, CHIP_CRAM, 0x0800, 2),
                (OpKind::SetChr4r as u8, CHIP_CRAM, 0x1000, 0),
            ]
        );
        assert_eq!(b.latche(), 0x5A);
        // A second write at an aliased address latches the new value.
        assert_eq!(write(&mut b, 0xFFFF, 0xF3)[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 3));
        assert_eq!(b.latche(), 0xF3);
    }

    #[test]
    fn power_610_clears_regs_but_not_bank() {
        let mut g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        // reg[0] = 0x00, reg[1] = 0x01 -> bank = 2.
        write(&mut g, 0x8000, 0x00);
        write(&mut g, 0x8001, 0x01);
        assert_eq!(g.bank(), 2);
        assert_eq!(
            power(&mut g),
            vec![
                // bank = 2 -> banks[2] = 1 (the chip id), reg0 = 0 -> PRG32 mode.
                (OpKind::SetPrg32r as u8, 1, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_P3_F20_GHOST_READ, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F20_GHOST_WRITE, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!((g.reg0(), g.reg1(), g.bank()), (0, 0, 2));
    }

    #[test]
    fn ghost_write_updates_reg_and_bank_then_syncs() {
        let mut g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        // reg[0] = 0x3F -> bit5 set (PRG16 mode), bit7 = 0, mirror = 0.
        assert_eq!(
            write(&mut g, 0x8000, 0x3F),
            vec![
                (OpKind::SetPrg16r as u8, 0, 0x8000, 0x1F),
                (OpKind::SetPrg16r as u8, 0, 0xC000, 0x1F),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        assert_eq!((g.reg0(), g.reg1(), g.bank()), (0x3F, 0, 0));

        // reg[1] = 0x03 -> bank = 2 and bit1 -> setchr8r(0x10, 0).
        assert_eq!(
            write(&mut g, 0x8001, 0x03),
            vec![
                // bank = 2 -> chip banks[2] = 1.
                (OpKind::SetPrg16r as u8, 1, 0x8000, 0x1F),
                (OpKind::SetPrg16r as u8, 1, 0xC000, 0x1F),
                (OpKind::SetChr8r as u8, CHIP_CROM, 0, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        assert_eq!((g.reg0(), g.reg1(), g.bank()), (0x3F, 0x03, 2));

        // reg[0] = 0x7F -> bit6 mirror, reg[1] keeps bit1.
        assert_eq!(
            write(&mut g, 0x8000, 0x7F),
            vec![
                (OpKind::SetPrg16r as u8, 1, 0x8000, 0x1F),
                (OpKind::SetPrg16r as u8, 1, 0xC000, 0x1F),
                (OpKind::SetChr8r as u8, CHIP_CROM, 0, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );

        // reg[0] = 0x40 -> PRG32 mode, (0x40 >> 1) & 0x0F = 0.
        assert_eq!(
            write(&mut g, 0x8000, 0x40),
            vec![
                (OpKind::SetPrg32r as u8, 1, 0x8000, 0),
                (OpKind::SetChr8r as u8, CHIP_CROM, 0, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );

        // reg[0] = 0x80 -> bank = 1 | (1 << 1) = 3 -> banks[3] = 2.
        assert_eq!(
            write(&mut g, 0x8000, 0x80)[0],
            (OpKind::SetPrg32r as u8, 2, 0x8000, 0)
        );
        assert_eq!(g.bank(), 3);
        // reg[1] = 0x00 -> bank = 1 | 0 = 1 -> banks[1] = 0.
        assert_eq!(
            write(&mut g, 0x8001, 0x00)[0],
            (OpKind::SetPrg32r as u8, 0, 0x8000, 0)
        );
        assert_eq!(g.bank(), 1);
        // reg[0] = 0x80, reg[1] = 0x01 -> bank = 1 | 2 = 3 -> chip 2.
        assert_eq!(
            write(&mut g, 0x8001, 0x01)[0],
            (OpKind::SetPrg32r as u8, 2, 0x8000, 0)
        );
        assert_eq!(g.bank(), 3);
        // reg[0] = 0x00, reg[1] = 0x01 -> bank = 0 | 2 = 2 -> chip 1.
        assert_eq!(
            write(&mut g, 0x8000, 0x00)[0],
            (OpKind::SetPrg32r as u8, 1, 0x8000, 0)
        );
        assert_eq!(g.bank(), 2);
        // reg[0] = 0x00, reg[1] = 0x00 -> bank = 0 -> chip 0.
        assert_eq!(
            write(&mut g, 0x8001, 0x00)[0],
            (OpKind::SetPrg32r as u8, 0, 0x8000, 0)
        );
        assert_eq!(g.bank(), 0);
    }

    #[test]
    fn ghost_reset_clears_regs_only() {
        let mut g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        write(&mut g, 0x8000, 0x3F);
        write(&mut g, 0x8001, 0x03);
        assert_eq!(g.bank(), 2);
        let mut plan = Plan::new();
        plan.len = 3;
        g.reset_into(&mut plan).unwrap();
        assert_eq!((g.reg0(), g.reg1(), g.bank()), (0, 0, 2));
        assert_eq!(plan.len, 0, "legacy BMCGhostbusters63in1Reset does not sync");
        // 77 has no reset at all (empty plan, latch untouched).
        let mut b = F20::new(spec(BOARD_M77)).unwrap();
        write(&mut b, 0x8000, 0x02);
        let mut plan2 = Plan::new();
        plan2.len = 2;
        b.reset_into(&mut plan2).unwrap();
        assert_eq!(plan2.len, 0);
        assert_eq!(b.latche(), 0x02);
    }

    #[test]
    fn resync_replays_sync_from_live_state() {
        let mut g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        write(&mut g, 0x8000, 0xA0); // bit5=1, bit7=1; reg[1]=0.5 -> bank 1
        write(&mut g, 0x8001, 0x01); // reg[1] bit0=1 -> bank 3 -> banks[3] = 2
        assert_eq!(g.bank(), 3);
        assert_eq!(
            resync(&g),
            vec![
                (OpKind::SetPrg16r as u8, 2, 0x8000, 0),
                (OpKind::SetPrg16r as u8, 2, 0xC000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        let mut b = F20::new(spec(BOARD_M77)).unwrap();
        write(&mut b, 0x8000, 0x03);
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 3),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2r as u8, CHIP_CRAM, 0x0800, 2),
                (OpKind::SetChr4r as u8, CHIP_CRAM, 0x1000, 0),
            ]
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let g = F20::new(spec(BOARD_UNIF_GHOST)).unwrap();
        let mut snap = [0xAAu8; 16];
        assert_eq!(g.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(0, 0, 0, 0, &mut want);
        assert_eq!(snap, want);

        let b77 = F20::new(spec(BOARD_M77)).unwrap();
        let mut snap77 = [0u8; 16];
        assert_eq!(b77.snapshot_into(&mut snap77).unwrap(), 16);
        let mut want77 = [0u8; 16];
        encode_snapshot(77, 0, 0, 0, &mut want77);
        assert_eq!(snap77, want77);

        let mut small = [0u8; 15];
        assert_eq!(b77.snapshot_into(&mut small).err(), Some(MapperError::BadState));
        let mut plan = Plan::new();
        assert!(MapperBoard::reset(&mut F20::new(spec(BOARD_UNIF_GHOST)).unwrap(), &mut plan).is_ok());
    }
}
