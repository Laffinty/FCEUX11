//! mapper 168 (F47, P3 batch 1) on the Rust backend.
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: src/boards/168.cpp.  The board is a tiny discrete-logic
//! mapper:
//!
//! * one write register at \$B000 (reg & 0x0f selects the 4 KiB CHR high
//!   bank inside the board's 64 KiB CHR-RAM, reg >> 6 selects the 16 KiB PRG
//!   low bank; the high 16 KiB PRG bank is always the last bank, ~0);
//! * dummy write windows at \$4020-\$7FFF, \$F000 and \$F080 (handler id
//!   144: empty plan);
//! * one read window \$8000-\$FFFF (CartBR, engine handler id 0);
//! * a 64 KiB CHR-RAM referenced through CHR chip 0x10.  Legacy allocates
//!   it in Mapper168_Init with FCEU_gmalloc (which runs FCEU_MemoryRand with
//!   default_zero=true) and maps it there with
//!   SetupCartCHRMapping(0x10, CHRRAM, 65536, 1) at Init time -- NOT in
//!   Power.  The Rust board mirrors that phase split: begin() emits the
//!   SetupChrMapping op (23) and the bridge calls apply_begin() from
//!   F47RustInit; power() only emits the Sync mapping + handler installs.
//! * two savestate chunks in legacy registration order: REGS(1) then
//!   CRAM(65536), matching AddExState(&StateRegs, ...) followed by
//!   AddExState(CHRRAM, 65536, 0, "CRAM").
//! * a 16-byte MapperStrategyA state body (mapper_number, mirror,
//!   wram_size, battery_wram_size), byte-identical to
//!   tests/fixtures/golden_mapper/mapper168.bin.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F47_M168_DUMMY,
    HANDLER_F47_M168_WRITE,
};
use crate::state_cells::StateCells;

/// The only iNES board this module owns.
pub const BOARD_F47: u32 = 168;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy CHRRAMSIZE = 8192 * 8.
pub const CRAM_LEN: usize = 65536;

/// Number of ex-state cells: REGS then CRAM.
pub const CELL_COUNT: usize = 2;

/// CHR chip the board's CHR-RAM is mapped on (legacy chip 0x10).
pub const CHIP_CRAM: u8 = 0x10;

/// Ops emitted by begin(): the Init-phase SetupChrMapping.
pub const BEGIN_OP_COUNT: usize = 1;

/// Ops emitted by power(): 4 Sync ops + 5 handler installs.
pub const POWER_OP_COUNT: usize = 9;

/// Whether the ABI spec's board is the one this module owns.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_F47
}

/// Family view of the ABI spec.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct F47Spec {
    pub mapper_number: u32,
    pub mirror: u32,
    pub battery: u8,
    pub wram_size_hdr: i32,
    pub bat_wram_hdr: i32,
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F47 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

/// Mapper 168 state machine.
pub struct F47 {
    spec: F47Spec,
    cells: StateCells,
    reg: *mut u8,
    cram: *mut u8,
}

impl F47 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if spec.board != BOARD_F47 {
            return Err(MapperError::BadSpec);
        }
        let fam = F47Spec {
            mapper_number: spec.mapper_number,
            mirror: spec.mirror,
            battery: spec.battery,
            wram_size_hdr: spec.wram_size_hdr,
            bat_wram_hdr: spec.bat_wram_hdr,
        };
        let mut cells = StateCells::new();
        // Exact legacy registration order: AddExState(&StateRegs, ~0, 0, 0)
        // (the REGS chunk) runs before AddExState(CHRRAM, 65536, 0, "CRAM").
        let reg = add_cell(&mut cells, b"REGS\0", 1)?;
        let cram = add_cell(&mut cells, b"CRAM\0", CRAM_LEN)?;
        Ok(Self { spec: fam, cells, reg, cram })
    }

    pub fn spec(&self) -> &F47Spec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Stable address of the CRAM cell (tests / bridge).
    pub fn cram_ptr(&self) -> *mut u8 {
        self.cram
    }

    // ---- legacy Sync() -----------------------------------------------------

    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg = rd(self.reg);
        // setchr4r(0x10, 0x0000, 0)
        emit(plan, OpKind::SetChr4r, CHIP_CRAM, 0x0000, 0)?;
        // setchr4r(0x10, 0x1000, reg & 0x0f)
        emit(plan, OpKind::SetChr4r, CHIP_CRAM, 0x1000, (reg & 0x0F) as u32)?;
        // setprg16(0x8000, reg >> 6)
        emit(plan, OpKind::SetPrg16, 0, 0x8000, (reg >> 6) as u32)?;
        // setprg16(0xC000, ~0) -- unmasked !0u32, the engine masks to the
        // last 16 KiB bank.
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        Ok(())
    }

    // ---- phase entry points ------------------------------------------------

    /// Legacy Mapper168_Init phase: SetupCartCHRMapping(0x10, CHRRAM, 65536, 1).
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_chr_mapping(
            CHIP_CRAM,
            mem_cell(1),
            CRAM_LEN as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy M168Power: reg = 0; Sync(); then install the four write
    /// windows and the $8000-$FFFF CartBR read window in legacy order.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        wr(self.reg, 0);
        self.sync(plan)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F47_M168_DUMMY, 0x4020, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F47_M168_WRITE, 0xB000, 0xB000)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F47_M168_DUMMY, 0xF000, 0xF000)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F47_M168_DUMMY, 0xF080, 0xF080)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        Ok(())
    }

    /// Legacy M168Write: reg = V; Sync().  Legacy M168Dummy is a no-op
    /// (empty plan) on $4020-$7FFF, $F000 and $F080.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match addr {
            0xB000 => {
                wr(self.reg, val);
                self.sync(plan)
            }
            0x4020..=0x7FFF | 0xF000 | 0xF080 => Ok(()),
            _ => Err(MapperError::BadSpec),
        }
    }

    /// Legacy StateRestore: Sync() from the live reg cell.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.sync(plan)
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
    use crate::dispatch::MapperBoard;
    use crate::events::EVENT_HBLANK;
    use crate::plan::{OpKind, Plan};

    fn spec() -> MapperSpec {
        MapperSpec {
            board: 168,
            mapper_number: 168,
            prg_banks_16k: 1,
            chr_banks_8k: 0,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 16,
            chr_kb: 0,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn b() -> F47 {
        F47::new(spec()).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn write(b: &mut F47, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        b.write_into(addr, val, &mut p).unwrap();
        ops(&p)
    }

    fn cell_len(b: &F47, idx: usize) -> u32 {
        b.cells.len_at(idx).unwrap()
    }

    fn cell_cap(b: &F47, idx: usize) -> u32 {
        b.cells.capacity_at(idx).unwrap()
    }

    fn cell_tag(b: &F47, idx: usize) -> String {
        let t = b.cells.tag_at(idx).unwrap();
        String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
    }

    #[test]
    fn board_ownership_is_only_board_168() {
        assert_eq!(BOARD_F47, 168);
        assert!(owns_board(168));
        assert!(!owns_board(167));
        assert!(!owns_board(169));
        assert!(!owns_board(0));
        assert!(!owns_board(90));
        let mut s = spec();
        s.board = 90;
        assert_eq!(F47::new(s).err(), Some(MapperError::BadSpec));
        let mut s = spec();
        s.board = 167;
        assert_eq!(F47::new(s).err(), Some(MapperError::BadSpec));
        assert!(F47::new(spec()).is_ok());
    }

    #[test]
    fn cells_match_the_legacy_regs_then_cram_order_and_lengths() {
        let board = b();
        assert_eq!(board.cells.len(), CELL_COUNT);
        assert_eq!(CELL_COUNT, 2);
        assert_eq!(cell_tag(&board, 0), "REGS");
        assert_eq!(cell_len(&board, 0), 1);
        assert_eq!(cell_cap(&board, 0), 1);
        assert_eq!(cell_tag(&board, 1), "CRAM");
        assert_eq!(cell_len(&board, 1), CRAM_LEN as u32);
        assert_eq!(cell_cap(&board, 1), CRAM_LEN as u32);
        assert_eq!(CRAM_LEN, 65536);
        assert_eq!(board.cram_ptr(), board.cells.ptr_at(1).unwrap());
        // StateCells::add zero-initialises; RAMInitOption 0/2 legacy CRAM is
        // zero-filled by FCEU_gmalloc -> FCEU_MemoryRand(..., true).
        assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0);
        let cram = board.cells.ptr_at(1).unwrap();
        let mut all_zero = true;
        for i in 0..CRAM_LEN {
            if unsafe { *cram.add(i) } != 0 {
                all_zero = false;
                break;
            }
        }
        assert!(all_zero, "the CRAM cell starts zero-filled");
    }

    #[test]
    fn begin_emits_the_init_phase_setup_chr_mapping() {
        let board = b();
        let mut plan = Plan::new();
        plan.len = 3;
        board.begin(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got, vec![(OpKind::SetupChrMapping as u8, 0x10, mem_cell(1) as u32, 0x8001_0000)]);
        assert_eq!(BEGIN_OP_COUNT, 1);
        assert_eq!(mem_cell(1), 2, "CRAM is cell index 1 -> source id 2");
        assert_eq!(0x8001_0000u32, 65536u32 | (1u32 << 31));
    }

    #[test]
    fn power_plan_installs_sync_then_handlers_in_legacy_order() {
        let mut board = b();
        // Dirty reg must be reset to 0 by power.
        write(&mut board, 0xB000, 0xAB);
        assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0xAB);
        let mut plan = Plan::new();
        plan.len = 5;
        board.power_into(&mut plan).unwrap();
        assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0);
        let got = ops(&plan);
        assert_eq!(got.len(), POWER_OP_COUNT);
        assert_eq!(POWER_OP_COUNT, 9);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr4r as u8, 0x10, 0x0000, 0),
                (OpKind::SetChr4r as u8, 0x10, 0x1000, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
                (OpKind::InstallWrite as u8, HANDLER_F47_M168_DUMMY, 0x4020, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_F47_M168_WRITE, 0xB000, 0xB000),
                (OpKind::InstallWrite as u8, HANDLER_F47_M168_DUMMY, 0xF000, 0xF000),
                (OpKind::InstallWrite as u8, HANDLER_F47_M168_DUMMY, 0xF080, 0xF080),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );
    }

    #[test]
    fn write_b000_sets_reg_and_emits_sync() {
        let mut board = b();
        let mut plan = Plan::new();
        plan.len = 2;
        board.write_into(0xB000, 0x01, &mut plan).unwrap();
        assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0x01);
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetChr4r as u8, 0x10, 0x0000, 0),
                (OpKind::SetChr4r as u8, 0x10, 0x1000, 1),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
            ]
        );
    }

    #[test]
    fn write_b000_covers_the_chr_and_prg_bits_of_every_value() {
        let mut board = b();
        for v in [0x0Fu8, 0x3F, 0xFF, 0x00, 0x40, 0x82, 0xC7, 0x51] {
            let got = write(&mut board, 0xB000, v);
            assert_eq!(rd(board.cells.ptr_at(0).unwrap()), v);
            assert_eq!(
                got,
                vec![
                    (OpKind::SetChr4r as u8, 0x10, 0x0000, 0),
                    (OpKind::SetChr4r as u8, 0x10, 0x1000, (v & 0x0F) as u32),
                    (OpKind::SetPrg16 as u8, 0, 0x8000, (v >> 6) as u32),
                    (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
                ],
                "value {v:#04x}"
            );
        }
    }

    #[test]
    fn dummy_write_windows_are_empty_plans_and_other_addresses_are_rejected() {
        let mut board = b();
        write(&mut board, 0xB000, 0x82);
        for addr in [0x4020u32, 0x4021, 0x5000, 0x7FFE, 0x7FFF, 0xF000, 0xF080] {
            let mut plan = Plan::new();
            plan.len = 4;
            board.write_into(addr, 0xFF, &mut plan).unwrap();
            assert_eq!(plan.len, 0, "dummy window {addr:#06x} must be a no-op");
            assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0x82);
        }
        for addr in [0x401Fu32, 0x8000, 0xAFFF, 0xB001, 0xF001, 0xF081, 0xFFFF] {
            let mut plan = Plan::new();
            plan.len = 2;
            assert_eq!(
                board.write_into(addr, 0xFF, &mut plan),
                Err(MapperError::BadSpec),
                "unbound address {addr:#06x}"
            );
            assert_eq!(plan.len, 0);
            assert_eq!(rd(board.cells.ptr_at(0).unwrap()), 0x82);
        }
    }

    #[test]
    fn resync_uses_the_live_reg_cell() {
        let mut board = b();
        write(&mut board, 0xB000, 0x82);
        let mut plan = Plan::new();
        board.resync_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetChr4r as u8, 0x10, 0x0000, 0),
                (OpKind::SetChr4r as u8, 0x10, 0x1000, 2),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 2),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
            ]
        );
        // A savestate loader writes straight through the cell pointer.
        wr(board.cells.ptr_at(0).unwrap(), 0x41);
        board.resync_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetChr4r as u8, 0x10, 0x0000, 0),
                (OpKind::SetChr4r as u8, 0x10, 0x1000, 1),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 1),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
            ]
        );
    }

    #[test]
    fn snapshot_is_the_legacy_16_byte_strategy_a_body() {
        let board = b();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(board.snapshot_into(&mut dst).unwrap(), 16);
        let mut want = Vec::new();
        for v in [168u32, 0, 0, 0] {
            want.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(&dst[..], &want[..]);

        let mut s = spec();
        s.mirror = 3;
        s.battery = 1;
        s.wram_size_hdr = 0x1234;
        s.bat_wram_hdr = 0x2000;
        let board2 = F47::new(s).unwrap();
        let mut dst2 = [0u8; 16];
        board2.snapshot_into(&mut dst2).unwrap();
        let mut want2 = Vec::new();
        for v in [168u32, 3, 0x1234, 0x2000] {
            want2.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(&dst2[..], &want2[..]);

        let mut short = [0u8; 8];
        assert_eq!(board.snapshot_into(&mut short), Err(MapperError::BadState));
        assert_eq!(state_len(&board), 16);
    }

    fn state_len(b: &F47) -> usize {
        b.state_len()
    }

    #[test]
    fn meta_reports_the_strategy_a_fields() {
        let mut s = spec();
        s.battery = 1;
        let mut board = F47::new(s).unwrap();
        let m = MapperBoard::meta(&mut board);
        assert_eq!(m.mapper_number, 168);
        assert!(m.battery);
        assert!(m.wram.is_null());
        assert_eq!(m.wram_len, 0);
        assert!(!m.wram_enabled);
        assert!(m.latche_ptr.is_null());
        assert_eq!(m.latche_len, 0);
        assert!(m.dipswitch_ptr.is_null());
        assert!(!m.bus_conflict);
    }

    #[test]
    fn default_read_event_and_reset_are_empty_plans() {
        let mut board = b();
        let mut plan = Plan::new();
        plan.len = 3;
        MappingProbe::read(&mut board, 0x8000, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "mapper 168 has no custom read handler plan");
        plan.len = 3;
        MappingProbe::event(&mut board, EVENT_HBLANK, 10, 10, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "mapper 168 has no timed events");
        plan.len = 3;
        MappingProbe::reset(&mut board, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "mapper 168 has no Reset handler");
        plan.len = 3;
        board.begin(&mut plan).unwrap();
        assert_eq!(plan.len, BEGIN_OP_COUNT as u32);
    }

    struct MappingProbe;
    impl MappingProbe {
        fn read(b: &mut F47, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
            MapperBoard::read(b, addr, bus_value, plan)
        }
        fn event(b: &mut F47, kind: u32, a: u32, bb: u32, plan: &mut Plan) -> Result<(), MapperError> {
            MapperBoard::event(b, kind, a, bb, plan)
        }
        fn reset(b: &mut F47, plan: &mut Plan) -> Result<(), MapperError> {
            MapperBoard::reset(b, plan)
        }
    }

    #[test]
    fn cram_cell_is_live_state_that_power_and_writes_do_not_clear() {
        let mut board = b();
        let cram = board.cram_ptr();
        // A savestate loader writes straight through the cell pointer.
        unsafe {
            *cram = 0x11;
            *cram.add(CRAM_LEN - 1) = 0x22;
        }
        let mut plan = Plan::new();
        board.power_into(&mut plan).unwrap();
        board.write_into(0xB000, 0xFF, &mut plan).unwrap();
        assert_eq!(unsafe { *cram }, 0x11);
        assert_eq!(unsafe { *cram.add(CRAM_LEN - 1) }, 0x22);
        // The cell exposes the full 64 KiB to the C ABI.
        assert_eq!(cell_len(&board, 1), 65536);
    }
}
