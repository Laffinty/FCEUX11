//! Mapper family origF07 (current F07) on the Rust backend
//! (P3 batch 2, migration worker A).
//!
//! Single board: UNIF KS7013B, sentinel board code 604.  Legacy source:
//! src/boards/ks7013.cpp.
//!
//! * Sync: PRG16 $8000 = REG, PRG16 $C000 = ~0, mirror = MIRR, CHR8 0.
//! * Write $6000-$7FFF latches REG = V and Syncs.
//! * Write $8000-$FFFF latches MIRR = (V & 1) ^ 1 and Syncs.
//! * Power clears REG and MIRR and Syncs; Reset clears REG only (MIRR
//!   survives) and Syncs; StateRestore re-runs Sync.
//!
//! # Parity notes
//!
//! * Ex-state cells mirror the legacy SFORMAT StateRegs[] verbatim:
//!   REGS(1), MIRR(1).
//! * info->Reset is installed (legacy UNLKS7013BReset) and GameStateRestore
//!   always is; both decided by the C++ bridge.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F07_KS7013B_HI_WRITE,
    HANDLER_F07_KS7013B_LO_WRITE,
};
use crate::state_cells::StateCells;

/// Legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// UNIF KS7013B sentinel board code.
pub const BOARD_KS7013B: u32 = 604;

/// Whether this family owns the board.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_KS7013B
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F07 and stays valid for the context lifetime.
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

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family origF07 state machine (UNIF KS7013B).
pub struct F07 {
    spec: MapperSpec,
    cells: StateCells,
    /// Stable pointers to the cells in legacy registration order.
    ptrs: [*mut u8; 2],
}

impl F07 {
    /// Create the cartridge, with the legacy REGS(1)/MIRR(1) cells.
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 2];
        ptrs[0] = add_cell(&mut cells, b"REGS\0", 1)?;
        ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
        Ok(Self { spec, cells, ptrs })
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

    fn reg(&self) -> u8 {
        rd(self.ptrs[0])
    }

    fn set_reg(&self, v: u8) {
        wr(self.ptrs[0], v);
    }

    fn mirr(&self) -> u8 {
        rd(self.ptrs[1])
    }

    fn set_mirr(&self, v: u8) {
        wr(self.ptrs[1], v);
    }

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg16, 0, 0x8000, u32::from(self.reg()))?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        emit(plan, OpKind::SetMirror, 0, u32::from(self.mirr()), 0)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.set_reg(0);
        self.set_mirr(0);
        self.sync_into(plan)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F07_KS7013B_LO_WRITE, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_F07_KS7013B_HI_WRITE, 0x8000, 0xFFFF)?;
        Ok(())
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        self.set_reg(0);
        self.sync_into(plan)
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        if addr < 0x8000 {
            self.set_reg(val);
        } else {
            self.set_mirr((val & 1) ^ 1);
        }
        self.sync_into(plan)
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
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

    fn spec() -> MapperSpec {
        MapperSpec {
            board: BOARD_KS7013B,
            mapper_number: BOARD_KS7013B,
            prg_banks_16k: 32,
            chr_banks_8k: 16,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 512,
            chr_kb: 2048,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn b() -> F07 {
        F07::new(spec()).unwrap()
    }

    fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
        p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(m: &mut F07) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.power_into(&mut p).unwrap();
        ops(&p)
    }

    fn write(m: &mut F07, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.write_into(addr, val, 0, &mut p).unwrap();
        ops(&p)
    }

    fn reset(m: &mut F07) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.reset_into(&mut p).unwrap();
        ops(&p)
    }

    fn resync(m: &F07) -> Vec<(u8, u8, u32, u32)> {
        let mut p = Plan::new();
        m.resync_into(&mut p).unwrap();
        ops(&p)
    }

    fn cell_tag(m: &F07, idx: usize) -> String {
        let t = m.cells.tag_at(idx).unwrap();
        String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
    }

    #[test]
    fn owns_only_board_604() {
        assert!(owns_board(604));
        assert!(F07::new(spec()).is_ok());
        for code in [0u32, 175, 603, 605] {
            assert!(!owns_board(code), "board {code}");
            let mut s = spec();
            s.board = code;
            assert_eq!(F07::new(s).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn cells_match_the_legacy_state_regs() {
        let m = b();
        assert_eq!(m.cells.len(), 2);
        assert_eq!(cell_tag(&m, 0), "REGS");
        assert_eq!(m.cells.len_at(0).unwrap(), 1);
        assert_eq!(cell_tag(&m, 1), "MIRR");
        assert_eq!(m.cells.len_at(1).unwrap(), 1);
    }

    #[test]
    fn power_plan_matches_the_legacy_window_order() {
        let p = power(&mut b());
        assert_eq!(
            p,
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallWrite as u8, HANDLER_F07_KS7013B_LO_WRITE, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_F07_KS7013B_HI_WRITE, 0x8000, 0xFFFF),
            ]
        );
    }

    #[test]
    fn writes_latch_reg_and_mirr() {
        let mut m = b();
        let _ = power(&mut m);
        let p = write(&mut m, 0x6000, 0x05);
        assert_eq!(m.reg(), 5);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 5));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 0, 0));
        let p = write(&mut m, 0x8000, 0x00);
        assert_eq!(m.mirr(), 1);
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        let p = write(&mut m, 0xFFFF, 0xFF);
        assert_eq!(m.mirr(), 0);
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(m.reg(), 5);
    }

    #[test]
    fn reset_clears_reg_only_and_snapshot_is_strategy_a() {
        let mut m = b();
        let _ = power(&mut m);
        write(&mut m, 0x6000, 0x07);
        write(&mut m, 0x8000, 0x00); // MIRR = 1
        let p = reset(&mut m);
        assert_eq!(m.reg(), 0);
        assert_eq!(m.mirr(), 1);
        assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(p, resync(&m));
        let mut dst = [0u8; STATE_LEN];
        assert_eq!(m.snapshot_into(&mut dst).unwrap(), STATE_LEN);
        assert_eq!(&dst[0..4], &604u32.to_le_bytes());
    }
}
