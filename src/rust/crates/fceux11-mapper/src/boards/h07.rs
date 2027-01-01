//! Mapper family origH07 (current generator F29): iNES 257 (PEC-586) on
//! the Rust backend (P3 batch 3 worker C).
//!
//! Legacy source: `src/boards/pec-586.cpp`.  The file-level statics become
//! per-context state cells registered in legacy StateRegs order:
//!
//! * WRAM (8192) — the chip-0x10 PRG RAM buffer (SetupCartPRGMapping(0x10,
//!   WRAM, 8192, 1) in Init);
//! * REG (2 exposed / 8 capacity) — legacy `uint8 reg[8]`, of which only
//!   the first two bytes are saved by `StateRegs { reg, 2, "REG" }`;
//! * LNT (4) — legacy `uint32 lastnt` (never written; four zero bytes).
//!
//! The `PRGsize[0] == 512 * 1024` branch selects between the two mapping
//! profiles: the spec carries the PRG size in KiB (`prg_kb == 512`).
//! `PEC586Hack` is a process-global updated by the C++ write thunk after
//! each forwarded write; it is recomputed from the REG cell there.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// iNES board 257 (PEC-586).
pub const BOARD_PEC586: u32 = 257;

/// Handler ids (bridge constants of the same name and value in
/// src/mapper_p3g_rust.cpp).
pub const HANDLER_P3G_PEC586_READ: u8 = 232;
pub const HANDLER_P3G_PEC586_READ_HI: u8 = 233;
pub const HANDLER_P3G_PEC586_WRITE: u8 = 237;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE = 8192.
pub const WRAM_LEN: usize = 8192;

/// PRG chip the WRAM buffer is mapped on.
pub const CHIP_WRAM: u8 = 0x10;

/// Legacy `bs_tbl[128]` (pec-586.cpp:39-48), verbatim.
pub const BS_TBL: [u8; 128] = [
    0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, // 00
    0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, // 10
    0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, 0x03, 0x13, 0x23, 0x33, // 20
    0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, // 30
    0x02, 0x12, 0x22, 0x32, 0x02, 0x12, 0x22, 0x32, 0x02, 0x12, 0x22, 0x32, 0x02, 0x12, 0x22, 0x32, // 40
    0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, 0x45, 0x67, // 50
    0x02, 0x12, 0x22, 0x32, 0x02, 0x12, 0x22, 0x32, 0x02, 0x12, 0x22, 0x32, 0x00, 0x10, 0x20, 0x30, // 60
    0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, 0x47, 0x67, // 70
];

/// Whether the ABI spec's board belongs to the origH07 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_PEC586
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
    // index stays inside the cell's backing capacity.
    unsafe { *p.add(i) }
}

#[inline]
fn wr(p: *mut u8, i: usize, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p.add(i) = v; }
}

/// Mapper family origH07 state machine (iNES 257 / PEC-586).
pub struct H07 {
    spec: MapperSpec,
    cells: StateCells,
    /// Cell 0: WRAM(8192).
    wram: *mut u8,
    /// Cell 1: REG(2 exposed / 8 capacity).
    regs: *mut u8,
    /// Cell 2: LNT(4).
    lnt: *mut u8,
}

impl H07 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM), then StateRegs { REG, LNT }.
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let regs = cells
            .add_view(b"REG\0", 2, 8)
            .map_err(|_| MapperError::BadSpec)?;
        let lnt = add_cell(&mut cells, b"LNT\0", 4)?;
        Ok(Self {
            spec,
            cells,
            wram,
            regs,
            lnt,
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

    #[inline]
    fn is_512k(&self) -> bool {
        self.spec.prg_kb == 512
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

    #[inline]
    fn reg(&self, i: usize) -> u8 {
        rd(self.regs, i)
    }

    /// Legacy Sync() (pec-586.cpp:54-73).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        let r0 = self.reg(0);
        if self.is_512k() {
            if (r0 & 0x10) != 0 {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (r0 & 7) as u32)?;
            } else if (r0 & 0x40) != 0 {
                let bank = ((r0 & 0x0F) | 0x20 | ((r0 & 0x20) >> 1)) as u32;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, bank)?;
            }
            let mirror: u32 = if (r0 & 0x18) == 0x18 { 0 } else { 1 };
            emit(plan, OpKind::SetMirror, 0, mirror, 0)?;
        } else {
            let bs = BS_TBL[(r0 & 0x7F) as usize] as u32;
            emit(plan, OpKind::SetPrg16, 0, 0x8000, bs >> 4)?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, bs & 0xF)?;
            emit(plan, OpKind::SetMirror, 0, 1, 0)?;
        }
        Ok(())
    }

    /// Legacy UNLPEC586Power (pec-586.cpp:94-109).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.is_512k() {
            wr(self.regs, 0, 0x00);
        } else {
            wr(self.regs, 0, 0x0E);
        }
        self.sync_into(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        if self.is_512k() {
            emit(plan, OpKind::InstallRead, HANDLER_P3G_PEC586_READ_HI, 0x8000, 0xFFFF)?;
        } else {
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        }
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_PEC586_WRITE, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3G_PEC586_READ, 0x5000, 0x5FFF)?;
        plan.push(PlanOp::cheat_ram(mem_cell(0), 0, 8, 0x6000))?;
        Ok(())
    }

    /// Legacy UNLPEC586Write:
    ///   reg[(A & 0x700) >> 8] = V; PEC586Hack = (reg[0] & 0x80) >> 7; Sync();
    /// The `PEC586Hack` global update happens in the C++ write thunk.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        let idx = ((addr & 0x700) >> 8) as usize;
        wr(self.regs, idx, val);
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

    fn spec(board: u32, prg_kb: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 256,
            chr_banks_8k: 8,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb,
            chr_kb: 0,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn board(prg_kb: u32) -> H07 {
        H07::new(spec(BOARD_PEC586, prg_kb)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut H07) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H07, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H07) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn cells_follow_legacy_registration_order_and_lengths() {
        let mut b = board(4096);
        let cells = b.state_cells_mut();
        assert_eq!(cells.len(), 3);
        assert!(cells.len() <= MAX_CELLS);
        assert_eq!(cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(cells.len_at(0), Some(8192));
        assert_eq!(cells.tag_at(1), Some(&b"REG\0"[..]));
        assert_eq!(cells.len_at(1), Some(2), "REG exposed length is 2");
        assert_eq!(cells.capacity_at(1), Some(8), "REG backing capacity is 8");
        assert_eq!(cells.tag_at(2), Some(&b"LNT\0"[..]));
        assert_eq!(cells.len_at(2), Some(4));
    }

    #[test]
    fn begins_with_the_wram_chip_mapping() {
        let b = board(4096);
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
    fn non_512k_power_uses_the_bs_table_and_installs_all_windows() {
        let mut b = board(4096);
        let p = power(&mut b);
        // Sync (5 ops): SetChr8, SetPrg8r, SetPrg16 0x8000, SetPrg16 0xC000,
        // SetMirror; + 5 installs + 1 CheatRam = 11.
        assert_eq!(p.len(), 11);
        // reg[0] = 0x0E -> bs_tbl[0x0E] = 0x23 -> high 2, low 3.
        assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x2));
        assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x3));
        assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(p[5], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF));
        assert_eq!(p[6], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF));
        assert_eq!(p[7], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        assert_eq!(
            p[8],
            (OpKind::InstallWrite as u8, HANDLER_P3G_PEC586_WRITE, 0x5000, 0x5FFF)
        );
        assert_eq!(
            p[9],
            (OpKind::InstallRead as u8, HANDLER_P3G_PEC586_READ, 0x5000, 0x5FFF)
        );
        assert_eq!(p[10], (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000));
    }

    #[test]
    fn non_512k_sync_uses_bs_table_halves() {
        let mut b = board(4096);
        power(&mut b);
        // reg[0] = 0x40 -> bs_tbl[0x40] = 0x02 -> high 0, low 2.
        let got = write(&mut b, 0x5000, 0x40);
        assert_eq!(got.len(), 5);
        assert_eq!(got[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0));
        assert_eq!(got[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x2));
        // $5400 is reg[4] (index (A & 0x700) >> 8).
        let got = write(&mut b, 0x5400, 0x10);
        assert_eq!(got.len(), 5, "only reg[4] changed, Sync still runs");
        assert_eq!(b.reg(4), 0x10);
    }

    #[test]
    fn is_512k_selects_the_power_initial_value_and_read_handler() {
        let mut b = board(512);
        assert_eq!(b.reg(0), 0, "fresh context starts at zero");
        let p = power(&mut b);
        assert_eq!(b.reg(0), 0x00);
        // reg[0] = 0 -> bs path skipped: no SetPrg16; 512K sync = 3 ops
        // (SetChr8, SetPrg8r, SetMirror) + 5 installs + CheatRam.
        assert_eq!(p.len(), 3 + 5 + 1);
        assert!(!p.iter().any(|o| o.0 == OpKind::SetPrg16 as u8));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(
            p[5],
            (OpKind::InstallRead as u8, HANDLER_P3G_PEC586_READ_HI, 0x8000, 0xFFFF)
        );
    }

    #[test]
    fn is_512k_sync_branches_on_reg0_bits() {
        let mut b = board(512);
        power(&mut b);
        // 0x10 -> setprg32(0x8000, reg0 & 7); mirror V (0x10 & 0x18 == 0x10).
        let got = write(&mut b, 0x5000, 0x13);
        assert_eq!(got.len(), 4);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 3));
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 1, 0));
        // 0x40 -> setprg8(0x8000, 0 | 0x20 | 0) = 0x20 (bit 0x40 set, bit 0x20 clear).
        let got = write(&mut b, 0x5000, 0x40);
        assert_eq!(got.len(), 4);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x20));
        // 0x60 -> (0x60 & 0x0F) | 0x20 | ((0x60 & 0x20) >> 1) = 0x30.
        let got = write(&mut b, 0x5000, 0x60);
        assert_eq!(got.len(), 4);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x30));
        // 0x18: bit 0x10 is set too -> setprg32(0x8000, 0x18 & 7 = 0), and
        // (0x18 & 0x18) == 0x18 -> horizontal mirror.
        let got = write(&mut b, 0x5000, 0x18);
        assert_eq!(got.len(), 4);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 0, 0));
        // 0x00 -> neither mapping branch fires, only SetChr8/SetPrg8r/SetMirror.
        let got = write(&mut b, 0x5000, 0x00);
        assert_eq!(got.len(), 3);
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, 1, 0));
    }

    #[test]
    fn write_indexes_the_register_file_by_addr_bits_8_to_10() {
        let mut b = board(4096);
        power(&mut b);
        write(&mut b, 0x5100, 0xAA);
        write(&mut b, 0x5200, 0xBB);
        write(&mut b, 0x5300, 0xCC);
        write(&mut b, 0x5400, 0xDD);
        write(&mut b, 0x5500, 0xEE);
        write(&mut b, 0x5600, 0xFF);
        write(&mut b, 0x5700, 0x77);
        assert_eq!(b.reg(1), 0xAA);
        assert_eq!(b.reg(2), 0xBB);
        assert_eq!(b.reg(3), 0xCC);
        assert_eq!(b.reg(4), 0xDD);
        assert_eq!(b.reg(5), 0xEE);
        assert_eq!(b.reg(6), 0xFF);
        assert_eq!(b.reg(7), 0x77);
    }

    #[test]
    fn resync_repeats_sync_and_reset_is_empty() {
        let mut b = board(4096);
        power(&mut b);
        write(&mut b, 0x5000, 0x40);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "no info->Reset in legacy");
        let rs = resync(&b);
        assert_eq!(rs.len(), 5);
        assert_eq!(rs[2], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0));
        assert_eq!(rs[3], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x2));
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(BOARD_PEC586, 4096);
        s.mapper_number = 257;
        s.mirror = 1;
        s.wram_size_hdr = 8;
        s.bat_wram_hdr = 0;
        let b = H07::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &257u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &8u32.to_le_bytes());
        assert_eq!(&dst[12..16], &0u32.to_le_bytes());
        let mut short = [0u8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }

    #[test]
    fn owns_only_ines_257() {
        assert!(owns_board(257));
        assert!(!owns_board(0));
        assert!(!owns_board(256));
        assert!(!owns_board(258));
        assert_eq!(H07::new(spec(256, 4096)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn bs_table_maps_every_index_to_prg16_halves() {
        let mut b = board(0);
        // 4 MiB profile maps reg0 through BS_TBL:
        // 0x00 -> 0x03 -> (0, 3); 0x05 -> 0x13 -> (1, 3); 0x0E -> 0x23 -> (2, 3);
        // 0x40 -> 0x02 -> (0, 2); 0x7F -> 0x67 -> (6, 7).
        for (r0, hi, lo) in [
            (0x00u8, 0u32, 3u32),
            (0x05, 1, 3),
            (0x0E, 2, 3),
            (0x40, 0, 2),
            (0x7F, 6, 7),
        ] {
            let p = write(&mut b, 0x5000, r0);
            assert_eq!(p.len(), 5);
            assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0x8000, hi));
            assert_eq!(p[3], (OpKind::SetPrg16 as u8, 0, 0xC000, lo));
            assert_eq!(p[4], (OpKind::SetMirror as u8, 0, 1, 0));
        }
    }
}
