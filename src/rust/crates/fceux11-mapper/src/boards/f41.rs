//! Mapper 471 (origF41, current generator F38) on the Rust backend
//! (P3 batch 2 pilot).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/471.cpp`.  Single-board family:
//!
//! * state: one 4-byte little-endian cell `LATC` (legacy `static uint32
//!   latch`);
//! * power: install the $8000-$FFFF CartBR read window and the $8000-$FFFF
//!   write handler (id 226), then Reset(): latch = 0 and Sync()
//!   (setprg32($8000, latch), setchr8(latch));
//! * write ($8000-$FFFF): X6502_IRQEnd(FCEU_IQEXT); latch = A (the full
//!   address, V ignored); Sync();
//! * reset: latch = 0; Sync(); the IRQ line is not cleared;
//! * HBlank (HBHook): X6502_IRQBegin(FCEU_IQEXT) unconditionally;
//! * resync (GameStateRestore): Sync();
//! * snapshot: the 16-byte StrategyA body (mapper_number, mirror, wram,
//!   battery wram), same shape as the other post-P3 families.

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F41_WRITE,
};
use crate::state_cells::StateCells;

/// The only iNES board this module owns.
pub const BOARD_M471: u32 = 471;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Number of ex-state chunks (legacy `AddExState(&latch, 4, 0, "LATC")`).
pub const CELL_COUNT: usize = 1;

/// FCEU_IQEXT (cart-ext IRQ line).
const IRQ_EXT: u8 = 1;

/// Whether the ABI spec's board is the one this module owns.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M471
}

#[inline]
fn rd_u32(p: *mut u8) -> u32 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F41 and stays valid for the context lifetime.
    let b = unsafe { core::slice::from_raw_parts(p, 4) };
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

#[inline]
fn wr_u32(p: *mut u8, v: u32) {
    let b = v.to_le_bytes();
    // SAFETY: same as rd_u32().
    unsafe {
        for i in 0..4 {
            *p.add(i) = b[i];
        }
    }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper 471 state machine.
pub struct F41 {
    spec: MapperSpec,
    cells: StateCells,
    latch: *mut u8,
}

impl F41 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if spec.board != BOARD_M471 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy AddExState(&latch, sizeof(latch), 0, "LATC"): 4 bytes LE.
        let latch = add_cell(&mut cells, b"LATC\0", 4)?;
        Ok(Self {
            spec,
            cells,
            latch,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn latch(&self) -> u32 {
        rd_u32(self.latch)
    }

    fn set_latch(&self, v: u32) {
        wr_u32(self.latch, v);
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy Sync(): setprg32(0x8000, latch); setchr8(latch).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latch = self.latch();
        emit(plan, OpKind::SetPrg32, 0, 0x8000, latch)?;
        emit(plan, OpKind::SetChr8, 0, 0, latch)?;
        Ok(())
    }

    /// Legacy Reset(): latch = 0; Sync().  Does not clear the IRQ line.
    fn do_reset(&self, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_latch(0);
        self.sync_into(plan)
    }

    /// Legacy Power(): SetReadHandler, SetWriteHandler, Reset().
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_P3_F41_WRITE,
            0x8000,
            0xFFFF,
        )?;
        self.do_reset(plan)
    }

    /// Legacy Write(): X6502_IRQEnd(FCEU_IQEXT); latch = A; Sync().
    pub fn write_into(
        &mut self,
        addr: u32,
        _val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
        self.set_latch(addr);
        self.sync_into(plan)
    }

    /// Legacy Reset callback (info->Reset).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.do_reset(plan)
    }

    /// Legacy HBHook(): X6502_IRQBegin(FCEU_IQEXT).
    pub fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_HBLANK => {
                emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                Ok(())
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
    use crate::core::MapperError;
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 471,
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

    fn power(b: &mut F41) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F41, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn hb(b: &F41) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.event_into(EVENT_HBLANK, &mut plan).unwrap();
        ops(&plan)
    }

    fn sync_ops(latch: u32) -> Vec<(u8, u8, u32, u32)> {
        vec![
            (OpKind::SetPrg32 as u8, 0, 0x8000, latch),
            (OpKind::SetChr8 as u8, 0, 0, latch),
        ]
    }

    #[test]
    fn owns_only_mapper_471() {
        assert!(owns_board(471));
        for board in [0u32, 1, 2, 58, 90, 188, 222, 470, 472] {
            assert!(!owns_board(board), "board {board} must not be owned by F41");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F41::new(spec(472)).err(), Some(MapperError::BadSpec));
        assert_eq!(F41::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_the_single_latch_cell() {
        let b = F41::new(spec(471)).unwrap();
        let cells = &b.cells;
        assert_eq!(cells.len(), CELL_COUNT);
        assert_eq!(cells.tag_at(0), Some(&b"LATC\0"[..]));
        assert_eq!(cells.len_at(0), Some(4));
        assert_eq!(cells.capacity_at(0), Some(4));
        assert_eq!(b.latch(), 0);
    }

    #[test]
    fn power_installs_windows_then_resets_and_syncs() {
        let mut b = F41::new(spec(471)).unwrap();
        write(&mut b, 0x8000, 0x00);
        assert_eq!(b.latch(), 0x8000);
        let got = power(&mut b);
        assert_eq!(
            got,
            vec![
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (
                    OpKind::InstallWrite as u8,
                    HANDLER_P3_F41_WRITE,
                    0x8000,
                    0xFFFF
                ),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Reset inside power clears the latch and Sync() emits the mapping.
        assert_eq!(b.latch(), 0);
    }

    #[test]
    fn write_ends_irq_latches_the_full_address_and_syncs() {
        let mut b = F41::new(spec(471)).unwrap();
        power(&mut b);

        // $8000: V is ignored, the full address is latched.
        assert_eq!(
            write(&mut b, 0x8000, 0xA5),
            vec![
                (OpKind::IrqEnd as u8, IRQ_EXT, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x8000),
                (OpKind::SetChr8 as u8, 0, 0, 0x8000),
            ]
        );
        assert_eq!(b.latch(), 0x8000);
        // The cell bytes are the little-endian address.
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(0x00));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(1) }), Some(0x80));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(2) }), Some(0x00));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(3) }), Some(0x00));

        // Every address in the window latches its full 16-bit value.
        for addr in [0x8001u32, 0x803F, 0x8040, 0x80FF, 0x8100, 0xFF00, 0xFFFF] {
            assert_eq!(
                write(&mut b, addr, 0x00),
                vec![
                    (OpKind::IrqEnd as u8, IRQ_EXT, 0, 0),
                    (OpKind::SetPrg32 as u8, 0, 0x8000, addr),
                    (OpKind::SetChr8 as u8, 0, 0, addr),
                ]
            );
            assert_eq!(b.latch(), addr);
        }
        // Little-endian check for 0x8040.
        write(&mut b, 0x8040, 0x00);
        assert_eq!(b.latch(), 0x8040);
        let p = b.cells.ptr_at(0).unwrap();
        let bytes = unsafe { core::slice::from_raw_parts(p, 4) };
        assert_eq!(bytes, &[0x40, 0x80, 0x00, 0x00]);
    }

    #[test]
    fn reset_clears_latch_and_syncs_without_irq_ops() {
        let mut b = F41::new(spec(471)).unwrap();
        power(&mut b);
        write(&mut b, 0x8100, 0x00);
        assert_eq!(b.latch(), 0x8100);

        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), sync_ops(0));
        assert_eq!(b.latch(), 0);
        // Reset neither ends nor begins the IRQ line (legacy Reset only
        // resets latch/Sync; the reset_keeps_irq anchor step pins this).
        assert!(
            ops(&plan)
                .iter()
                .all(|o| o.0 != OpKind::IrqEnd as u8 && o.0 != OpKind::IrqBegin as u8),
            "reset must not emit IRQ ops"
        );
        let p = b.cells.ptr_at(0).unwrap();
        let bytes = unsafe { core::slice::from_raw_parts(p, 4) };
        assert_eq!(bytes, &[0, 0, 0, 0]);
    }

    #[test]
    fn hblank_always_emits_irq_begin() {
        let mut b = F41::new(spec(471)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x00);
        assert_eq!(b.latch(), 0x8000);
        assert_eq!(hb(&b), vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]);
        // The hook does not touch the latch.
        assert_eq!(b.latch(), 0x8000);
        // A write clears the line and another HBlank re-asserts it.
        write(&mut b, 0x8010, 0x00);
        assert_eq!(hb(&b), vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.latch(), 0x8010);
    }

    #[test]
    fn resync_reapplies_sync_without_touching_latch() {
        let mut b = F41::new(spec(471)).unwrap();
        power(&mut b);
        write(&mut b, 0x8100, 0x00);

        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), sync_ops(0x8100));
        assert_eq!(b.latch(), 0x8100);
    }

    #[test]
    fn unknown_event_kind_is_a_bad_spec() {
        let b = F41::new(spec(471)).unwrap();
        let mut plan = Plan::new();
        assert_eq!(
            b.event_into(99, &mut plan).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(471);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let b = F41::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = b.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &471u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        let mut short = [0xAAu8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
