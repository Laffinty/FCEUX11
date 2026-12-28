//! Mapper 188 (karaoke / F48) on the Rust backend (P3 batch 1).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/karaoke.cpp`.  Single-board family:
//!
//! * state: one byte `latche`, registered as the 1-byte ex-state `"LATC"`;
//! * power: latche = 0; Sync(); setchr8(0); setprg16($C000, 7); install the
//!   $6000-$7FFF read window (ExtDev, handler id 146, returns 3), the
//!   $8000-$FFFF read window (CartBR, id 0) and the $8000-$FFFF write window
//!   (M188Write, handler id 145);
//! * Sync: only $8000 is touched (the $C000 mapping stays whatever power set).
//!   latche != 0: latche & 0x10 -> setprg16($8000, latche & 7), otherwise
//!   setprg16($8000, (latche & 7) | 8).  latche == 0 ->
//!   setprg16($8000, 7 + (ROM_size >> 4)), where the spec carries ROM_size
//!   (the iNES 16 KiB bank count) in `prg_banks_16k`; the bridge fills it
//!   from the legacy global before create;
//! * write ($8000-$FFFF): latche = V; Sync();
//! * resync (GameStateRestore): Sync();
//! * no reset;
//! * read: default empty plan (ExtDev is a C++ thunk returning 3; CartBR is
//!   handled by the executor);
//! * snapshot: the 16-byte StrategyA body (mapper_number = 188, mirror,
//!   wram_size_hdr, bat_wram_hdr), matching golden_mapper/mapper188.bin.
//!
//! Parity note: legacy Sync() reads the engine global `ROM_size` on every
//! call.  The Rust context captures the value at create time (MapperSpec)
//! because a mapper here is spec-driven; the loader never changes ROM_size
//! after board Init, so both agree for every real load (the probe keeps one
//! fixed ROM_size per scenario).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F48_M188_EXTDEV_READ,
    HANDLER_F48_M188_WRITE,
};
use crate::state_cells::StateCells;

/// The only iNES board this module owns.
pub const BOARD_M188: u32 = 188;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Number of ex-state chunks (legacy `AddExState(&latche, 1, 0, "LATC")`).
pub const CELL_COUNT: usize = 1;

/// Whether the ABI spec's board is the one this module owns.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M188
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F48 and stays valid for the context lifetime.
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

/// Mapper 188 state machine.
pub struct F48 {
    spec: MapperSpec,
    cells: StateCells,
    latche: *mut u8,
}

impl F48 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if spec.board != BOARD_M188 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let latche = add_cell(&mut cells, b"LATC\0", 1)?;
        Ok(Self {
            spec,
            cells,
            latche,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn latche(&self) -> u8 {
        rd(self.latche)
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy Sync(): only the $8000 16 KiB PRG window is rewritten.
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latche = rd(self.latche);
        let bank = if latche != 0 {
            if (latche & 0x10) != 0 {
                (latche & 7) as u32
            } else {
                ((latche & 7) | 8) as u32
            }
        } else {
            7 + (self.spec.prg_banks_16k >> 4)
        };
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, bank))?;
        Ok(())
    }

    /// Legacy Power(): latche = 0; Sync(); setchr8(0); setprg16($C000, 7);
    /// install the three handlers.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        wr(self.latche, 0);
        self.sync_into(plan)?;
        plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, 0x7))?;
        plan.push(PlanOp::new(
            OpKind::InstallRead,
            HANDLER_F48_M188_EXTDEV_READ,
            0x6000,
            0x7FFF,
        ))?;
        plan.push(PlanOp::new(
            OpKind::InstallRead,
            HANDLER_CART_BR,
            0x8000,
            0xFFFF,
        ))?;
        plan.push(PlanOp::new(
            OpKind::InstallWrite,
            HANDLER_F48_M188_WRITE,
            0x8000,
            0xFFFF,
        ))?;
        Ok(())
    }

    /// Legacy M188Write(): installed on $8000-$FFFF.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr {
            0x8000..=0xFFFF => {
                wr(self.latche, val);
                self.sync_into(plan)
            }
            _ => Err(MapperError::BadSpec),
        }
    }

    /// Legacy StateRestore(): Sync() only.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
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

    fn spec(board: u32, prg_banks_16k: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 188,
            prg_banks_16k,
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

    fn power(b: &mut F48) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F48, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_mapper_188() {
        assert!(owns_board(188));
        for board in [0u32, 1, 2, 24, 26, 58, 90, 187, 189, 209, 211] {
            assert!(!owns_board(board), "board {board} must not be owned by F48");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F48::new(spec(187, 0x40)).err(), Some(MapperError::BadSpec));
        assert_eq!(F48::new(spec(0, 0x40)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_the_single_latche_cell_in_legacy_order() {
        let b = F48::new(spec(188, 0x40)).unwrap();
        let cells = &b.cells;
        assert_eq!(cells.len(), 1);
        assert_eq!(cells.len(), CELL_COUNT);
        assert_eq!(cells.tag_at(0), Some(&b"LATC\0"[..]));
        assert_eq!(cells.len_at(0), Some(1));
        assert_eq!(cells.capacity_at(0), Some(1));
    }

    #[test]
    fn power_emits_the_legacy_plan_in_order() {
        let mut b = F48::new(spec(188, 0x40)).unwrap();
        assert_eq!(b.latche(), 0);
        let got = power(&mut b);
        assert_eq!(
            got,
            vec![
                // Sync() with latche == 0: 7 + (0x40 >> 4) = 11.
                (OpKind::SetPrg16 as u8, 0, 0x8000, 11),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (
                    OpKind::InstallRead as u8,
                    146,
                    0x6000,
                    0x7FFF
                ),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (
                    OpKind::InstallWrite as u8,
                    145,
                    0x8000,
                    0xFFFF
                ),
            ]
        );
        // A second power() clears a stale latche and reproduces the same plan.
        write(&mut b, 0x8000, 0x13);
        assert_eq!(b.latche(), 0x13);
        let again = power(&mut b);
        assert_eq!(b.latche(), 0);
        assert_eq!(again, got);
    }

    #[test]
    fn power_zero_latche_uses_the_rom_size_shift() {
        let mut b8 = F48::new(spec(188, 0x08)).unwrap();
        let got8 = power(&mut b8);
        assert_eq!(got8[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 7));
        let mut b64 = F48::new(spec(188, 0x40)).unwrap();
        let got64 = power(&mut b64);
        assert_eq!(got64[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 11));
        // The $C000 window is always bank 7 and independent of ROM_size.
        assert_eq!(got8[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(got64[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
    }

    #[test]
    fn sync_branches_between_bit4_low3_and_zero() {
        let mut b = F48::new(spec(188, 0x40)).unwrap();
        power(&mut b);

        // latche & 0x10 set: bank = latche & 7.
        assert_eq!(write(&mut b, 0x8000, 0x13), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 3)]);
        assert_eq!(b.latche(), 0x13);
        assert_eq!(write(&mut b, 0x8000, 0x10), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 0)]);
        assert_eq!(write(&mut b, 0x8000, 0x1F), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 7)]);
        // High bits in latche do not change the branch.
        assert_eq!(write(&mut b, 0x8000, 0xB7), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 7)]);
        assert_eq!(write(&mut b, 0x8000, 0x30), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 0)]);

        // bit 4 clear, nonzero: bank = (latche & 7) | 8.
        assert_eq!(write(&mut b, 0x8000, 0x01), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 9)]);
        assert_eq!(write(&mut b, 0x8000, 0x07), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 15)]);
        assert_eq!(write(&mut b, 0x8000, 0x08), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 8)]);
        assert_eq!(write(&mut b, 0x8000, 0x0A), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 10)]);
        assert_eq!(write(&mut b, 0x8000, 0x25), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 13)]);
        assert_eq!(write(&mut b, 0x8000, 0xC5), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 13)]);

        // latche == 0: bank = 7 + (ROM_size >> 4), every time.
        assert_eq!(write(&mut b, 0x8000, 0x00), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 11)]);
        assert_eq!(b.latche(), 0);
        // A second zero write must not fall into the |8 branch.
        assert_eq!(write(&mut b, 0x8000, 0x00), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 11)]);
    }

    #[test]
    fn write_latches_and_rejects_addresses_outside_the_window() {
        let mut b = F48::new(spec(188, 0x40)).unwrap();
        power(&mut b);
        // The whole $8000-$FFFF window reaches M188Write; V becomes latche.
        assert_eq!(write(&mut b, 0xFFFF, 0x15), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 5)]);
        assert_eq!(b.latche(), 0x15);
        assert_eq!(write(&mut b, 0xC123, 0x0A), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 10)]);
        assert_eq!(b.latche(), 0x0A);
        assert_eq!(write(&mut b, 0x9ABC, 0xEA), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 10)]);
        assert_eq!(b.latche(), 0xEA);
        assert_eq!(write(&mut b, 0x9ABC, 0xFF), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 7)]);
        assert_eq!(b.latche(), 0xFF);

        let mut plan = Plan::new();
        assert_eq!(b.write_into(0x7FFF, 0x02, &mut plan).err(), Some(MapperError::BadSpec));
        assert_eq!(b.write_into(0x10000, 0x02, &mut plan).err(), Some(MapperError::BadSpec));
        assert_eq!(b.latche(), 0xFF, "a refused write must not touch latche");
    }

    #[test]
    fn resync_reapplies_sync_for_every_branch_without_touching_c000() {
        let mut b = F48::new(spec(188, 0x08)).unwrap();
        power(&mut b);

        // bit 4 set branch.
        write(&mut b, 0x8000, 0x13);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 3)]);

        // bit 4 clear branch.
        write(&mut b, 0x8000, 0x0A);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 10)]);

        // latche == 0 branch, ROM_size 0x08 -> 7 + 0 = 7.
        write(&mut b, 0x8000, 0x00);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 7)]);
        // And ROM_size 0x40 -> 7 + 4 = 11.
        let mut b64 = F48::new(spec(188, 0x40)).unwrap();
        power(&mut b64);
        let mut plan = Plan::new();
        b64.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), vec![(OpKind::SetPrg16 as u8, 0, 0x8000, 11)]);
        // Sync/resync never emits a $C000 op.
        assert!(ops(&plan).iter().all(|&(_, _, a, _)| a == 0x8000));
    }

    #[test]
    fn read_entry_is_an_empty_plan() {
        use crate::dispatch::MapperBoard;
        let mut b = F48::new(spec(188, 0x40)).unwrap();
        let mut plan = Plan::new();
        plan.len = 3;
        MapperBoard::read(&mut b, 0x6000, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "ExtDev is a C++ thunk; Rust read is empty");
        plan.len = 2;
        MapperBoard::reset(&mut b, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "legacy mapper 188 has no Reset");
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(188, 0x40);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let b = F48::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = b.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &188u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        // The fixture golden body (tests/fixtures/golden_mapper/mapper188.bin)
        // is mapper_number=188, mirror=0, wram=0, battery_wram=0.
        let b0 = F48::new(spec(188, 0x40)).unwrap();
        let mut body = [0u8; STATE_LEN];
        assert_eq!(b0.snapshot_into(&mut body).unwrap(), STATE_LEN);
        let mut want = [0u8; STATE_LEN];
        want[0..4].copy_from_slice(&188u32.to_le_bytes());
        assert_eq!(body, want);

        // A short destination is refused without writing.
        let mut short = [0xAAu8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
