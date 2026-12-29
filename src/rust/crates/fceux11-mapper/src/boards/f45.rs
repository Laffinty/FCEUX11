//! Mapper family F45 (origF45, current generator F42) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/novel.cpp` (UNIF NovelDiamond9999999in1, board
//! code 614).
//!
//! * one ex-state cell `L1` (1); no SetupCartMapping at Init (begin empty);
//! * power (= legacy NovelReset): install write handler 229 on $8000-$FFFF,
//!   CartBR read on $8000-$FFFF, setprg32($8000, 0), setchr8(0);
//! * write: latch = A & 0xFF; DoNovel(): setprg32($8000, latch & 3),
//!   setchr8(latch & 7);
//! * resync (GameStateRestore): DoNovel(); no legacy Reset;
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F45_WRITE,
};
use crate::state_cells::StateCells;

/// UNIF-only board code for NovelDiamond9999999in1 (P3 batch 2 worker C
/// sentinel).
pub const BOARD_UNIF_NOVEL: u32 = 614;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Whether the ABI spec's board belongs to the F45 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_UNIF_NOVEL
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: pointer from a StateCells buffer owned by this F45.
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

/// Mapper family F45 state machine (UNIF NovelDiamond9999999in1).
pub struct F45 {
    spec: MapperSpec,
    cells: StateCells,
    latch: *mut u8,
}

impl F45 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let latch = cells.add(b"L1\0", 1).map_err(|_| MapperError::BadSpec)?;
        Ok(Self { spec, cells, latch })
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

    pub fn latch(&self) -> u8 {
        rd(self.latch)
    }

    /// Legacy DoNovel(): setprg32(0x8000, latch & 3); setchr8(latch & 7).
    fn do_novel(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latch = rd(self.latch);
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (latch & 3) as u32)?;
        emit(plan, OpKind::SetChr8, 0, 0, (latch & 7) as u32)?;
        Ok(())
    }

    /// Legacy Novel_Init has no Init-phase mapping.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy NovelReset (installed as info->Power).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F45_WRITE, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    /// Legacy NovelWrite: latch = A & 0xFF; DoNovel().
    pub fn write_into(
        &mut self,
        addr: u32,
        _val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        wr(self.latch, (addr & 0xFF) as u8);
        self.do_novel(plan)
    }

    /// Legacy Novel_Init sets no info->Reset.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy NovelRestore: DoNovel().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.do_novel(plan)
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

    fn make() -> F45 {
        F45::new(spec(BOARD_UNIF_NOVEL)).unwrap()
    }

    #[test]
    fn owns_only_novel() {
        assert!(owns_board(614));
        for board in [0u32, 613, 615, 103, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F45");
        }
        assert_eq!(F45::new(spec(613)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn has_the_single_l1_cell() {
        let b = make();
        assert_eq!(b.cells.len(), 1);
        assert_eq!(b.cells.tag_at(0), Some(&b"L1\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(1));
        assert_eq!(b.latch(), 0);
    }

    #[test]
    fn begin_is_empty() {
        let b = make();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn power_installs_both_windows_and_zeroes_the_mapping() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x8005, 0, 0, &mut plan).unwrap();
        assert_eq!(b.latch(), 5);
        b.power_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::InstallWrite as u8, HANDLER_P3_F45_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // NovelReset does not clear the latch cell (legacy leaves it alone).
        assert_eq!(b.latch(), 5);
    }

    #[test]
    fn write_latches_the_low_address_byte_and_ignores_the_value() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x8005, 0xEE, 0, &mut plan).unwrap();
        assert_eq!(b.latch(), 0x05);
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 5),
            ]
        );
        // Mask: latch & 3 for PRG32, latch & 7 for CHR8.
        b.write_into(0x80FF, 0x00, 0, &mut plan).unwrap();
        assert_eq!(b.latch(), 0xFF);
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 3),
                (OpKind::SetChr8 as u8, 0, 0, 7),
            ]
        );
    }

    #[test]
    fn resync_replays_do_novel_and_reset_is_empty() {
        let mut b = make();
        let mut plan = Plan::new();
        b.write_into(0x8102, 0, 0, &mut plan).unwrap();
        assert_eq!(b.latch(), 0x02);
        b.resync_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 2),
                (OpKind::SetChr8 as u8, 0, 0, 2),
            ]
        );
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        assert_eq!(b.latch(), 0x02);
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
