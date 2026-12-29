//! Mapper family F43 (origF43, current generator F40) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/rt-01.cpp` (UNIF RT-01, board code 612).
//!
//! * no ex-state cells, no Close / Reset / GameStateRestore;
//! * power: setprg16($8000, 0), setprg16($C000, 0), four setchr2 pages
//!   ($0000/$0800/$1000/$1800, bank 0), then read handler 227 on
//!   $8000-$FFFF (the "weak bits" read: $CE80-$CEFF and $FE80-$FEFF
//!   return `0xF2 | (xoroshiro128plus_next() & 0x0D)`, otherwise CartBR);
//! * no write handlers;
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{OpKind, Plan, PlanOp, HANDLER_P3_F43_READ};
use crate::state_cells::StateCells;

/// UNIF-only board code for RT-01 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_RT01: u32 = 612;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Whether the ABI spec's board belongs to the F43 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_UNIF_RT01
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family F43 state machine (UNIF RT-01).
pub struct F43 {
    spec: MapperSpec,
    cells: StateCells,
}

impl F43 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        Ok(Self { spec, cells: StateCells::new() })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.spec.board
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy UNLRT01_Init has no Init-phase mapping.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy UNLRT01Power.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, 0)?;
        emit(plan, OpKind::SetChr2, 0, 0x0000, 0)?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, 0)?;
        emit(plan, OpKind::SetChr2, 0, 0x1000, 0)?;
        emit(plan, OpKind::SetChr2, 0, 0x1800, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3_F43_READ, 0x8000, 0xFFFF)?;
        Ok(())
    }

    /// No write handlers are installed (empty plan for any address).
    pub fn write_into(
        &mut self,
        _addr: u32,
        _val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy UNLRT01_Init sets no info->Reset.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy has no GameStateRestore; the ABI resync is an empty plan.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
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
            mapper_number: 0,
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

    fn make() -> F43 {
        F43::new(spec(BOARD_UNIF_RT01)).unwrap()
    }

    #[test]
    fn owns_only_rt01() {
        assert!(owns_board(612));
        for board in [0u32, 611, 613, 103, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F43");
        }
        assert_eq!(F43::new(spec(613)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn has_no_ex_state_cells() {
        let b = make();
        assert_eq!(b.cells.len(), 0);
        assert_eq!(b.state_len(), 16);
    }

    #[test]
    fn begin_is_empty() {
        let b = make();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn power_emits_the_six_mapping_ops_and_the_read_handler() {
        let mut b = make();
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr2 as u8, 0, 0x1000, 0),
                (OpKind::SetChr2 as u8, 0, 0x1800, 0),
                (OpKind::InstallRead as u8, HANDLER_P3_F43_READ, 0x8000, 0xFFFF),
            ]
        );
    }

    #[test]
    fn write_reset_and_resync_are_empty_plans() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x8000, 0x12, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        b.resync_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let b = make();
        let mut snap = [0xAAu8; 16];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(0, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        let mut small = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
    }
}
