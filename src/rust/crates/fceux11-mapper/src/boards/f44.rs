//! Mapper family F44 (origF44, current generator F41) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/dream.cpp` (UNIF DREAMTECH01, board code 613).
//!
//! * one ex-state cell `LATC` (1); no SetupCartMapping at Init (begin empty);
//! * power: LATC = 0; Sync(); setchr8(0); CartBR read $8000-$FFFF; write
//!   handler 228 at the single address $5020;
//! * Sync(): setprg16($8000, LATC), setprg16($C000, 8);
//! * write $5020: LATC = V & 7; Sync();
//! * resync (GameStateRestore): Sync(); no legacy Reset;
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F44_WRITE,
};
use crate::state_cells::StateCells;

/// UNIF-only board code for DREAMTECH01 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_DREAM: u32 = 613;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// The single write address legacy DREAMWrite is installed on.
pub const WRITE_ADDR: u32 = 0x5020;

/// Whether the ABI spec's board belongs to the F44 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_UNIF_DREAM
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: pointer from a StateCells buffer owned by this F44.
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

/// Mapper family F44 state machine (UNIF DREAMTECH01).
pub struct F44 {
    spec: MapperSpec,
    cells: StateCells,
    latche: *mut u8,
}

impl F44 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let latche = cells.add(b"LATC\0", 1).map_err(|_| MapperError::BadSpec)?;
        Ok(Self { spec, cells, latche })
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

    pub fn latche(&self) -> u8 {
        rd(self.latche)
    }

    /// Legacy Sync(): setprg16(0x8000, latche); setprg16(0xC000, 8).
    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latche = rd(self.latche) as u32;
        emit(plan, OpKind::SetPrg16, 0, 0x8000, latche)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, 8)?;
        Ok(())
    }

    /// Legacy DreamTech01_Init has no Init-phase mapping.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy DREAMPower.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        wr(self.latche, 0);
        self.sync(plan)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F44_WRITE, WRITE_ADDR, WRITE_ADDR)?;
        Ok(())
    }

    /// Legacy DREAMWrite at $5020: latche = V & 7; Sync().
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if addr == WRITE_ADDR {
            wr(self.latche, val & 7);
            self.sync(plan)?;
        }
        Ok(())
    }

    /// Legacy DreamTech01_Init sets no info->Reset.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy Restore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync(plan)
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

    fn make() -> F44 {
        F44::new(spec(BOARD_UNIF_DREAM)).unwrap()
    }

    #[test]
    fn owns_only_dreamtech01() {
        assert!(owns_board(613));
        for board in [0u32, 612, 614, 103, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F44");
        }
        assert_eq!(F44::new(spec(612)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn has_the_single_latc_cell() {
        let b = make();
        assert_eq!(b.cells.len(), 1);
        assert_eq!(b.cells.tag_at(0), Some(&b"LATC\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(1));
        assert_eq!(b.latche(), 0);
    }

    #[test]
    fn begin_is_empty() {
        let b = make();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn power_resets_latche_and_installs_the_windows() {
        let mut b = make();
        {
            let mut plan = Plan::new();
            b.write_into(0x5020, 0x07, 0, &mut plan).unwrap();
        }
        assert_eq!(b.latche(), 7);
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        assert_eq!(b.latche(), 0);
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 8),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F44_WRITE, 0x5020, 0x5020),
            ]
        );
    }

    #[test]
    fn write_5020_masks_to_three_bits_and_syncs() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x5020, 0xFF, 0, &mut plan).unwrap();
        assert_eq!(b.latche(), 7);
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 7),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 8),
            ]
        );
        // Neighbouring addresses are outside the single-address window.
        b.write_into(0x5021, 0x01, 0, &mut plan).unwrap();
        assert_eq!(b.latche(), 7);
        assert_eq!(plan.len, 0);
        b.write_into(0x5020, 0x0A, 0, &mut plan).unwrap();
        assert_eq!(b.latche(), 2);
    }

    #[test]
    fn resync_replays_sync_and_reset_is_empty() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x5020, 0x05, 0, &mut plan).unwrap();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 5),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 8),
            ]
        );
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        assert_eq!(b.latche(), 5);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let b = make();
        let mut snap = [0u8; 16];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(0, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        let mut small = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
    }
}
