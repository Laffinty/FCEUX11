//! Mapper family F19 (origF19, current generator F16) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources: `src/boards/185.cpp` (iNES 181 / 185) and
//! `src/boards/bmc13in1jy110.cpp` (UNIF 13in1JY110, board code 609).
//!
//! * state: 181/185 register one 1-byte cell `DREG`; UNIF 13in1JY110
//!   registers `BNM` (1), `BMV` (1), `PRGB` (4) in legacy StateRegs order;
//! * dummy CHR: 181/185 allocate an 8 KiB 0xFF-filled `DummyCHR` buffer at
//!   Init and call `SetupCartCHRMapping(0x10, DummyCHR, 8192, 0)`.  The
//!   buffer is owned by this board (exposed as the ABI's WRAM hand-off) and
//!   is not an ex-state chunk; begin() emits the SetupChrMapping op (23);
//! * power: 181/185 reset `DREG = 0`, Sync(), setprg16($8000, 0),
//!   setprg16($C000, ~0), then install the $8000-$FFFF write (handler 210)
//!   and CartBR read windows; 609 resets PRGB/BNM/BMV, setprg32($8000, 0),
//!   setchr8(0), then installs the same two windows;
//! * Sync(): 181 toggles setchr8(0) vs setchr8r(0x10, 0) on `DREG & 1`;
//!   185 toggles on `(DREG & 3) != 0 && DREG != 0x13`; 609 runs the legacy
//!   switch on `BNM & 7` with its two fallthroughs (1 -> 4, 5 -> 2);
//! * write ($8000-$FFFF): 181/185 set `DREG = V` and Sync(); 609 switches
//!   on the exact address ($8000-$8003 PRGB, $D000 BNM, $D001 setmirror(V&3),
//!   $D002 no-op, $D003 BMV), then Sync() unconditionally;
//! * resync (GameStateRestore): Sync();
//! * reset: default empty plan (none of the three boards sets info->Reset);
//! * snapshot: the 16-byte StrategyA body (mapper_number, mirror, wram,
//!   battery wram), same shape as the other post-P3 families.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F19_WRITE, MEM_WRAM,
};
use crate::state_cells::StateCells;

/// iNES board 181.
pub const BOARD_M181: u32 = 181;
/// iNES board 185.
pub const BOARD_M185: u32 = 185;
/// UNIF-only board code for 13in1JY110 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_13IN1: u32 = 609;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy `DummyCHR` allocation size (185.cpp: `FCEU_gmalloc_unique(8192)`).
pub const DUMMY_CHR_LEN: usize = 8192;

/// CHR chip the dummy buffer is mapped on (legacy chip 0x10).
pub const CHIP_DUMMY_CHR: u8 = 0x10;

/// Number of ex-state chunks on 181/185: DREG(1).
pub const CELL_COUNT_181_185: usize = 1;
/// Number of ex-state chunks on 609: BNM(1), BMV(1), PRGB(4).
pub const CELL_COUNT_13IN1: usize = 3;

/// Whether the ABI spec's board belongs to the F19 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M181 | BOARD_M185 | BOARD_UNIF_13IN1)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F19 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay inside the cell they own.
    unsafe { p.add(i) }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family F19 state machine (181 / 185 / UNIF 13in1JY110).
pub struct F19 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    // 181/185
    dreg: *mut u8,
    dummy: Option<Box<[u8]>>,
    // 609 (UNIF 13in1JY110)
    bnm: *mut u8,
    bmv: *mut u8,
    prgb: *mut u8,
}

impl F19 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        if board == BOARD_UNIF_13IN1 {
            // Legacy StateRegs order/lengths: BNM(1), BMV(1), PRGB(4).
            let bnm = add_cell(&mut cells, b"BNM\0", 1)?;
            let bmv = add_cell(&mut cells, b"BMV\0", 1)?;
            let prgb = add_cell(&mut cells, b"PRGB\0", 4)?;
            Ok(Self {
                spec,
                board,
                cells,
                dreg: core::ptr::null_mut(),
                dummy: None,
                bnm,
                bmv,
                prgb,
            })
        } else {
            // Legacy StateRegs: { &datareg, 1, "DREG" }.
            let dreg = add_cell(&mut cells, b"DREG\0", 1)?;
            // Legacy Init fills DummyCHR with 0xFF after FCEU_gmalloc.
            let buf = vec![0xFFu8; DUMMY_CHR_LEN].into_boxed_slice();
            Ok(Self {
                spec,
                board,
                cells,
                dreg,
                dummy: Some(buf),
                bnm: core::ptr::null_mut(),
                bmv: core::ptr::null_mut(),
                prgb: core::ptr::null_mut(),
            })
        }
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.board
    }

    /// Stable address of the 181/185 dummy CHR buffer (null for 609).
    pub fn dummy_ptr(&self) -> *mut u8 {
        match self.dummy.as_ref() {
            Some(b) => b.as_ptr() as *mut u8,
            None => core::ptr::null_mut(),
        }
    }

    pub fn dummy_len(&self) -> usize {
        if self.dummy.is_some() { DUMMY_CHR_LEN } else { 0 }
    }

    pub fn dreg(&self) -> u8 {
        if self.dreg.is_null() { 0 } else { rd(self.dreg) }
    }

    pub fn bnm(&self) -> u8 {
        if self.bnm.is_null() { 0 } else { rd(self.bnm) }
    }

    pub fn bmv(&self) -> u8 {
        if self.bmv.is_null() { 0 } else { rd(self.bmv) }
    }

    pub fn prgb(&self, i: usize) -> u8 {
        if self.prgb.is_null() { 0 } else { rd(off(self.prgb, i & 3)) }
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy Sync181 / Sync185 / Sync (bmc13in1jy110).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.board == BOARD_UNIF_13IN1 {
            return self.sync_13in1(plan);
        }
        let dreg = self.dreg();
        let use_dummy = if self.board == BOARD_M181 {
            (dreg & 1) != 0
        } else {
            // Sync185: if ((datareg & 3) && (datareg != 0x13)) setchr8(0)
            // else setchr8r(0x10, 0).
            !((dreg & 3) != 0 && dreg != 0x13)
        };
        if use_dummy {
            emit(plan, OpKind::SetChr8r, CHIP_DUMMY_CHR, 0, 0)?;
        } else {
            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        }
        Ok(())
    }

    /// Legacy Sync() of bmc13in1jy110.cpp, including both fallthroughs.
    fn sync_13in1(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let bnm = rd(self.bnm);
        let bv = rd(self.bmv) & 7;
        let p0 = rd(off(self.prgb, 0));
        let p1 = rd(off(self.prgb, 1));
        let p2 = rd(off(self.prgb, 2));
        let p3 = rd(off(self.prgb, 3));
        match bnm & 7 {
            0 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (bv & 7) as u32)?;
            }
            1 => {
                // case 1 falls through to case 4.
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0x8000,
                    ((8 + (bv & 7)) >> 1) as u32 + p1 as u32,
                )?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, ((bv & 7) >> 1) as u32)?;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (8 + (bv & 7)) as u32)?;
            }
            4 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, (8 + (bv & 7)) as u32)?;
            }
            5 => {
                // case 5 falls through to case 2.
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0x8000,
                    ((8 + (bv & 7)) >> 1) as u32 + p1 as u32,
                )?;
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0xC000,
                    ((8 + (bv & 7)) >> 1) as u32 + p3 as u32,
                )?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, (p0 >> 2) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, p1 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, p2 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
            }
            2 => {
                emit(plan, OpKind::SetPrg8, 0, 0x8000, (p0 >> 2) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, p1 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, p2 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
            }
            3 => {
                emit(plan, OpKind::SetPrg8, 0, 0x8000, p0 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, p1 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, p2 as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, p3 as u32)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy Init phase: SetupCartCHRMapping(0x10, DummyCHR, 8192, 0) for
    /// 181/185; UNIF 13in1JY110 has no Init-phase mapping.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_UNIF_13IN1 {
            return Ok(());
        }
        plan.push(PlanOp::setup_chr_mapping(
            CHIP_DUMMY_CHR,
            MEM_WRAM,
            DUMMY_CHR_LEN as u32,
            false,
        ))?;
        Ok(())
    }

    /// Legacy MPower (181/185) and BMC13in1JY110Power (609).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_UNIF_13IN1 {
            for i in 0..4usize {
                wr(off(self.prgb, i), 0);
            }
            wr(self.bnm, 0);
            wr(self.bmv, 0);
            emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            emit(
                plan,
                OpKind::InstallWrite,
                HANDLER_P3_F19_WRITE,
                0x8000,
                0xFFFF,
            )?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            return Ok(());
        }
        wr(self.dreg, 0);
        self.sync_into(plan)?;
        emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_P3_F19_WRITE,
            0x8000,
            0xFFFF,
        )?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        Ok(())
    }

    /// Legacy MWrite (181/185) and BMC13in1JY110Write (609).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if self.board != BOARD_UNIF_13IN1 {
            wr(self.dreg, val);
            return self.sync_into(plan);
        }
        match addr {
            0x8000..=0x8003 => wr(off(self.prgb, (addr & 3) as usize), val),
            0xD000 => wr(self.bnm, val),
            0xD001 => emit(plan, OpKind::SetMirror, 0, (val & 3) as u32, 0)?,
            0xD002 => {}
            0xD003 => wr(self.bmv, val),
            _ => {}
        }
        self.sync_13in1(plan)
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
    use crate::dispatch::MapperBoard;
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR, MEM_WRAM};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: if board == BOARD_UNIF_13IN1 { 0 } else { board },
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

    fn power(b: &mut F19) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F19, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn begin(b: &F19) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F19) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_the_f19_boards() {
        assert!(owns_board(181));
        assert!(owns_board(185));
        assert!(owns_board(609));
        for board in [0u32, 1, 2, 58, 77, 90, 103, 180, 182, 186, 222, 471, 608, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F19");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F19::new(spec(180)).err(), Some(MapperError::BadSpec));
        assert_eq!(F19::new(spec(610)).err(), Some(MapperError::BadSpec));
        assert_eq!(F19::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_181_185_are_the_single_dreg_cell() {
        for board in [BOARD_M181, BOARD_M185] {
            let b = F19::new(spec(board)).unwrap();
            let cells = &b.cells;
            assert_eq!(cells.len(), CELL_COUNT_181_185);
            assert_eq!(cells.tag_at(0), Some(&b"DREG\0"[..]));
            assert_eq!(cells.len_at(0), Some(1));
            assert_eq!(cells.capacity_at(0), Some(1));
            assert_eq!(b.dreg(), 0);
        }
    }

    #[test]
    fn cells_609_are_bnm_bmv_prgb_in_legacy_order() {
        let b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        let cells = &b.cells;
        assert_eq!(cells.len(), CELL_COUNT_13IN1);
        assert_eq!(cells.tag_at(0), Some(&b"BNM\0"[..]));
        assert_eq!(cells.len_at(0), Some(1));
        assert_eq!(cells.tag_at(1), Some(&b"BMV\0"[..]));
        assert_eq!(cells.len_at(1), Some(1));
        assert_eq!(cells.tag_at(2), Some(&b"PRGB\0"[..]));
        assert_eq!(cells.len_at(2), Some(4));
        assert_eq!(cells.capacity_at(2), Some(4));
    }

    #[test]
    fn dummy_chr_is_0xff_filled_and_begin_emits_the_setup_op() {
        for board in [BOARD_M181, BOARD_M185] {
            let b = F19::new(spec(board)).unwrap();
            let p = b.dummy_ptr();
            assert!(!p.is_null());
            assert_eq!(b.dummy_len(), DUMMY_CHR_LEN);
            let bytes = unsafe { core::slice::from_raw_parts(p, DUMMY_CHR_LEN) };
            assert!(bytes.iter().all(|&x| x == 0xFF), "DummyCHR must be 0xFF-filled");
            assert_eq!(
                begin(&b),
                vec![(
                    OpKind::SetupChrMapping as u8,
                    CHIP_DUMMY_CHR,
                    MEM_WRAM as u32,
                    DUMMY_CHR_LEN as u32 | (0u32 << 31)
                )]
            );
        }
        // 609 has no dummy CHR and no Init-phase mapping.
        let b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        assert!(b.dummy_ptr().is_null());
        assert_eq!(b.dummy_len(), 0);
        assert!(begin(&b).is_empty());
    }

    #[test]
    fn power_181_and_185_share_the_prg_and_handler_plan_but_differ_in_sync() {
        let mut b181 = F19::new(spec(BOARD_M181)).unwrap();
        assert_eq!(
            power(&mut b181),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (
                    OpKind::InstallWrite as u8,
                    HANDLER_P3_F19_WRITE,
                    0x8000,
                    0xFFFF
                ),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!(b181.dreg(), 0);

        let mut b185 = F19::new(spec(BOARD_M185)).unwrap();
        assert_eq!(
            power(&mut b185),
            vec![
                (OpKind::SetChr8r as u8, CHIP_DUMMY_CHR, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (
                    OpKind::InstallWrite as u8,
                    HANDLER_P3_F19_WRITE,
                    0x8000,
                    0xFFFF
                ),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );
        // Power re-zeroes a previously written register.
        write(&mut b185, 0x8000, 0x13);
        assert_eq!(b185.dreg(), 0x13);
        power(&mut b185);
        assert_eq!(b185.dreg(), 0);
    }

    #[test]
    fn write_181_toggles_on_bit0_and_stores_the_register() {
        let mut b = F19::new(spec(BOARD_M181)).unwrap();
        power(&mut b);
        // DREG & 1 == 0 -> setchr8(0) (chip 0)
        for v in [0x00u8, 0x02, 0xFE, 0x80] {
            assert_eq!(
                write(&mut b, 0x8000, v),
                vec![(OpKind::SetChr8 as u8, 0, 0, 0)],
                "v={v:#04x}"
            );
            assert_eq!(b.dreg(), v);
        }
        // DREG & 1 != 0 -> setchr8r(0x10, 0) (the dummy CHR chip)
        for v in [0x01u8, 0x03, 0xFF, 0x13] {
            assert_eq!(
                write(&mut b, 0x8000, v),
                vec![(OpKind::SetChr8r as u8, CHIP_DUMMY_CHR, 0, 0)],
                "v={v:#04x}"
            );
            assert_eq!(b.dreg(), v);
        }
        // The window is $8000-$FFFF and the write value is the register.
        assert_eq!(
            write(&mut b, 0xFFFF, 0x80),
            vec![(OpKind::SetChr8 as u8, 0, 0, 0)]
        );
        assert_eq!(b.dreg(), 0x80);
        assert_eq!(
            write(&mut b, 0xBFFF, 0x02),
            vec![(OpKind::SetChr8 as u8, 0, 0, 0)]
        );
        assert_eq!(b.dreg(), 0x02);
    }

    #[test]
    fn write_185_uses_the_dirty_two_bit_predicate_and_excludes_0x13() {
        let mut b = F19::new(spec(BOARD_M185)).unwrap();
        power(&mut b);
        // (DREG & 3) != 0 && DREG != 0x13 -> setchr8(0)
        let chip0 = vec![(OpKind::SetChr8 as u8, 0, 0, 0)];
        let dummy = vec![(OpKind::SetChr8r as u8, CHIP_DUMMY_CHR, 0, 0)];
        for v in [0x01u8, 0x02, 0x03, 0x12, 0xFF] {
            assert_eq!(write(&mut b, 0x8000, v), chip0, "v={v:#04x}");
            assert_eq!(b.dreg(), v);
        }
        // The remaining values take setchr8r(0x10, 0).
        for v in [0x00u8, 0x04, 0x08, 0x10, 0x20, 0x13] {
            assert_eq!(write(&mut b, 0x8000, v), dummy, "v={v:#04x}");
            assert_eq!(b.dreg(), v);
        }
    }

    #[test]
    fn resync_reapplies_sync_and_reset_is_empty() {
        let mut b = F19::new(spec(BOARD_M185)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x13);
        assert_eq!(resync(&b), vec![(OpKind::SetChr8r as u8, CHIP_DUMMY_CHR, 0, 0)]);
        write(&mut b, 0x8000, 0x01);
        assert_eq!(resync(&b), vec![(OpKind::SetChr8 as u8, 0, 0, 0)]);

        let mut plan = Plan::new();
        plan.len = 2;
        MapperBoard::reset(&mut b, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "legacy 181/185 have no Reset");
        // resync does not modify the register.
        assert_eq!(b.dreg(), 0x01);
    }

    #[test]
    fn power_609_emits_the_legacy_plan_and_resets_every_register() {
        let mut b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        // Dirty every register first, then power must reset them all.
        write(&mut b, 0x8000, 0x11);
        write(&mut b, 0x8001, 0x22);
        write(&mut b, 0x8002, 0x33);
        write(&mut b, 0x8003, 0x44);
        write(&mut b, 0xD000, 0x05);
        write(&mut b, 0xD003, 0x07);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (
                    OpKind::InstallWrite as u8,
                    HANDLER_P3_F19_WRITE,
                    0x8000,
                    0xFFFF
                ),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!(b.bnm(), 0);
        assert_eq!(b.bmv(), 0);
        for i in 0..4usize {
            assert_eq!(b.prgb(i), 0);
        }
    }

    #[test]
    fn write_609_prgb_bnm_bmv_mirror_and_unconditional_sync() {
        let mut b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        power(&mut b);
        // $8000-$8003 write PRGB[0..3]; Sync with BNM=0 emits one setprg32.
        for (i, addr) in [0x8000u32, 0x8001, 0x8002, 0x8003].iter().enumerate() {
            let got = write(&mut b, *addr, (i as u8) + 0x11);
            assert_eq!(b.prgb(i), (i as u8) + 0x11);
            assert_eq!(got, vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 0)]);
        }
        // $8004 is outside the exact address switch: no register change, Sync runs.
        let got = write(&mut b, 0x8004, 0x55);
        assert_eq!(got, vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 0)]);
        assert_eq!(b.prgb(0), 0x11);

        // $D003 sets BMV, then Sync with BNM=0 maps bank_value & 7.
        let got = write(&mut b, 0xD003, 0x45);
        assert_eq!(b.bmv(), 0x45);
        assert_eq!(got, vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 0x45 & 7)]);

        // $D000 sets BNM = 3 -> case 3 (prgb[0] as the 8 KiB bank).
        let got = write(&mut b, 0xD000, 0x03);
        assert_eq!(b.bnm(), 3);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x12),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0x13),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0x14),
            ]
        );

        // $D001 emits SetMirror(V & 3) BEFORE Sync; $D002 emits no mirror.
        let got = write(&mut b, 0xD001, 0xFF);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 3, 0));
        assert_eq!(&got[1..], &[
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0x12),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0x13),
            (OpKind::SetPrg8 as u8, 0, 0xE000, 0x14),
        ]);
        let got = write(&mut b, 0xD001, 0x01);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        let got = write(&mut b, 0xD002, 0x99);
        assert!(
            got.iter().all(|o| o.0 != OpKind::SetMirror as u8),
            "$D002 must not emit a mirror op"
        );
        assert_eq!(b.bnm(), 3, "$D002 leaves BNM untouched");
    }

    #[test]
    fn sync_609_all_eight_bank_modes_include_both_fallthroughs() {
        // PRGB = [0x11, 0x22, 0x33, 0x44], BMV = 0x05.
        let mut b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x11);
        write(&mut b, 0x8001, 0x22);
        write(&mut b, 0x8002, 0x33);
        write(&mut b, 0x8003, 0x44);
        write(&mut b, 0xD003, 0x05);
        let bv = 5u32;
        let p1 = 0x22u32;
        let p3 = 0x44u32;

        // BNM=0: setprg32(8000, 5).
        let m0 = vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 5)];
        write(&mut b, 0xD000, 0);
        assert_eq!(resync(&b), m0);

        // BNM=1: setprg16(8000, ((8+5)>>1)+0x22 = 6+0x22 = 0x28),
        //        setprg16(C000, (8+5)>>1 = 6),
        //        fallthrough to case 4: setprg32(8000, 13).
        let m1 = vec![
            (OpKind::SetPrg16 as u8, 0, 0x8000, ((8 + bv) >> 1) + p1),
            (OpKind::SetPrg16 as u8, 0, 0xC000, (bv & 7) >> 1),
            (OpKind::SetPrg32 as u8, 0, 0x8000, 8 + bv),
        ];
        write(&mut b, 0xD000, 1);
        assert_eq!(resync(&b), m1);

        // BNM=2: setprg8(8000, 0x11>>2=4), setprg8(A000, 0x22),
        //        setprg8(C000, 0x33), setprg8(E000, ~0).
        let m2 = vec![
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11 >> 2),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33),
            (OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
        ];
        write(&mut b, 0xD000, 2);
        assert_eq!(resync(&b), m2);

        // BNM=3: setprg8 with PRGB[0..3] unmasked.
        let m3 = vec![
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33),
            (OpKind::SetPrg8 as u8, 0, 0xE000, 0x44),
        ];
        write(&mut b, 0xD000, 3);
        assert_eq!(resync(&b), m3);

        // BNM=4: setprg32(8000, 8+5=13).
        let m4 = vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 8 + bv)];
        write(&mut b, 0xD000, 4);
        assert_eq!(resync(&b), m4);

        // BNM=5: setprg16(8000, 6+0x22), setprg16(C000, 6+0x44),
        //        fallthrough to case 2's four setprg8.
        let m5 = vec![
            (OpKind::SetPrg16 as u8, 0, 0x8000, ((8 + bv) >> 1) + p1),
            (OpKind::SetPrg16 as u8, 0, 0xC000, ((8 + bv) >> 1) + p3),
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11 >> 2),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33),
            (OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
        ];
        write(&mut b, 0xD000, 5);
        assert_eq!(resync(&b), m5);

        // BNM=6 and 7 have no case: empty Sync (and the write still clears any
        // previously emitted ops).
        for m in [6u8, 7u8, 0xFE] {
            let got = write(&mut b, 0xD000, m);
            assert!(got.is_empty(), "mode {m:#04x} must emit no ops");
            assert!(resync(&b).is_empty());
        }
    }

    #[test]
    fn resync_609_reapplies_sync_from_the_live_cells() {
        let mut b = F19::new(spec(BOARD_UNIF_13IN1)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x11);
        write(&mut b, 0xD000, 3);
        write(&mut b, 0xD003, 0x05);
        // resync replays case 3 from the current cells without changing them.
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0),
            ]
        );
        assert_eq!(b.bnm(), 3);
        assert_eq!(b.bmv(), 0x05);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        for board in [BOARD_M181, BOARD_M185, BOARD_UNIF_13IN1] {
            let mut s = spec(board);
            s.mirror = 1;
            s.wram_size_hdr = 128;
            s.bat_wram_hdr = 8192;
            let b = F19::new(s).unwrap();
            let mut dst = [0xAAu8; STATE_LEN];
            let n = b.snapshot_into(&mut dst).unwrap();
            assert_eq!(n, STATE_LEN);
            assert_eq!(&dst[0..4], &s.mapper_number.to_le_bytes());
            assert_eq!(&dst[4..8], &1u32.to_le_bytes());
            assert_eq!(&dst[8..12], &128u32.to_le_bytes());
            assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

            let mut short = [0xAAu8; 8];
            assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
            assert_eq!(short, [0xAAu8; 8]);
        }
    }
}
