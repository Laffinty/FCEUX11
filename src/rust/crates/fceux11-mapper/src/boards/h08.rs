//! Mapper family origH08 (current generator F30): iNES 190 (Magic Kid
//! GooGoo) on the Rust backend (P3 batch 3 worker C).
//!
//! Legacy source: `src/boards/190.cpp`.  The file-level statics become
//! per-context state cells registered in legacy AddExState order:
//!
//! * PRGR (1) — `uint8 prgr`;
//! * CHRR (4) — `uint8 chrr[4]`;
//! * WRAM (8192) — the chip-0x10 PRG RAM buffer
//!   (SetupCartPRGMapping(0x10, WRAM, 0x2000, 1) in Init).
//!
//! The three write windows are disjoint ($8000-$9FFF / $A000-$BFFF /
//! $C000-$DFFF) so `write_into` dispatches on `addr & 0xE000`; the legacy
//! handler ids only decide which C++ thunk forwards the write.
//! Power ends with `setmirror(MI_V)` AFTER Sync, and StateRestore only runs
//! Sync (mirror is not re-applied).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// iNES board 190.
pub const BOARD_M190: u32 = 190;

/// Handler ids (bridge constants of the same name and value in
/// src/mapper_p3g_rust.cpp).
pub const HANDLER_P3G_M190_WRITE89: u8 = 238;
pub const HANDLER_P3G_M190_WRITEAB: u8 = 239;
pub const HANDLER_P3G_M190_WRITECD: u8 = 240;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAM size (0x2000).
pub const WRAM_LEN: usize = 0x2000;

/// PRG chip the WRAM buffer is mapped on.
pub const CHIP_WRAM: u8 = 0x10;

/// WRAM is cell 2 (PRGR = 0, CHRR = 1).
pub const WRAM_CELL_INDEX: u8 = 2;

/// Whether the ABI spec's board belongs to the origH08 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M190
}

fn add_cell(
    cells: &mut StateCells,
    tag: &'static [u8],
    len: usize,
) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

#[inline]
fn rd(p: *mut u8, i: usize) -> u8 {
    // SAFETY: every pointer names a state cell owned by this context and the
    // index stays inside the cell's length.
    unsafe { *p.add(i) }
}

#[inline]
fn wr(p: *mut u8, i: usize, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p.add(i) = v; }
}

/// Mapper family origH08 state machine (iNES 190).
pub struct H08 {
    spec: MapperSpec,
    cells: StateCells,
    /// Cell 0: PRGR(1).
    prgr: *mut u8,
    /// Cell 1: CHRR(4).
    chrr: *mut u8,
    /// Cell 2: WRAM(8192).
    wram: *mut u8,
}

impl H08 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let prgr = add_cell(&mut cells, b"PRGR\0", 1)?;
        let chrr = add_cell(&mut cells, b"CHRR\0", 4)?;
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        // Legacy Init zeroes chrr[0..3] and prgr; fresh cells are zero.
        Ok(Self {
            spec,
            cells,
            prgr,
            chrr,
            wram,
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

    /// Legacy Init: SetupCartPRGMapping(0x10, WRAM, 0x2000, 1).
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_prg_mapping(
            CHIP_WRAM,
            mem_cell(WRAM_CELL_INDEX),
            WRAM_LEN as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy Mapper190_Sync (190.cpp:29-38).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        emit(plan, OpKind::SetPrg16, 0, 0x8000, rd(self.prgr, 0) as u32)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, 0)?;
        for i in 0..4usize {
            emit(
                plan,
                OpKind::SetChr2,
                0,
                (i as u32) * 0x0800,
                rd(self.chrr, i) as u32,
            )?;
        }
        Ok(())
    }

    /// Legacy Mapper190_Power (190.cpp:50-62).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::cheat_ram(
            mem_cell(WRAM_CELL_INDEX),
            0,
            2,
            0x6000,
        ))?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M190_WRITE89, 0x8000, 0x9FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M190_WRITEAB, 0xA000, 0xBFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M190_WRITECD, 0xC000, 0xDFFF)?;
        self.sync_into(plan)?;
        emit(plan, OpKind::SetMirror, 0, 1, 0)?; // MI_V
        Ok(())
    }

    /// Legacy write handlers: Write89 ($8000-$9FFF), WriteAB
    /// ($A000-$BFFF), WriteCD ($C000-$DFFF).  Addresses outside the
    /// installed windows do nothing (no Sync).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr & 0xE000 {
            0x8000 => {
                wr(self.prgr, 0, val & 7);
                self.sync_into(plan)?;
            }
            0xA000 => {
                let bank = (addr & 3) as usize;
                wr(self.chrr, bank, val & 63);
                self.sync_into(plan)?;
            }
            0xC000 => {
                wr(self.prgr, 0, 8 | (val & 7));
                self.sync_into(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// No info->Reset in legacy.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy Mapper190_Restore: Sync only (mirror not re-applied).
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
    use crate::plan::{OpKind, Plan};
    use crate::state_cells::MAX_CELLS;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 16,
            chr_banks_8k: 16,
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

    fn board() -> H08 {
        H08::new(spec(BOARD_M190)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut H08) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H08, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H08) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn cells_follow_legacy_registration_order_and_lengths() {
        let mut b = board();
        let cells = b.state_cells_mut();
        assert_eq!(cells.len(), 3);
        assert!(cells.len() <= MAX_CELLS);
        assert_eq!(cells.tag_at(0), Some(&b"PRGR\0"[..]));
        assert_eq!(cells.len_at(0), Some(1));
        assert_eq!(cells.tag_at(1), Some(&b"CHRR\0"[..]));
        assert_eq!(cells.len_at(1), Some(4));
        assert_eq!(cells.tag_at(2), Some(&b"WRAM\0"[..]));
        assert_eq!(cells.len_at(2), Some(8192));
    }

    #[test]
    fn begins_with_the_wram_chip_mapping_on_cell_two() {
        let b = board();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 1);
        let op = plan.as_slice()[0];
        assert_eq!(op.kind, OpKind::SetupPrgMapping as u8);
        assert_eq!(op.aux, 0x10);
        assert_eq!(op.a, mem_cell(2) as u32);
        assert_eq!(op.b, 0x2000 | (1u32 << 31));
    }

    #[test]
    fn power_installs_windows_syncs_then_sets_vertical_mirror() {
        let mut b = board();
        let p = power(&mut b);
        // CheatRam + 5 installs + Sync (7 ops: SetPrg8r, 2x SetPrg16, 4x SetChr2)
        // + SetMirror = 14.
        assert_eq!(p.len(), 14);
        assert_eq!(p[0], (OpKind::CheatRam as u8, mem_cell(2), 2, 0x6000));
        assert_eq!(p[1], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(p[2], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF));
        assert_eq!(p[3], (OpKind::InstallWrite as u8, HANDLER_P3G_M190_WRITE89, 0x8000, 0x9FFF));
        assert_eq!(p[4], (OpKind::InstallWrite as u8, HANDLER_P3G_M190_WRITEAB, 0xA000, 0xBFFF));
        assert_eq!(p[5], (OpKind::InstallWrite as u8, HANDLER_P3G_M190_WRITECD, 0xC000, 0xDFFF));
        assert_eq!(p[6], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(p[7], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[8], (OpKind::SetPrg16 as u8, 0, 0xC000, 0));
        for i in 0..4usize {
            assert_eq!(
                p[9 + i],
                (OpKind::SetChr2 as u8, 0, (i as u32) * 0x0800, 0)
            );
        }
        // setmirror(MI_V) comes AFTER Sync.
        assert_eq!(p[13], (OpKind::SetMirror as u8, 0, 1, 0));
    }

    #[test]
    fn write89_and_writecd_mask_prgr_to_three_bits() {
        let mut b = board();
        power(&mut b);
        let got = write(&mut b, 0x8000, 0x03);
        assert_eq!(got.len(), 7);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 3));
        // $8FFF aliases $8000.
        let got = write(&mut b, 0x8FFF, 0xFF);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 7));
        // $C000-$DFFF: prgr = 8 | (V & 7).
        let got = write(&mut b, 0xC000, 0x02);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 10));
        let got = write(&mut b, 0xDFFF, 0xFF);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 15));
    }

    #[test]
    fn writeab_indexes_chrr_by_addr_low_bits_and_masks_to_six_bits() {
        let mut b = board();
        power(&mut b);
        write(&mut b, 0xA000, 0x11);
        write(&mut b, 0xA001, 0x22);
        write(&mut b, 0xA002, 0x33);
        write(&mut b, 0xA003, 0x44);
        let got = write(&mut b, 0xA3FF, 0xFF); // A & 3 == 3 -> 0x3F
        assert_eq!(got[6], (OpKind::SetChr2 as u8, 0, 0x1800, 0x3F));
        let got = write(&mut b, 0xB000, 0x40); // A & 3 == 0 -> 0
        assert_eq!(got[3], (OpKind::SetChr2 as u8, 0, 0x0000, 0));
        let got = write(&mut b, 0xA800, 0x7F); // A & 3 == 0 -> 0x3F
        assert_eq!(got[3], (OpKind::SetChr2 as u8, 0, 0x0000, 0x3F));
    }

    #[test]
    fn unmapped_windows_do_not_sync() {
        let mut b = board();
        power(&mut b);
        // Write89 is installed over 0x8000-0x9FFF, so $9000 still hits it.
        let got = write(&mut b, 0x9000, 0x77);
        assert_eq!(got.len(), 7);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 7));
        assert!(write(&mut b, 0xE000, 0x77).is_empty());
        assert!(write(&mut b, 0x6000, 0x77).is_empty());
    }

    #[test]
    fn resync_does_not_touch_mirror_and_reset_is_empty() {
        let mut b = board();
        power(&mut b);
        write(&mut b, 0x8000, 0x03);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        let rs = resync(&b);
        assert_eq!(rs.len(), 7);
        assert!(!rs.iter().any(|o| o.0 == OpKind::SetMirror as u8));
        assert_eq!(rs[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 3));
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(BOARD_M190);
        s.mirror = 1;
        s.wram_size_hdr = 8;
        s.bat_wram_hdr = 0;
        let b = H08::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &190u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &8u32.to_le_bytes());
        assert_eq!(&dst[12..16], &0u32.to_le_bytes());
        let mut short = [0u8; 4];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }

    #[test]
    fn owns_only_ines_190() {
        assert!(owns_board(190));
        assert!(!owns_board(0));
        assert!(!owns_board(189));
        assert!(!owns_board(191));
        assert_eq!(H08::new(spec(189)).err(), Some(MapperError::BadSpec));
    }
}
