//! Mapper family origH09 (current generator F31): iNES 32 (IREM G-101 /
//! Taito X1-005) on the Rust backend (P3 batch 3 worker C).
//!
//! Legacy source: `src/boards/32.cpp`.  The file-level statics become
//! per-context state cells registered in legacy AddExState order:
//!
//! * WRAM (8192) — the chip-0x10 PRG RAM buffer
//!   (SetupCartPRGMapping(0x10, WRAM, 8192, 1) in Init);
//! * PREG (4) — legacy `StateRegs { preg, 4, "PREG" }` over
//!   `uint8 preg[2]`; the frozen legacy oracle reads 4 bytes where only
//!   preg[0] / preg[1] are written and the trailing two read the adjacent
//!   statics.  This cell keeps its two trailing bytes at zero forever, which
//!   reproduces the Release frozen value `05ff0000`;
//! * CREG (8) — `uint8 creg[8]`;
//! * MIRR (1) — `uint8 mirr`.
//!
//! Sync() swaps the $8000/$C000 PRG windows when `mirr & 2` is set
//! (`swap = (mirr & 2) << 13`) and maps `setmirror((mirr & 1) ^ 1)`.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// iNES board 32.
pub const BOARD_M32: u32 = 32;

/// Handler ids (bridge constants of the same name and value in
/// src/mapper_p3g_rust.cpp).
pub const HANDLER_P3G_M32_WRITE0: u8 = 241;
pub const HANDLER_P3G_M32_WRITE1: u8 = 242;
pub const HANDLER_P3G_M32_WRITE2: u8 = 243;
pub const HANDLER_P3G_M32_WRITE3: u8 = 244;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE = 8192.
pub const WRAM_LEN: usize = 8192;

/// PRG chip the WRAM buffer is mapped on.
pub const CHIP_WRAM: u8 = 0x10;

/// Whether the ABI spec's board belongs to the origH09 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M32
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

/// Mapper family origH09 state machine (iNES 32).
pub struct H09 {
    spec: MapperSpec,
    cells: StateCells,
    /// Cell 0: WRAM(8192).
    wram: *mut u8,
    /// Cell 1: PREG(4).  Only byte 0 and byte 1 are ever written.
    preg: *mut u8,
    /// Cell 2: CREG(8).
    creg: *mut u8,
    /// Cell 3: MIRR(1).
    mirr: *mut u8,
}

impl H09 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM), then StateRegs { PREG, CREG, MIRR }.
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let preg = add_cell(&mut cells, b"PREG\0", 4)?;
        let creg = add_cell(&mut cells, b"CREG\0", 8)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        Ok(Self {
            spec,
            cells,
            wram,
            preg,
            creg,
            mirr,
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

    /// Legacy Init: SetupCartPRGMapping(0x10, WRAM, 8192, 1).  WRAM is cell 0.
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

    /// Legacy Sync (32.cpp:39-50).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let m = rd(self.mirr, 0) as u32;
        let swap = (m & 2) << 13;
        emit(plan, OpKind::SetMirror, 0, (m & 1) ^ 1, 0)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000 ^ swap, rd(self.preg, 0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, rd(self.preg, 1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000 ^ swap, !1u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                rd(self.creg, i) as u32,
            )?;
        }
        Ok(())
    }

    /// Legacy M32Power (32.cpp:72-82).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync_into(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M32_WRITE0, 0x8000, 0x8FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M32_WRITE1, 0x9000, 0x9FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M32_WRITE2, 0xA000, 0xAFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M32_WRITE3, 0xB000, 0xBFFF)?;
        plan.push(PlanOp::cheat_ram(mem_cell(0), 0, 8, 0x6000))?;
        Ok(())
    }

    /// Legacy M32Write0..3 ($8000-$8FFF /$9000-$9FFF /$A000-$AFFF /$B000-$BFFF).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr & 0xF000 {
            0x8000 => wr(self.preg, 0, val),
            0x9000 => wr(self.mirr, 0, val),
            0xA000 => wr(self.preg, 1, val),
            0xB000 => {
                let idx = (addr & 7) as usize;
                wr(self.creg, idx, val);
            }
            _ => return Ok(()),
        }
        self.sync_into(plan)
    }

    /// No info->Reset in legacy.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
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
    use crate::plan::{OpKind, Plan};
    use crate::state_cells::MAX_CELLS;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 16,
            chr_banks_8k: 32,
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

    fn board() -> H09 {
        H09::new(spec(BOARD_M32)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut H09) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H09, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H09) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn cells_follow_legacy_registration_order_and_lengths() {
        let mut b = board();
        let cells = b.state_cells_mut();
        assert_eq!(cells.len(), 4);
        assert!(cells.len() <= MAX_CELLS);
        assert_eq!(cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(cells.len_at(0), Some(8192));
        assert_eq!(cells.tag_at(1), Some(&b"PREG\0"[..]));
        assert_eq!(cells.len_at(1), Some(4));
        assert_eq!(cells.tag_at(2), Some(&b"CREG\0"[..]));
        assert_eq!(cells.len_at(2), Some(8));
        assert_eq!(cells.tag_at(3), Some(&b"MIRR\0"[..]));
        assert_eq!(cells.len_at(3), Some(1));
    }

    #[test]
    fn begins_with_the_wram_chip_mapping() {
        let b = board();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 1);
        let op = plan.as_slice()[0];
        assert_eq!(op.kind, OpKind::SetupPrgMapping as u8);
        assert_eq!(op.aux, 0x10);
        assert_eq!(op.a, mem_cell(0) as u32);
        assert_eq!(op.b, 8192 | (1u32 << 31));
    }

    #[test]
    fn power_syncs_first_then_installs_and_registers_cheat_ram() {
        let mut b = board();
        let p = power(&mut b);
        // Sync = 6 PRG/mirror ops + 8 SetChr1 = 14; installs = 7; CheatRam = 1.
        assert_eq!(p.len(), 14 + 7 + 1);
        // Sync head: mirr = 0 -> setmirror(0 ^ 1) = 1, swap = 0.
        assert_eq!(p[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(p[1], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(p[3], (OpKind::SetPrg8 as u8, 0, 0xA000, 0));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE));
        assert_eq!(p[5], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        for i in 0..8usize {
            assert_eq!(
                p[6 + i],
                (OpKind::SetChr1 as u8, 0, (i as u32) << 10, 0)
            );
        }
        assert_eq!(p[14], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF));
        assert_eq!(p[15], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF));
        assert_eq!(p[16], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(p[17], (OpKind::InstallWrite as u8, HANDLER_P3G_M32_WRITE0, 0x8000, 0x8FFF));
        assert_eq!(p[18], (OpKind::InstallWrite as u8, HANDLER_P3G_M32_WRITE1, 0x9000, 0x9FFF));
        assert_eq!(p[19], (OpKind::InstallWrite as u8, HANDLER_P3G_M32_WRITE2, 0xA000, 0xAFFF));
        assert_eq!(p[20], (OpKind::InstallWrite as u8, HANDLER_P3G_M32_WRITE3, 0xB000, 0xBFFF));
        assert_eq!(p[21], (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000));
    }

    #[test]
    fn write0_and_write2_store_preg_bytes_zero_and_one_only() {
        let mut b = board();
        power(&mut b);
        let got = write(&mut b, 0x8000, 0x05);
        assert_eq!(got.len(), 14);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x05));
        let got = write(&mut b, 0x8FFF, 0x05);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x05));
        let got = write(&mut b, 0xA000, 0xFF);
        assert_eq!(got[3], (OpKind::SetPrg8 as u8, 0, 0xA000, 0xFF));
        let got = write(&mut b, 0xAFFF, 0xFF);
        assert_eq!(got[3], (OpKind::SetPrg8 as u8, 0, 0xA000, 0xFF));
        // The two trailing PREG bytes stay zero (frozen legacy oracle reads
        // 05ff0000 in Release).
        assert_eq!(rd(b.preg, 2), 0);
        assert_eq!(rd(b.preg, 3), 0);
    }

    #[test]
    fn mirror_bits_select_mirror_mode_and_window_swap() {
        let mut b = board();
        power(&mut b);
        write(&mut b, 0x8000, 0x05);
        write(&mut b, 0xA000, 0xFF);
        // mirr = 0x02: mirror (2 & 1) ^ 1 = 1; swap = (2 & 2) << 13 = 0x4000.
        let got = write(&mut b, 0x9000, 0x02);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x05));
        assert_eq!(got[4], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xFFFF_FFFE));
        // mirr = 0x01: mirror (1 & 1) ^ 1 = 0, no swap.
        let got = write(&mut b, 0x9000, 0x01);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x05));
        assert_eq!(got[4], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE));
        // mirr = 0x03 enables both.
        let got = write(&mut b, 0x9000, 0x03);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x05));
        assert_eq!(got[4], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xFFFF_FFFE));
        // $9FFF aliases.
        let got = write(&mut b, 0x9FFF, 0x00);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
    }

    #[test]
    fn write3_indexes_creg_by_addr_low_three_bits() {
        let mut b = board();
        power(&mut b);
        for i in 0..8u32 {
            let got = write(&mut b, 0xB000 + i, (i as u8) + 0x11);
            assert_eq!(
                got[6 + i as usize],
                (OpKind::SetChr1 as u8, 0, i << 10, ((i as u8) + 0x11) as u32)
            );
        }
        // $B008 / $BFFF alias back to index 0 (A & 7).
        let got = write(&mut b, 0xB008, 0x99);
        assert_eq!(got[6], (OpKind::SetChr1 as u8, 0, 0, 0x99));
        // $BFFF & 7 == 7, so the alias is index 7.
        let got = write(&mut b, 0xBFFF, 0xAA);
        assert_eq!(got[13], (OpKind::SetChr1 as u8, 0, 7 << 10, 0xAA));
    }

    #[test]
    fn unmapped_window_does_not_sync() {
        let mut b = board();
        power(&mut b);
        assert!(write(&mut b, 0xC000, 0x11).is_empty());
        assert!(write(&mut b, 0x7000, 0x11).is_empty());
    }

    #[test]
    fn resync_repeats_sync_and_reset_is_empty() {
        let mut b = board();
        power(&mut b);
        write(&mut b, 0x8000, 0x05);
        write(&mut b, 0x9000, 0x02);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        let rs = resync(&b);
        assert_eq!(rs.len(), 14);
        assert_eq!(rs[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(rs[2], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x05));
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(BOARD_M32);
        s.mirror = 1;
        s.wram_size_hdr = 8;
        s.bat_wram_hdr = 0;
        let b = H09::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &32u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &8u32.to_le_bytes());
        assert_eq!(&dst[12..16], &0u32.to_le_bytes());
        let mut short = [0u8; 4];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }

    #[test]
    fn owns_only_ines_32() {
        assert!(owns_board(32));
        assert!(!owns_board(0));
        assert!(!owns_board(31));
        assert!(!owns_board(33));
        assert_eq!(H09::new(spec(31)).err(), Some(MapperError::BadSpec));
    }
}
