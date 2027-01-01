//! Mapper family origH10 (current generator F32): iNES 186 (Family Study
//! Box / Fukutake Shoten) on the Rust backend (P3 batch 3 worker C).
//!
//! Legacy source: `src/boards/186.cpp`.  The file-level statics become
//! per-context state cells registered in legacy AddExState order:
//!
//! * WRAM (32768) — the chip-0x10 PRG RAM buffer
//!   (SetupCartPRGMapping(0x10, WRAM, 32768, 1) in Init);
//! * DREG (4) — `uint8 regs[4]`;
//! * SWRM (3072) — `uint8 SWRAM[3072]` ($4400-$4FFF, direct access).
//!
//! Legacy quirks preserved verbatim:
//! * `M186Power` runs `regs[0] = regs[1] = regs[2] = regs[3];` (a typo
//!   that copies the stale regs[3] into regs[0..2] instead of clearing);
//! * `M186Power` never calls `setmirror`;
//! * `M186Restore` only runs Sync() (CHR and mirror are not re-applied);
//! * `M186Write` stores when `A & 0x4203` is non-zero and always Syncs.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// iNES board 186.
pub const BOARD_M186: u32 = 186;

/// Handler ids (bridge constants of the same name and value in
/// src/mapper_p3g_rust.cpp).
pub const HANDLER_P3G_M186_READ: u8 = 234;
pub const HANDLER_P3G_M186_SWRAM_READ: u8 = 235;
pub const HANDLER_P3G_M186_WRITE: u8 = 245;
pub const HANDLER_P3G_M186_SWRAM_WRITE: u8 = 246;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAM size (32768).
pub const WRAM_LEN: usize = 32768;

/// Legacy SWRAM size (3072).
pub const SWRAM_LEN: usize = 3072;

/// PRG chip the WRAM buffer is mapped on.
pub const CHIP_WRAM: u8 = 0x10;

/// Whether the ABI spec's board belongs to the origH10 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M186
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

/// Mapper family origH10 state machine (iNES 186).
pub struct H10 {
    spec: MapperSpec,
    cells: StateCells,
    /// Cell 0: WRAM(32768).
    wram: *mut u8,
    /// Cell 1: DREG(4).
    regs: *mut u8,
    /// Cell 2: SWRM(3072).
    swram: *mut u8,
}

impl H10 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM), then StateRegs { DREG, SWRM }.
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let regs = add_cell(&mut cells, b"DREG\0", 4)?;
        let swram = add_cell(&mut cells, b"SWRM\0", SWRAM_LEN)?;
        Ok(Self {
            spec,
            cells,
            wram,
            regs,
            swram,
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

    /// Legacy Init: SetupCartPRGMapping(0x10, WRAM, 32768, 1).  WRAM is cell 0.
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

    /// Legacy Sync (186.cpp:65-69).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(
            plan,
            OpKind::SetPrg8r,
            CHIP_WRAM,
            0x6000,
            (rd(self.regs, 0) >> 6) as u32,
        )?;
        emit(plan, OpKind::SetPrg16, 0, 0x8000, rd(self.regs, 1) as u32)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, 0)?;
        Ok(())
    }

    /// Legacy M186Power (186.cpp:93-104).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0xFFFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3G_M186_READ, 0x4200, 0x43FF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M186_WRITE, 0x4200, 0x43FF)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3G_M186_SWRAM_READ, 0x4400, 0x4FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3G_M186_SWRAM_WRITE, 0x4400, 0x4FFF)?;
        plan.push(PlanOp::cheat_ram(mem_cell(0), 0, 32, 0x6000))?;
        // Legacy line 102: regs[0] = regs[1] = regs[2] = regs[3];
        let r3 = rd(self.regs, 3);
        wr(self.regs, 2, r3);
        wr(self.regs, 1, r3);
        wr(self.regs, 0, r3);
        self.sync_into(plan)?;
        Ok(())
    }

    /// Legacy M186Write (186.cpp:71-74):
    ///   if (A & 0x4203) regs[A & 3] = V; Sync();
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if (addr & 0x4203) != 0 {
            let idx = (addr & 3) as usize;
            wr(self.regs, idx, val);
        }
        self.sync_into(plan)
    }

    /// No info->Reset in legacy.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy M186Restore: Sync only (CHR and mirror are not re-applied).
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

    fn board() -> H10 {
        H10::new(spec(BOARD_M186)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut H10) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H10, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H10) -> Vec<(u8, u8, u32, u32)> {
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
        assert_eq!(cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(cells.len_at(0), Some(32768));
        assert_eq!(cells.tag_at(1), Some(&b"DREG\0"[..]));
        assert_eq!(cells.len_at(1), Some(4));
        assert_eq!(cells.tag_at(2), Some(&b"SWRM\0"[..]));
        assert_eq!(cells.len_at(2), Some(3072));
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
        assert_eq!(op.b, 32768 | (1u32 << 31));
    }

    #[test]
    fn power_installs_seven_windows_registers_wram_and_syncs() {
        let mut b = board();
        let p = power(&mut b);
        // SetChr8 + 6 installs + CheatRam + 3 Sync = 11.
        assert_eq!(p.len(), 11);
        assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(p[2], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0xFFFF));
        assert_eq!(p[3], (OpKind::InstallRead as u8, HANDLER_P3G_M186_READ, 0x4200, 0x43FF));
        assert_eq!(p[4], (OpKind::InstallWrite as u8, HANDLER_P3G_M186_WRITE, 0x4200, 0x43FF));
        assert_eq!(p[5], (OpKind::InstallRead as u8, HANDLER_P3G_M186_SWRAM_READ, 0x4400, 0x4FFF));
        assert_eq!(p[6], (OpKind::InstallWrite as u8, HANDLER_P3G_M186_SWRAM_WRITE, 0x4400, 0x4FFF));
        assert_eq!(p[7], (OpKind::CheatRam as u8, mem_cell(0), 32, 0x6000));
        assert_eq!(p[8], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(p[9], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[10], (OpKind::SetPrg16 as u8, 0, 0xC000, 0));
        // No setmirror in legacy M186Power.
        assert!(!p.iter().any(|o| o.0 == OpKind::SetMirror as u8));
    }

    #[test]
    fn power_copies_stale_regs3_into_regs0_to_regs2() {
        let mut b = board();
        // First power: regs[3] = 0 -> all stay zero.
        power(&mut b);
        // Write regs[3] only (A = 0x4203 hits A & 0x4203 != 0).
        let got = write(&mut b, 0x4203, 0x07);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(rd(b.regs, 3), 0x07);
        // Second power copies the stale regs[3] into regs[0..2].
        let p = power(&mut b);
        assert_eq!(rd(b.regs, 0), 0x07);
        assert_eq!(rd(b.regs, 1), 0x07);
        assert_eq!(rd(b.regs, 2), 0x07);
        assert_eq!(rd(b.regs, 3), 0x07);
        assert_eq!(p[8], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0x00));
        assert_eq!(p[9], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x07));
    }

    #[test]
    fn write_masks_by_4203_and_syncs_unconditionally() {
        let mut b = board();
        power(&mut b);
        // $4200: A & 0x4203 = 0x4200 != 0 -> regs[0] = 0x80, WRAM bank = 2.
        let got = write(&mut b, 0x4200, 0x80);
        assert_eq!(got.len(), 3);
        assert_eq!(rd(b.regs, 0), 0x80);
        assert_eq!(got[0], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 2));
        // $4201 -> regs[1] = 0x05 -> SetPrg16 0x8000 = 5.
        let got = write(&mut b, 0x4201, 0x05);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 5));
        // $4204 aliases index 0, $43FF aliases index 3.
        write(&mut b, 0x4204, 0x40);
        assert_eq!(rd(b.regs, 0), 0x40);
        assert_eq!(rd(b.regs, 3), 0x00);
        write(&mut b, 0x43FF, 0x03);
        assert_eq!(rd(b.regs, 3), 0x03);
        // $4202 -> regs[2], $43FD -> regs[1] (0x43FD & 3 == 1).
        write(&mut b, 0x4202, 0x33);
        assert_eq!(rd(b.regs, 2), 0x33);
        write(&mut b, 0x43FD, 0x12);
        assert_eq!(rd(b.regs, 1), 0x12);
        // Every address inside the installed $4200-$43FF window satisfies
        // `A & 0x4203 != 0` (bit 14 is always set), so the legacy mask never
        // rejects an in-window write.
        for a in 0x4200u32..=0x43FF {
            assert_ne!(a & 0x4203, 0, "addr {a:#x} must pass the legacy mask");
        }
    }

    #[test]
    fn resync_runs_sync_without_touching_chr_or_mirror() {
        let mut b = board();
        power(&mut b);
        write(&mut b, 0x4201, 0x05);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
        let rs = resync(&b);
        assert_eq!(rs.len(), 3);
        assert_eq!(rs[0], (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
        assert_eq!(rs[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x05));
        assert_eq!(rs[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0));
        assert!(!rs.iter().any(|o| o.0 == OpKind::SetChr8 as u8));
        assert!(!rs.iter().any(|o| o.0 == OpKind::SetMirror as u8));
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(BOARD_M186);
        s.mirror = 1;
        s.wram_size_hdr = 32;
        s.bat_wram_hdr = 0;
        let b = H10::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &186u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &32u32.to_le_bytes());
        assert_eq!(&dst[12..16], &0u32.to_le_bytes());
        let mut short = [0u8; 4];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }

    #[test]
    fn owns_only_ines_186() {
        assert!(owns_board(186));
        assert!(!owns_board(0));
        assert!(!owns_board(185));
        assert!(!owns_board(187));
        assert_eq!(H10::new(spec(185)).err(), Some(MapperError::BadSpec));
    }
}
