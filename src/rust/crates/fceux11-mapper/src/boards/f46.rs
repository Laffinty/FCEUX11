//! Mapper family F46 (origF46, current generator F41) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/malee.cpp` (UNIF MARIO1-MALEE2, board code 615).
//!
//! * one ex-state cell `WRAM` (2048); legacy Init calls
//!   `FCEU_MemoryRand(WRAM, 2048, true)` (the bridge replays that fill on the
//!   cell buffer at init) and `SetupCartPRGMapping(0x10, WRAM, 2048, 1)`
//!   (begin() emits op 22);
//! * power: legacy calls `setprg2r(0x10, $7000, 0)`, installs CartBR read on
//!   $8000-$FFFF, $6000-$67FF and $7000-$77FF, CartBW write on $7000-$77FF,
//!   `setprg2r(1, $6000, 0)`, `setprg32($8000, 0)`, `setchr8(0)`;
//!   the 2 KiB page maps are emitted as op 27 `SetPrg2r` in the legacy order;
//! * legacy has no board write handler (only CartBW), no Reset, no Close and
//!   no GameStateRestore; the ABI resync / reset plans are empty.  Handler id
//!   230 is reserved for this family by the P3 batch 2 allocation table but
//!   is not installed by any legacy entry point;
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// UNIF-only board code for MARIO1-MALEE2 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_MALEE: u32 = 615;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy `WRAM[2048]`.
pub const WRAM_LEN: usize = 2048;

/// PRG chip the WRAM buffer is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// Legacy `setprg2r(1, $6000, 0)` selects chip 1 (the loader's second PRG
/// chip; null on carts that do not configure it, exactly like legacy).
pub const CHIP_PRG1: u8 = 1;

/// Number of ex-state chunks: WRAM(2048).
pub const CELL_COUNT: usize = 1;

/// Whether the ABI spec's board belongs to the F46 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_UNIF_MALEE
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: pointer from a StateCells buffer owned by this F46.
    unsafe { *p }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family F46 state machine (UNIF MARIO1-MALEE2).
pub struct F46 {
    spec: MapperSpec,
    cells: StateCells,
    wram: *mut u8,
}

impl F46 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let wram = cells.add(b"WRAM\0", WRAM_LEN).map_err(|_| MapperError::BadSpec)?;
        Ok(Self { spec, cells, wram })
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

    /// Stable address of the WRAM cell (bridge fill / tests).
    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    pub fn wram_byte(&self, i: usize) -> u8 {
        if self.wram.is_null() || i >= WRAM_LEN {
            return 0;
        }
        unsafe { rd(self.wram.add(i)) }
    }

    /// Legacy MALEE_Init: `SetupCartPRGMapping(0x10, WRAM, 2048, 1)`.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_prg_mapping(
            CHIP_WRAM,
            mem_cell(0),
            WRAM_LEN as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy MALEEPower (exact legacy statement order).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        // setprg2r(0x10, $7000, 0) -> WRAM 2 KiB page at $7000.
        emit(plan, OpKind::SetPrg2r, CHIP_WRAM, 0x7000, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x67FF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x7000, 0x77FF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x7000, 0x77FF)?;
        // setprg2r(1, $6000, 0) -> chip 1 2 KiB page at $6000.
        emit(plan, OpKind::SetPrg2r, CHIP_PRG1, 0x6000, 0)?;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    /// Legacy malee.cpp installs no board write handler (only CartBW on
    /// $7000-$77FF, engine handler id 0); the Rust write entry is never
    /// reached and returns an empty plan.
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

    /// Legacy MALEE_Init sets no info->Reset.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy malee.cpp installs no GameStateRestore; the ABI resync is an
    /// empty plan.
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
    use crate::plan::{mem_cell, OpKind, Plan, HANDLER_CART_BR, HANDLER_CART_BW};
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

    fn make() -> F46 {
        F46::new(spec(BOARD_UNIF_MALEE)).unwrap()
    }

    #[test]
    fn owns_only_malee() {
        assert!(owns_board(615));
        for board in [0u32, 614, 616, 103, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F46");
        }
        assert_eq!(F46::new(spec(614)).err(), Some(MapperError::BadSpec));
        assert_eq!(F46::new(spec(616)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn has_the_single_wram_cell() {
        let b = make();
        assert_eq!(b.cells.len(), CELL_COUNT);
        assert_eq!(b.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(WRAM_LEN as u32));
        assert_eq!(b.cells.capacity_at(0), Some(WRAM_LEN as u32));
        assert_eq!(b.wram_byte(0), 0);
        assert_eq!(b.wram_byte(WRAM_LEN - 1), 0);
        assert_eq!(b.wram_byte(WRAM_LEN), 0);
    }

    #[test]
    fn begin_emits_the_setup_prg_mapping_op() {
        let b = make();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                (WRAM_LEN as u32) | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_installs_the_three_windows_in_legacy_order() {
        let mut b = make();
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetPrg2r as u8, CHIP_WRAM, 0x7000, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x67FF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x7000, 0x77FF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x7000, 0x77FF),
                (OpKind::SetPrg2r as u8, CHIP_PRG1, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Power never touches the WRAM cell content.
        assert_eq!(b.wram_byte(0), 0);
        assert_eq!(b.wram_byte(WRAM_LEN - 1), 0);
    }

    #[test]
    fn write_is_never_reached_and_emits_nothing() {
        let mut b = make();
        let mut plan = Plan::new();
        for (addr, val) in [(0x7000u32, 0x5Au8), (0x77FF, 0xA5), (0x6000, 0x99), (0x8000, 0x11)] {
            b.write_into(addr, val, 0, &mut plan).unwrap();
            assert_eq!(plan.len, 0, "write ${addr:04x} must emit an empty plan");
        }
        assert_eq!(b.wram_byte(0), 0);
        assert_eq!(b.wram_byte(WRAM_LEN - 1), 0);
    }

    #[test]
    fn reset_and_resync_are_empty() {
        let mut b = make();
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        b.resync_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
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
