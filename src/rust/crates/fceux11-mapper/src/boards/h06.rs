//! Mapper family origH06 (current generator F28): UNIF-only KS7037 / LH10
//! (board codes 633 / 634) on the Rust backend (P3 batch 3 worker C).
//!
//! Legacy source: `src/boards/ks7037.cpp`.  Both UNIF names have their own
//! Init symbol (UNLKS7037_Init / LH10_Init) and share one write handler
//! (UNLKS7037Write, handler id 236).  The legacy file-level statics become
//! per-context state cells registered in legacy StateRegs order:
//!
//! * WRAM (8192) — the chip-0x10 PRG RAM buffer (also mapped by
//!   SetupCartPRGMapping(0x10, WRAM, 8192, 1) in Init);
//! * CMD (1) — the `cmd` register;
//! * REGS (8) — `reg[0..8]`.
//!
//! KS7037 tracks the CPU address space through setmirrorw (op 9) with the
//! four page bits reg[2], reg[4], reg[3], reg[5]; LH10 uses setmirror(0).

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
};
use crate::state_cells::StateCells;

/// UNIF sentinel board codes reserved by the P3-3B baseline.
pub const BOARD_KS7037: u32 = 633;
pub const BOARD_LH10: u32 = 634;

/// Handler id for the shared UNLKS7037Write thunk (bridge constant of the
/// same name and value in src/mapper_p3g_rust.cpp).
pub const HANDLER_P3G_KS7037_WRITE: u8 = 236;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAM size (ks7037.cpp: `WRAMSIZE = 8192`).
pub const WRAM_LEN: usize = 8192;

/// PRG chip the WRAM buffer is mapped on.
const CHIP_WRAM: u8 = 0x10;

/// Which UNIF board of the family this context is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Ks7037,
    Lh10,
}

pub fn kind_for(board: u32) -> Option<Kind> {
    match board {
        BOARD_KS7037 => Some(Kind::Ks7037),
        BOARD_LH10 => Some(Kind::Lh10),
        _ => None,
    }
}

pub fn owns_board(board: u32) -> bool {
    kind_for(board).is_some()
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

/// Mapper family origH06 state machine (UNIF KS7037 / LH10).
pub struct H06 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    /// Cell 0: WRAM(8192) — the chip 0x10 buffer.
    wram: *mut u8,
    /// Cell 1: CMD(1).
    cmd: *mut u8,
    /// Cell 2: REGS(8).
    regs: *mut u8,
}

impl H06 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = kind_for(spec.board).ok_or(MapperError::BadSpec)?;
        let mut cells = StateCells::new();
        // Legacy registration order: AddExState(WRAM), then StateRegs
        // { CMD, REGS }.
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let cmd = add_cell(&mut cells, b"CMD\0", 1)?;
        let regs = add_cell(&mut cells, b"REGS\0", 8)?;
        Ok(Self {
            spec,
            kind,
            cells,
            wram,
            cmd,
            regs,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy Init: SetupCartPRGMapping(0x10, WRAM, 8192, 1).  The WRAM cell
    /// is cell 0, so memory source id mem_cell(0).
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

    fn reg(&self, i: usize) -> u8 {
        rd(self.regs, i)
    }

    /// Legacy SyncKS7037.
    fn sync_ks(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg4r, CHIP_WRAM, 0x6000, 0)?;
        emit(plan, OpKind::SetPrg4r, 0, 0x7000, 15)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.reg(6) as u32)?;
        emit(plan, OpKind::SetPrg4r, 0, 0xA000, !3u32)?;
        emit(plan, OpKind::SetPrg4r, CHIP_WRAM, 0xB000, 1)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, self.reg(7) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        plan.push(PlanOp::set_mirror_w(
            (self.reg(2) & 1) as u32,
            (self.reg(4) & 1) as u32,
            (self.reg(3) & 1) as u32,
            (self.reg(5) & 1) as u32,
        ))?;
        Ok(())
    }

    /// Legacy SyncLH10.
    fn sync_lh(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x6000, !1u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.reg(6) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.reg(7) as u32)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0xC000, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetMirror, 0, 0, 0)?;
        Ok(())
    }

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.kind {
            Kind::Ks7037 => self.sync_ks(plan),
            Kind::Lh10 => self.sync_lh(plan),
        }
    }

    /// Legacy UNLKS7037Power / LH10Power.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        for i in 0..8usize {
            wr(self.regs, i, 0);
        }
        self.sync_into(plan)?;
        match self.kind {
            Kind::Ks7037 => {
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3G_KS7037_WRITE,
                    0x8000,
                    0x9FFF,
                )?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0xA000, 0xBFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3G_KS7037_WRITE,
                    0xC000,
                    0xFFFF,
                )?;
            }
            Kind::Lh10 => {
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3G_KS7037_WRITE,
                    0x8000,
                    0xBFFF,
                )?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0xC000, 0xDFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3G_KS7037_WRITE,
                    0xE000,
                    0xFFFF,
                )?;
                plan.push(PlanOp::cheat_ram(mem_cell(0), 0, 8, 0x6000))?;
            }
        }
        Ok(())
    }

    /// Legacy UNLKS7037Write:
    ///   switch (A & 0xE001) { case 0x8000: cmd = V & 7; break;
    ///                         case 0x8001: reg[cmd] = V; WSync(); break; }
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr & 0xE001 {
            0x8000 => wr(self.cmd, 0, val & 7),
            0x8001 => {
                let idx = (rd(self.cmd, 0) & 7) as usize;
                wr(self.regs, idx, val);
                self.sync_into(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// None of the boards sets info->Reset.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy StateRestore(): WSync() only.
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
            mapper_number: if board == BOARD_KS7037 || board == BOARD_LH10 {
                0
            } else {
                board
            },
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

    fn board(code: u32) -> H06 {
        H06::new(spec(code)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut H06) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H06, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H06) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn begins_with_the_wram_chip_mapping() {
        for code in [BOARD_KS7037, BOARD_LH10] {
            let b = board(code);
            let mut plan = Plan::new();
            b.begin(&mut plan).unwrap();
            assert_eq!(plan.len, 1);
            let op = plan.as_slice()[0];
            assert_eq!(op.kind, OpKind::SetupPrgMapping as u8);
            assert_eq!(op.aux, 0x10);
            assert_eq!(op.a, mem_cell(0) as u32);
            assert_eq!(op.b, 8192 | (1u32 << 31));
        }
    }

    #[test]
    fn cells_follow_legacy_registration_order_and_lengths() {
        for code in [BOARD_KS7037, BOARD_LH10] {
            let mut b = board(code);
            let cells = b.state_cells_mut();
            assert_eq!(cells.len(), 3);
            assert!(cells.len() <= MAX_CELLS);
            assert_eq!(cells.tag_at(0), Some(&b"WRAM\0"[..]));
            assert_eq!(cells.len_at(0), Some(8192));
            assert_eq!(cells.tag_at(1), Some(&b"CMD\0"[..]));
            assert_eq!(cells.len_at(1), Some(1));
            assert_eq!(cells.tag_at(2), Some(&b"REGS\0"[..]));
            assert_eq!(cells.len_at(2), Some(8));
        }
    }

    #[test]
    fn ks7037_power_syncs_and_installs_the_four_windows() {
        let mut b = board(BOARD_KS7037);
        let p = power(&mut b);
        assert_eq!(p.len(), 9 + 5);
        assert_eq!(p[0], (OpKind::SetPrg4r as u8, 0x10, 0x6000, 0));
        assert_eq!(p[1], (OpKind::SetPrg4r as u8, 0, 0x7000, 15));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(p[3], (OpKind::SetPrg4r as u8, 0, 0xA000, 0xFFFF_FFFC));
        assert_eq!(p[4], (OpKind::SetPrg4r as u8, 0x10, 0xB000, 1));
        assert_eq!(p[5], (OpKind::SetPrg8 as u8, 0, 0xC000, 0));
        assert_eq!(p[6], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        assert_eq!(p[7], (OpKind::SetChr8 as u8, 0, 0, 0));
        // setmirrorw(reg2&1, reg4&1, reg3&1, reg5&1) packed one byte each.
        assert_eq!(p[8], (OpKind::SetMirrorW as u8, 0, 0, 0));
        assert_eq!(p[9], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(p[10], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF));
        assert_eq!(
            p[11],
            (OpKind::InstallWrite as u8, HANDLER_P3G_KS7037_WRITE, 0x8000, 0x9FFF)
        );
        assert_eq!(p[12], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0xA000, 0xBFFF));
        assert_eq!(
            p[13],
            (OpKind::InstallWrite as u8, HANDLER_P3G_KS7037_WRITE, 0xC000, 0xFFFF)
        );
        // No CheatAddRAM on KS7037.
        assert!(!p.iter().any(|o| o.0 == OpKind::CheatRam as u8));
    }

    #[test]
    fn lh10_power_syncs_installs_three_windows_and_cheat_ram() {
        let mut b = board(BOARD_LH10);
        let p = power(&mut b);
        assert_eq!(p.len(), 7 + 5);
        assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0xFFFF_FFFE));
        assert_eq!(p[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0));
        assert_eq!(p[3], (OpKind::SetPrg8r as u8, 0x10, 0xC000, 0));
        assert_eq!(p[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        assert_eq!(p[5], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[6], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(p[7], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(
            p[8],
            (OpKind::InstallWrite as u8, HANDLER_P3G_KS7037_WRITE, 0x8000, 0xBFFF)
        );
        assert_eq!(p[9], (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0xC000, 0xDFFF));
        assert_eq!(
            p[10],
            (OpKind::InstallWrite as u8, HANDLER_P3G_KS7037_WRITE, 0xE000, 0xFFFF)
        );
        // CheatRam: source = cell 0, pages 8, addr 0x6000.
        assert_eq!(p[11], (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000));
    }

    #[test]
    fn write_decodes_command_and_register_writes() {
        let mut b = board(BOARD_KS7037);
        power(&mut b);
        // Command write: cmd = V & 7, no Sync.
        let got = write(&mut b, 0x8000, 0x0F);
        assert!(got.is_empty());
        assert_eq!(b.cmd_byte(), 7);
        // Register write through cmd 6 -> reg[6] = 0x15 and Sync.
        write(&mut b, 0x8000, 0x06);
        let got = write(&mut b, 0x8001, 0x15);
        assert_eq!(got.len(), 9);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x15));
        // Alias $9001 hits the same case (A & 0xE001 == 0x8001).
        write(&mut b, 0x9000, 0x07);
        let got = write(&mut b, 0x9001, 0xFC);
        assert_eq!(got[5], (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFC));
        // $A000 and $C000 never match a case.
        assert!(write(&mut b, 0xA000, 0x11).is_empty());
        assert!(write(&mut b, 0xC000, 0x55).is_empty());
        assert!(write(&mut b, 0xFFFF, 0x66).is_empty());
    }

    #[test]
    fn ks7037_mirrorw_packs_the_four_register_bits() {
        let mut b = board(BOARD_KS7037);
        power(&mut b);
        // reg[3]=0x05 -> bit0 = 1 -> v2 = 1 (asm uses reg3&1 for C).
        write(&mut b, 0x8000, 0x03);
        let got = write(&mut b, 0x8001, 0x05);
        // v0 = reg2&1 = 0, v1 = reg4&1 = 0, v2 = reg3&1 = 1, v3 = reg5&1 = 0
        assert_eq!(got[8], (OpKind::SetMirrorW as u8, 0, 1 << 16, 0));
        write(&mut b, 0x8000, 0x02);
        write(&mut b, 0x8001, 0x01);
        write(&mut b, 0x8000, 0x04);
        write(&mut b, 0x8001, 0x01);
        write(&mut b, 0x8000, 0x05);
        let got = write(&mut b, 0x8001, 0x01);
        assert_eq!(
            got[8],
            (
                OpKind::SetMirrorW as u8,
                0,
                1 | (1 << 8) | (1 << 16) | (1 << 24),
                0
            )
        );
    }

    #[test]
    fn lh10_write_uses_prg8_for_reg6_and_reg7() {
        let mut b = board(BOARD_LH10);
        power(&mut b);
        write(&mut b, 0x8000, 0x06);
        let got = write(&mut b, 0x8001, 0x21);
        assert_eq!(got.len(), 7);
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x21));
        write(&mut b, 0x8000, 0x07);
        let got = write(&mut b, 0x8001, 0x42);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x42));
        // The $A000 window has no case after masking.
        assert!(write(&mut b, 0xA000, 0x12).is_empty());
    }

    #[test]
    fn resync_repeats_sync_and_reset_is_empty() {
        for code in [BOARD_KS7037, BOARD_LH10] {
            let mut b = board(code);
            power(&mut b);
            write(&mut b, 0x8000, 0x06);
            write(&mut b, 0x8001, 0x33);
            let mut plan = Plan::new();
            b.reset_into(&mut plan).unwrap();
            assert_eq!(plan.len, 0, "board {code} reset is empty");
            let rs = resync(&b);
            assert!(!rs.is_empty());
            // Resync mirrors the current sync state (reg[6] = 0x33).
            match b.kind() {
                Kind::Ks7037 => {
                    assert_eq!(rs.len(), 9);
                    assert_eq!(rs[2], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x33));
                }
                Kind::Lh10 => {
                    assert_eq!(rs.len(), 7);
                    assert_eq!(rs[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x33));
                }
            }
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(BOARD_KS7037);
        s.mapper_number = 0;
        s.mirror = 2;
        s.wram_size_hdr = 16;
        s.bat_wram_hdr = 32;
        let b = H06::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &0u32.to_le_bytes());
        assert_eq!(&dst[4..8], &2u32.to_le_bytes());
        assert_eq!(&dst[8..12], &16u32.to_le_bytes());
        assert_eq!(&dst[12..16], &32u32.to_le_bytes());
        let mut short = [0u8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }

    #[test]
    fn owns_only_its_two_sentinel_codes() {
        assert!(owns_board(633));
        assert!(owns_board(634));
        assert!(!owns_board(0));
        assert!(!owns_board(632));
        assert!(!owns_board(635));
        assert_eq!(H06::new(spec(632)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn ks7037_setmirrorw_pages_follow_regs_2_4_3_5() {
        let mut b = board(BOARD_KS7037);
        let _ = power(&mut b);
        // cmd 2 -> reg2 = 1, cmd 4 -> reg4 = 1: v0 and v1 are set.
        let _ = write(&mut b, 0x8000, 0x02);
        let _ = write(&mut b, 0x8001, 0x01);
        let _ = write(&mut b, 0x8000, 0x04);
        let p = write(&mut b, 0x8001, 0x01);
        assert_eq!(p[8], (OpKind::SetMirrorW as u8, 0, 0x0000_0101, 0));
        // cmd 3 -> reg3 = 1: v2 joins (v0 | v1 | v2).
        let _ = write(&mut b, 0x8000, 0x03);
        let p = write(&mut b, 0x8001, 0x01);
        assert_eq!(p[8], (OpKind::SetMirrorW as u8, 0, 0x0001_0101, 0));
        // cmd 5 -> reg5 = 1: v3 joins.
        let _ = write(&mut b, 0x8000, 0x05);
        let p = write(&mut b, 0x8001, 0x01);
        assert_eq!(p[8], (OpKind::SetMirrorW as u8, 0, 0x0101_0101, 0));
    }

    impl H06 {
        fn cmd_byte(&self) -> u8 {
            rd(self.cmd, 0)
        }
    }
}
