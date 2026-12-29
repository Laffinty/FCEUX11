//! Mapper family origF12 (current generator F10) on the Rust backend
//! (P3 batch 2 worker B).
//!
//! Legacy sources: `src/boards/inlnsf.cpp`, `src/boards/235.cpp`,
//! `src/boards/8157.cpp`, `src/boards/bmc70in1.cpp`.
//! Boards: iNES 31 / 235; UNIF 8157 -> board 605, 70in1 -> 606, 70in1B -> 607.
//!
//! The per-board state cells mirror the legacy `SFORMAT` registration order
//! and tags byte for byte:
//!
//! * 31: REGS(8);
//! * 235: CREG(2 LE), OB(1), UROM(1), UDTA(1);
//! * 605: REST(1), CREG(2 LE);
//! * 606 / 607: LB(1), DPSW(1), PRG(1), CHR(1), BM(1), MIRR(1).
//!
//! The C++ read handlers (235 open-bus read, 8157 reset-adjusted read, 70in1
//! dip-switch read) read the cells directly and are implemented in the
//! bridge; this state machine only owns the mapping decisions and write side
//! effects.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3B_F12_BMC70IN1_WRITE,
    HANDLER_P3B_F12_BMC70IN1_READ, HANDLER_P3B_F12_M235_WRITE,
    HANDLER_P3B_F12_M235_READ, HANDLER_P3B_F12_M31_WRITE,
    HANDLER_P3B_F12_UNL8157_WRITE, HANDLER_P3B_F12_UNL8157_READ,
};
use crate::state_cells::StateCells;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// The board codes this module owns.
pub const BOARD_M31: u32 = 31;
pub const BOARD_M235: u32 = 235;
pub const BOARD_M8157: u32 = 605;
pub const BOARD_M70IN1: u32 = 606;
pub const BOARD_M70IN1B: u32 = 607;

/// Mirroring codes (legacy MI_H / MI_V / MI_0 / MI_1).
const MI_H: u32 = 0;
const MI_V: u32 = 1;
const MI_0: u32 = 2;

/// The board variant this context implements.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    M31,
    M235,
    M8157,
    M70In1,
    M70In1B,
}

/// Whether the ABI spec's board is one this module owns.
pub fn owns_board(board: u32) -> bool {
    matches!(
        board,
        BOARD_M31 | BOARD_M235 | BOARD_M8157 | BOARD_M70IN1 | BOARD_M70IN1B
    )
}

#[inline]
fn rd(p: *mut u8, i: usize) -> u8 {
    // SAFETY: every pointer used for a read names a cell this context owns
    // (and is only reached on the kind that installed that cell).
    unsafe { *p.add(i) }
}

#[inline]
fn wr(p: *mut u8, i: usize, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p.add(i) = v; }
}

#[inline]
fn rd_u16(p: *mut u8) -> u16 {
    // SAFETY: CREG is a 2-byte cell; little-endian matches the legacy uint16.
    unsafe { u16::from_le_bytes([*p, *p.add(1)]) }
}

#[inline]
fn wr_u16(p: *mut u8, v: u16) {
    let b = v.to_le_bytes();
    // SAFETY: same as rd_u16().
    unsafe {
        *p = b[0];
        *p.add(1) = b[1];
    }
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

/// Mapper family origF12 state machine.
pub struct F12 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    /// Per-kind cell pointers (unused slots are null):
    /// * 31:  c0 REGS(8)
    /// * 235: c0 CREG(2), c1 OB, c2 UROM, c3 UDTA
    /// * 605: c0 REST, c1 CREG(2)
    /// * 606/607: c0 LB, c1 DPSW, c2 PRG, c3 CHR, c4 BM, c5 MIRR
    c0: *mut u8,
    c1: *mut u8,
    c2: *mut u8,
    c3: *mut u8,
    c4: *mut u8,
    c5: *mut u8,
}

impl F12 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = match spec.board {
            BOARD_M31 => Kind::M31,
            BOARD_M235 => Kind::M235,
            BOARD_M8157 => Kind::M8157,
            BOARD_M70IN1 => Kind::M70In1,
            BOARD_M70IN1B => Kind::M70In1B,
            _ => return Err(MapperError::BadSpec),
        };
        let mut cells = StateCells::new();
        let null = core::ptr::null_mut();
        let (c0, c1, c2, c3, c4, c5) = match kind {
            Kind::M31 => (
                add_cell(&mut cells, b"REGS\0", 8)?,
                null,
                null,
                null,
                null,
                null,
            ),
            Kind::M235 => (
                add_cell(&mut cells, b"CREG\0", 2)?,
                add_cell(&mut cells, b"OB\0", 1)?,
                add_cell(&mut cells, b"UROM\0", 1)?,
                add_cell(&mut cells, b"UDTA\0", 1)?,
                null,
                null,
            ),
            Kind::M8157 => (
                add_cell(&mut cells, b"REST\0", 1)?,
                add_cell(&mut cells, b"CREG\0", 2)?,
                null,
                null,
                null,
                null,
            ),
            Kind::M70In1 | Kind::M70In1B => (
                add_cell(&mut cells, b"LB\0", 1)?,
                add_cell(&mut cells, b"DPSW\0", 1)?,
                add_cell(&mut cells, b"PRG\0", 1)?,
                add_cell(&mut cells, b"CHR\0", 1)?,
                add_cell(&mut cells, b"BM\0", 1)?,
                add_cell(&mut cells, b"MIRR\0", 1)?,
            ),
        };
        let this = Self {
            spec,
            kind,
            cells,
            c0,
            c1,
            c2,
            c3,
            c4,
            c5,
        };
        // BMC70in1_Init / BMC70in1B_Init set the dip-switch initial value.
        if kind == Kind::M70In1 {
            wr(this.c1, 0, 0x0D);
        } else if kind == Kind::M70In1B {
            wr(this.c1, 0, 0x06);
        }
        Ok(this)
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

    fn is_large_banks(&self) -> bool {
        self.kind == Kind::M70In1B
    }

    /// Legacy Sync() for the active board.
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.kind {
            Kind::M31 => self.sync_31(plan),
            Kind::M235 => self.sync_235(plan),
            Kind::M8157 => self.sync_8157(plan),
            Kind::M70In1 | Kind::M70In1B => self.sync_70in1(plan),
        }
    }

    /// inlnsf.cpp Sync(): eight 4 KiB PRG banks from regs[0..8].
    fn sync_31(&self, plan: &mut Plan) -> Result<(), MapperError> {
        for i in 0..8u32 {
            emit(
                plan,
                OpKind::SetPrg4r,
                0,
                0x8000 + 0x1000 * i,
                rd(self.c0, i as usize) as u32,
            )?;
        }
        Ok(())
    }

    /// 235.cpp Sync().
    fn sync_235(&self, plan: &mut Plan) -> Result<(), MapperError> {
        // Legacy PRGROMSize = head.ROM_size * 16384; the bridge folds that
        // into spec.prg_kb (KiB).
        let prgrom = self.spec.prg_kb.wrapping_mul(1024);
        let cmdreg = rd_u16(self.c0);
        if rd(self.c2, 0) != 0 {
            let pages = prgrom / (16 * 1024);
            let ud = rd(self.c3, 0) as u32;
            emit(plan, OpKind::SetPrg16, 0, 0x8000, (pages & 0xC0) | (ud & 7))?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, (pages & 0xC0) | 7)?;
            emit(plan, OpKind::SetMirror, 0, MI_V, 0)?;
        } else {
            let bank = (((cmdreg & 0x300) >> 3) | (cmdreg & 0x1F)) as u8;
            if (bank as u32) >= prgrom / (32 * 1024) {
                wr(self.c1, 0, 1);
            } else {
                if (cmdreg & 0x400) != 0 {
                    emit(plan, OpKind::SetMirror, 0, MI_0, 0)?;
                } else {
                    emit(plan, OpKind::SetMirror, 0, (((cmdreg >> 13) & 1) ^ 1) as u32, 0)?;
                }
                if (cmdreg & 0x800) != 0 {
                    let p = ((bank as u32) << 1) | (((cmdreg >> 12) & 1) as u32);
                    emit(plan, OpKind::SetPrg16, 0, 0x8000, p)?;
                    emit(plan, OpKind::SetPrg16, 0, 0xC000, p)?;
                } else {
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, bank as u32)?;
                }
            }
        }
        Ok(())
    }

    /// 8157.cpp Sync().
    fn sync_8157(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let cmdreg = rd_u16(self.c1);
        let base = ((cmdreg & 0x060) | ((cmdreg & 0x100) >> 1)) >> 2;
        let bank = (cmdreg & 0x01C) >> 2;
        let lbank = if (cmdreg & 0x200) != 0 {
            7
        } else if (cmdreg & 0x80) != 0 {
            bank
        } else {
            0
        };
        if self.spec.split_prg_chip != 0 {
            let chip = (base >> 3) as u8;
            emit(plan, OpKind::SetPrg16r, chip, 0x8000, bank as u32)?;
            emit(plan, OpKind::SetPrg16r, chip, 0xC000, lbank as u32)?;
        } else {
            emit(plan, OpKind::SetPrg16, 0, 0x8000, (base | bank) as u32)?;
            emit(plan, OpKind::SetPrg16, 0, 0xC000, (base | lbank) as u32)?;
        }
        emit(
            plan,
            OpKind::SetMirror,
            0,
            (((cmdreg & 2) >> 1) ^ 1) as u32,
            0,
        )?;
        Ok(())
    }

    /// bmc70in1.cpp Sync().
    fn sync_70in1(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let lb = rd(self.c0, 0) as u32;
        let prg = rd(self.c2, 0) as u32;
        let chr = rd(self.c3, 0) as u32;
        let bm = rd(self.c4, 0);
        let mirr = rd(self.c5, 0) as u32;
        match bm {
            0x00 | 0x10 => {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, lb | prg)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, lb | 7)?;
            }
            0x20 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (lb | prg) >> 1)?;
            }
            0x30 => {
                emit(plan, OpKind::SetPrg16, 0, 0x8000, lb | prg)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, lb | prg)?;
            }
            _ => {}
        }
        emit(plan, OpKind::SetMirror, 0, mirr, 0)?;
        if !self.is_large_banks() {
            emit(plan, OpKind::SetChr8, 0, 0, chr)?;
        }
        Ok(())
    }

    /// Legacy Power() in source order, then the initial Sync.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M31 => {
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                wr(self.c0, 7, 0xFF);
                self.sync_31(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F12_M31_WRITE,
                    0x5000,
                    0x5FFF,
                )?;
            }
            Kind::M235 => {
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F12_M235_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_P3B_F12_M235_READ,
                    0x8000,
                    0xFFFF,
                )?;
                wr_u16(self.c0, 0);
                wr(self.c3, 0, 0);
                wr(self.c2, 0, 0);
                self.sync_235(plan)?;
            }
            Kind::M8157 => {
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F12_UNL8157_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_P3B_F12_UNL8157_READ,
                    0x8000,
                    0xFFFF,
                )?;
                wr(self.c0, 0, 0);
                wr_u16(self.c1, 0);
                self.sync_8157(plan)?;
            }
            Kind::M70In1 | Kind::M70In1B => {
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                wr(self.c4, 0, 0);
                wr(self.c0, 0, 0);
                self.sync_70in1(plan)?;
                emit(
                    plan,
                    OpKind::InstallRead,
                    HANDLER_P3B_F12_BMC70IN1_READ,
                    0x8000,
                    0xFFFF,
                )?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F12_BMC70IN1_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
        }
        Ok(())
    }

    /// Write handlers, all windows funnel into one Rust entry point.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M31 => {
                if (0x5000..=0x5FFF).contains(&addr) {
                    wr(self.c0, (addr & 7) as usize, val);
                    self.sync_31(plan)?;
                }
            }
            Kind::M235 => {
                wr_u16(self.c0, addr as u16);
                wr(self.c3, 0, val);
                self.sync_235(plan)?;
            }
            Kind::M8157 => {
                wr_u16(self.c1, addr as u16);
                self.sync_8157(plan)?;
            }
            Kind::M70In1 | Kind::M70In1B => {
                if (addr & 0x4000) != 0 {
                    wr(self.c4, 0, (addr & 0x30) as u8);
                    wr(self.c2, 0, (addr & 7) as u8);
                } else {
                    wr(self.c5, 0, (((addr & 0x20) >> 5) ^ 1) as u8);
                    if self.is_large_banks() {
                        wr(self.c0, 0, ((addr & 3) << 3) as u8);
                    } else {
                        wr(self.c3, 0, (addr & 7) as u8);
                    }
                }
                self.sync_70in1(plan)?;
            }
        }
        Ok(())
    }

    /// Legacy Reset callback (31 has none; wired by the bridge only for
    /// 235 / 8157 / 70in1 / 70in1B).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M31 => Ok(()),
            Kind::M235 => {
                wr_u16(self.c0, 0);
                wr(self.c3, 0, 0);
                let prgrom = self.spec.prg_kb.wrapping_mul(1024);
                if (prgrom & 0x20000) != 0 {
                    let u = (rd(self.c2, 0) + 1) & 1;
                    wr(self.c2, 0, u);
                }
                self.sync_235(plan)
            }
            Kind::M8157 => {
                wr(self.c0, 0, 0);
                wr_u16(self.c1, 0);
                let r = (rd(self.c0, 0) + 1) & 0x1F;
                wr(self.c0, 0, r);
                self.sync_8157(plan)
            }
            Kind::M70In1 | Kind::M70In1B => {
                wr(self.c4, 0, 0);
                wr(self.c0, 0, 0);
                self.sync_70in1(plan)?;
                let v = (rd(self.c1, 0) + 1) & 0x0F;
                wr(self.c1, 0, v);
                Ok(())
            }
        }
    }

    /// Legacy StateRestore(): Sync() only (for every board in the family).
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

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 128,
            chr_banks_8k: 128,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 1024,
            chr_kb: 1024,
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

    fn power(b: &mut F12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F12, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn reset(b: &mut F12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_the_origf12_boards() {
        for board in [31u32, 235, 605, 606, 607] {
            assert!(owns_board(board), "F12 must own board {board}");
        }
        for board in [0u32, 2, 28, 117, 183, 222, 471] {
            assert!(!owns_board(board), "board {board} must not be owned by F12");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        for board in [0u32, 2, 28, 117, 222, 471] {
            assert_eq!(F12::new(spec(board)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn m70in1_and_b_variants_have_distinct_dipswitch_initials() {
        let a = F12::new(spec(606)).unwrap();
        assert_eq!(a.kind(), Kind::M70In1);
        let b = F12::new(spec(607)).unwrap();
        assert_eq!(b.kind(), Kind::M70In1B);
        assert_eq!(a.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x0D));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x06));
    }

    #[test]
    fn cells_match_the_legacy_state_regs_order() {
        let cases: &[(u32, &[(&[u8], usize)])] = &[
            (31, &[(b"REGS\0", 8)]),
            (235, &[(b"CREG\0", 2), (b"OB\0", 1), (b"UROM\0", 1), (b"UDTA\0", 1)]),
            (605, &[(b"REST\0", 1), (b"CREG\0", 2)]),
            (
                606,
                &[(b"LB\0", 1), (b"DPSW\0", 1), (b"PRG\0", 1), (b"CHR\0", 1), (b"BM\0", 1), (b"MIRR\0", 1)],
            ),
            (
                607,
                &[(b"LB\0", 1), (b"DPSW\0", 1), (b"PRG\0", 1), (b"CHR\0", 1), (b"BM\0", 1), (b"MIRR\0", 1)],
            ),
        ];
        for (board, want) in cases {
            let b = F12::new(spec(*board)).unwrap();
            assert_eq!(b.cells.len(), want.len(), "board {board} cell count");
            for (i, (tag, len)) in want.iter().enumerate() {
                assert_eq!(b.cells.tag_at(i), Some(*tag), "board {board} tag {i}");
                assert_eq!(b.cells.len_at(i), Some(*len as u32), "board {board} len {i}");
            }
        }
    }

    #[test]
    fn m31_power_sets_regs7_and_installs_and_syncs_four_kb_banks() {
        let mut b = F12::new(spec(31)).unwrap();
        let mut want = vec![(OpKind::SetChr8 as u8, 0, 0, 0)];
        for i in 0..8u32 {
            let bank = if i == 7 { 0xFF } else { 0 };
            want.push((OpKind::SetPrg4r as u8, 0, 0x8000 + 0x1000 * i, bank));
        }
        want.push((OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        want.push((OpKind::InstallWrite as u8, HANDLER_P3B_F12_M31_WRITE, 0x5000, 0x5FFF));
        assert_eq!(power(&mut b), want);
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(7) }), Some(0xFF));
    }

    #[test]
    fn m31_write_only_in_5000_window_and_syncs() {
        let mut b = F12::new(spec(31)).unwrap();
        power(&mut b);
        assert_eq!(write(&mut b, 0x6000, 0x12), Vec::new());
        let got = write(&mut b, 0x5005, 0x12);
        assert_eq!(got.len(), 8);
        assert_eq!(got[5], (OpKind::SetPrg4r as u8, 0, 0xD000, 0x12));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(5) }), Some(0x12));
        assert_eq!(reset(&mut b), Vec::new(), "31 has no legacy Reset");
        assert_eq!(resync(&b).len(), 8);
    }

    #[test]
    fn m235_power_installs_and_syncs_initial_state() {
        let mut b = F12::new(spec(235)).unwrap();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallWrite as u8, HANDLER_P3B_F12_M235_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_P3B_F12_M235_READ, 0x8000, 0xFFFF),
                (OpKind::SetMirror as u8, 0, MI_V, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
            ]
        );
    }

    #[test]
    fn m235_open_bus_when_bank_out_of_range() {
        // 64 KiB prgrom => 2 32 KiB pages; bank 0x23 is out of range.
        let mut s = spec(235);
        s.prg_kb = 64;
        let mut b = F12::new(s).unwrap();
        power(&mut b);
        assert_eq!(write(&mut b, 0x8123, 0x07), Vec::new());
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(1), "OB = 1");
        assert_eq!(
            b.cells.ptr_at(3).map(|p| unsafe { *p }),
            Some(0x07),
            "UDTA = 07"
        );
        let creg = b.cells.ptr_at(0).map(|p| unsafe { (*p as u16) | ((*p.add(1) as u16) << 8) });
        assert_eq!(creg, Some(0x8123));
    }

    #[test]
    fn m235_mirror_and_prg16_vs_prg32_branches() {
        let mut b = F12::new(spec(235)).unwrap();
        power(&mut b);
        // cmdreg 0x8000: bank 0 < 32; mirror = ((0x8000>>13)&1)^1 = 1;
        // bit 0x800 clear -> setprg32(bank 0).
        assert_eq!(
            write(&mut b, 0x8000, 0x00),
            vec![
                (OpKind::SetMirror as u8, 0, MI_V, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
            ]
        );
        // cmdreg 0x8C05: bank 5, 0x400 set -> MI_0, 0x800 set ->
        // setprg16(0x8000/C000, (5<<1)|0 = 10).
        assert_eq!(
            write(&mut b, 0x8C05, 0x03),
            vec![
                (OpKind::SetMirror as u8, 0, MI_0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 10),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 10),
            ]
        );
    }

    #[test]
    fn m235_reset_toggles_unrom_for_128k_roms_and_syncs_unrom_branch() {
        let mut s = spec(235);
        s.prg_kb = 128; // 128 KiB => bit 0x20000 set
        let mut b = F12::new(s).unwrap();
        power(&mut b);
        assert_eq!(
            reset(&mut b),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, MI_V, 0),
            ]
        );
        assert_eq!(b.cells.ptr_at(2).map(|p| unsafe { *p }), Some(1), "UROM = 1");
        // Second reset toggles unrom back to 0 and syncs the normal branch.
        assert_eq!(
            reset(&mut b),
            vec![
                (OpKind::SetMirror as u8, 0, MI_V, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
            ]
        );
        assert_eq!(b.cells.ptr_at(2).map(|p| unsafe { *p }), Some(0), "UROM = 0");
    }

    #[test]
    fn m235_reset_keeps_unrom_off_for_64k_roms() {
        let mut s = spec(235);
        s.prg_kb = 64;
        let mut b = F12::new(s).unwrap();
        power(&mut b);
        let got = reset(&mut b);
        assert_eq!(b.cells.ptr_at(2).map(|p| unsafe { *p }), Some(0));
        assert_eq!(
            got,
            vec![
                (OpKind::SetMirror as u8, 0, MI_V, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
            ]
        );
    }

    #[test]
    fn m235_writes_and_unrom_data_via_write_value() {
        let mut b = F12::new(spec(235)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x05);
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0x05));
    }

    #[test]
    fn m8157_power_and_mirror_branches() {
        let mut b = F12::new(spec(605)).unwrap();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallWrite as u8, HANDLER_P3B_F12_UNL8157_WRITE, 0x8000, 0x8000 + 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_P3B_F12_UNL8157_READ, 0x8000, 0x8000 + 0x7FFF),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        // cmdreg 0x9234: base 0x08, bank 5, 0x200 set -> lbank 7.
        // base | bank = 0x0D, base | lbank = 0x0F.
        assert_eq!(
            write(&mut b, 0x9234, 0x00),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0x0D),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0x0F),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        let creg = b.cells.ptr_at(1).map(|p| unsafe { (*p as u16) | ((*p.add(1) as u16) << 8) });
        assert_eq!(creg, Some(0x9234));
    }

    #[test]
    fn m8157_split_prg_chip_uses_setprg16r_with_base_chip() {
        let mut s = spec(605);
        s.split_prg_chip = 1;
        let mut b = F12::new(s).unwrap();
        let pw = power(&mut b);
        assert_eq!(
            pw[3],
            (OpKind::SetPrg16r as u8, 0, 0x8000, 0)
        );
        assert_eq!(pw[4], (OpKind::SetPrg16r as u8, 0, 0xC000, 0));
        // cmdreg 0x9234 -> base 0x08, chip = base >> 3 = 1, bank 5, lbank 7.
        assert_eq!(
            write(&mut b, 0x9234, 0x00),
            vec![
                (OpKind::SetPrg16r as u8, 1, 0x8000, 5),
                (OpKind::SetPrg16r as u8, 1, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
    }

    #[test]
    fn m8157_reset_increments_the_reset_counter_cell() {
        let mut b = F12::new(spec(605)).unwrap();
        power(&mut b);
        assert_eq!(
            reset(&mut b),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(1), "REST = 1");
        // Reset clears the cell to 0 then increments, so it stays 1.
        reset(&mut b);
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(1));
    }

    #[test]
    fn m70in1_power_and_write_branches() {
        let mut b = F12::new(spec(606)).unwrap();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_P3B_F12_BMC70IN1_READ, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3B_F12_BMC70IN1_WRITE, 0x8000, 0x8000 + 0x7FFF),
            ]
        );
        // A = 0x9234 (bit14 clear): mirror = ((0x9234 & 0x20) >> 5) ^ 1 = 0;
        // chr_bank = 4. Sync mode 0.
        assert_eq!(
            write(&mut b, 0x9234, 0x00),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 4),
            ]
        );
        // A = 0xD000: bit14 set -> bank_mode = 0x00, prg_bank = 0.
        write(&mut b, 0xD000, 0x00);
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p }), Some(0x00));
        // A = 0xD030: bank_mode 0x30, prg_bank 0 -> both windows prg_bank.
        assert_eq!(
            write(&mut b, 0xD030, 0x00),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 4),
            ]
        );
        // A = 0xD020: bank_mode 0x20 -> setprg32((0|0)>>1 = 0).
        assert_eq!(
            write(&mut b, 0xD020, 0x00),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 4),
            ]
        );
    }

    #[test]
    fn m70in1_reset_increments_hw_switch_after_sync() {
        let mut b = F12::new(spec(606)).unwrap();
        power(&mut b);
        write(&mut b, 0xD030, 0x00); // bank_mode 0x30
        let got = reset(&mut b);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 7),
                (OpKind::SetMirror as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p }), Some(0));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(0));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x0E), "DPSW = 0D+1");
    }

    #[test]
    fn m70in1b_uses_large_bank_and_skips_chr8() {
        let mut b = F12::new(spec(607)).unwrap();
        let pw = power(&mut b);
        assert_eq!(pw.len(), 6, "607 Sync emits no setchr8");
        assert_eq!(pw[4], (OpKind::InstallRead as u8, HANDLER_P3B_F12_BMC70IN1_READ, 0x8000, 0xFFFF));
        assert_eq!(pw[5], (OpKind::InstallWrite as u8, HANDLER_P3B_F12_BMC70IN1_WRITE, 0x8000, 0xFFFF));
        // A = 0x9003: mirror = 1; large_bank = 3 << 3 = 24; chr untouched.
        assert_eq!(
            write(&mut b, 0x9003, 0x00),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 24),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 31),
                (OpKind::SetMirror as u8, 0, 1, 0),
            ]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(24), "LB = 24");
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0), "CHR untouched");
        // Reset keeps DPSW counter and does not emit chr8.
        let rs = reset(&mut b);
        assert_eq!(rs.len(), 3);
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x07), "DPSW = 06+1");
    }
}
