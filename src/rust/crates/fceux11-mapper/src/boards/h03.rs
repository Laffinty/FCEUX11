//! Mapper family H03 (origH03; current generator family F08, no hooks) on the
//! Rust backend (P3 batch 3 worker B).
//!
//! Legacy sources: `src/boards/15.cpp` (iNES 15) and `src/boards/edu2000.cpp`
//! (UNIF EDU2000, board code 632).
//!
//! * iNES 15: cells `WRAM` (8192), `AREG` (2, uint16 LE latchea), `DREG` (1,
//!   latched) in legacy StateRegs order.  Init registers
//!   `SetupCartPRGMapping(0x10, WRAM, 8192, 1)` (begin(), op 22).  Power sets
//!   latchea = 0x8000 / latched = 0, maps the WRAM chip at $6000, installs the
//!   four windows, registers the cheat RAM range (8 pages) and Sync()s.
//!   Every write stores latchea = A / latched = V, re-applies the CHR mapping
//!   of chip 0 with writable = 0 only in mode 3 (op 15), then Sync():
//!   mirror = ((latched >> 6) & 1) ^ 1, then per mode (latchea & 3):
//!     0: setprg8($8000+i*$2000, ((latched & 0x3F) << 1) + i)
//!     2: setprg8($8000+i*$2000, ((latched & 0x3F) << 1) + (latched >> 7))
//!     1/3: b = latched & 0x3F, b |= 7 for i >= 2 when !(latchea & 2);
//!          setprg8($8000+i*$2000, (i & 1) + (b << 1))
//!     and setchr8(0) for every mode.
//!   Reset restores latchea = 0x8000 / latched = 0 and Sync()s; StateRestore =
//!   Sync().
//! * UNIF EDU2000 (board 632): cells `WRAM` (32768), `REG` (1); same
//!   Init-phase chip mapping (begin(), op 22) with the 32 KiB size.  Power
//!   sets the mirror to MI_0 (2), installs the $6000-$FFFF CartBR / CartBW
//!   windows and the $8000-$FFFF register write (which overwrites the $8000+
//!   CartBW half), registers the cheat RAM range (32 pages), clears reg and
//!   Sync()s: setchr8(0), setprg8r(0x10, $6000, (reg & 0xC0) >> 6),
//!   setprg32($8000, reg & 0x1F).  Sync never touches the mirror.
//!   No Reset; StateRestore = Sync().
//!
//! Handler ids (bridge-local `constexpr uint32_t`, same names here):
//!   234 P3F_M15_WRITE   235 P3F_EDU2000_WRITE

use crate::core::{MapperError, MapperSpec};
use crate::plan::{mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};
use crate::state_cells::StateCells;

/// iNES board 15.
pub const BOARD_M15: u32 = 15;
/// UNIF-only board code for EDU2000 (P3 batch 3 worker B sentinel).
pub const BOARD_UNIF_EDU2000: u32 = 632;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE / allocation sizes.
pub const WRAM_LEN_M15: usize = 8192;
pub const WRAM_LEN_EDU2000: usize = 32768;

/// PRG chip the WRAM is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// MirrorMode values (cart_class.h).
const MI_0: u32 = 2;

/// Bridge-local handler ids (must equal the `constexpr uint32_t` values in
/// src/mapper_p3f_rust.cpp; the cross-language lock test pins the pairs).
pub const P3F_M15_WRITE: u8 = 234;
pub const P3F_EDU2000_WRITE: u8 = 235;

/// Whether the ABI spec's board belongs to the H03 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M15 | BOARD_UNIF_EDU2000)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer comes from a StateCells buffer owned by the same
    // H03 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe {
        *p = v;
    }
}

#[inline]
fn rd_u16(p: *mut u8) -> u16 {
    let b = unsafe { core::slice::from_raw_parts(p, 2) };
    u16::from_le_bytes([b[0], b[1]])
}

#[inline]
fn wr_u16(p: *mut u8, v: u16) {
    let b = v.to_le_bytes();
    unsafe {
        *p = b[0];
        *p.add(1) = b[1];
    }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family H03 state machine (iNES 15 + UNIF EDU2000).
pub struct H03 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    wram: *mut u8,
    areg: *mut u8,
    dreg: *mut u8,
    reg: *mut u8,
}

impl H03 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        if board == BOARD_M15 {
            // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then StateRegs
            // -> AREG(2), DREG(1).
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_M15)?;
            let areg = add_cell(&mut cells, b"AREG\0", 2)?;
            let dreg = add_cell(&mut cells, b"DREG\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                areg,
                dreg,
                reg: core::ptr::null_mut(),
            })
        } else {
            // Legacy order: AddExState(WRAM, 32768, 0, "WRAM") then StateRegs
            // -> REG(1).
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_EDU2000)?;
            let reg = add_cell(&mut cells, b"REG\0", 1)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                areg: core::ptr::null_mut(),
                dreg: core::ptr::null_mut(),
                reg,
            })
        }
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    pub fn wram_len(&self) -> usize {
        if self.board == BOARD_M15 {
            WRAM_LEN_M15
        } else {
            WRAM_LEN_EDU2000
        }
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn latchea(&self) -> u16 {
        rd_u16(self.areg)
    }

    fn set_latchea(&self, v: u16) {
        wr_u16(self.areg, v);
    }

    fn latched(&self) -> u8 {
        rd(self.dreg)
    }

    fn set_latched(&self, v: u8) {
        wr(self.dreg, v);
    }

    fn reg(&self) -> u8 {
        rd(self.reg)
    }

    fn set_reg(&self, v: u8) {
        wr(self.reg, v);
    }

    /// Legacy 15.cpp Sync().
    fn sync_m15(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let latchea = self.latchea();
        let latched = self.latched();
        emit(
            plan,
            OpKind::SetMirror,
            0,
            (((latched >> 6) & 1) ^ 1) as u32,
            0,
        )?;
        match latchea & 3 {
            0 => {
                for i in 0..4u32 {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x8000 + (i << 13),
                        (((latched & 0x3F) as u32) << 1) + i,
                    )?;
                }
            }
            2 => {
                for i in 0..4u32 {
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x8000 + (i << 13),
                        (((latched & 0x3F) as u32) << 1) + ((latched >> 7) as u32),
                    )?;
                }
            }
            _ => {
                for i in 0..4u32 {
                    let mut b = (latched & 0x3F) as u32;
                    if i >= 2 && (latchea & 2) == 0 {
                        b |= 0x07;
                    }
                    emit(
                        plan,
                        OpKind::SetPrg8,
                        0,
                        0x8000 + (i << 13),
                        (i & 1) + (b << 1),
                    )?;
                }
            }
        }
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    /// Legacy edu2000.cpp Sync().
    fn sync_edu(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let reg = self.reg();
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(
            plan,
            OpKind::SetPrg8r,
            CHIP_WRAM,
            0x6000,
            ((reg & 0xC0) >> 6) as u32,
        )?;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (reg & 0x1F) as u32)?;
        Ok(())
    }

    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.board == BOARD_M15 {
            self.sync_m15(plan)
        } else {
            self.sync_edu(plan)
        }
    }

    /// Legacy Init phase: both boards call
    /// SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1).
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_prg_mapping(
            CHIP_WRAM,
            mem_cell(0),
            self.wram_len() as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy M15Power / UNLEDU2000Power.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M15 {
            self.set_latchea(0x8000);
            self.set_latched(0);
            emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallWrite, P3F_M15_WRITE, 0x8000, 0xFFFF)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            plan.push(PlanOp::cheat_ram(
                mem_cell(0),
                0,
                (WRAM_LEN_M15 >> 10) as u32,
                0x6000,
            ))?;
            return self.sync_m15(plan);
        }
        emit(plan, OpKind::SetMirror, 0, MI_0, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, P3F_EDU2000_WRITE, 0x8000, 0xFFFF)?;
        plan.push(PlanOp::cheat_ram(
            mem_cell(0),
            0,
            (WRAM_LEN_EDU2000 >> 10) as u32,
            0x6000,
        ))?;
        self.set_reg(0);
        self.sync_edu(plan)
    }

    /// Write handlers forwarded through the ABI: 15 = M15Write, 632 =
    /// UNLEDU2000HiWrite.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_UNIF_EDU2000 {
            self.set_reg(val);
            return self.sync_edu(plan);
        }
        self.set_latchea(addr as u16);
        self.set_latched(val);
        // Legacy: CHR writes are protected only in mode 3 (latchea & 3 == 3).
        let writable: u32 = if (self.latchea() & 3) == 3 { 0 } else { 1 };
        emit(plan, OpKind::SetChrMappingWritable, 0, 0x2000, writable)?;
        self.sync_m15(plan)
    }

    /// Legacy M15Reset (UNIF EDU2000 has no Reset: the bridge does not install
    /// one for board 632).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board != BOARD_M15 {
            return Ok(());
        }
        self.set_latchea(0x8000);
        self.set_latched(0);
        self.sync_m15(plan)
    }

    /// Legacy StateRestore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync(plan)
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
    use crate::plan::{mem_cell, OpKind, Plan};
    use crate::state::encode_snapshot;

    fn spec(board: u32, mapper_number: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number,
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

    fn m15() -> H03 {
        H03::new(spec(BOARD_M15, 15)).unwrap()
    }

    fn edu() -> H03 {
        H03::new(spec(BOARD_UNIF_EDU2000, 0)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn power(b: &mut H03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H03, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn begin(b: &H03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H03) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_15_and_632() {
        assert!(owns_board(15));
        assert!(owns_board(632));
        for board in [0u32, 14, 16, 35, 631, 633] {
            assert!(!owns_board(board), "board {board} must not be owned by H03");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(H03::new(spec(14, 14)).err(), Some(MapperError::BadSpec));
        assert_eq!(H03::new(spec(631, 0)).err(), Some(MapperError::BadSpec));
        assert_eq!(H03::new(spec(0, 0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b = m15();
        assert_eq!(b.cells.len(), 3);
        assert_eq!(b.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(8192));
        assert_eq!(b.cells.tag_at(1), Some(&b"AREG\0"[..]));
        assert_eq!(b.cells.len_at(1), Some(2));
        assert_eq!(b.cells.tag_at(2), Some(&b"DREG\0"[..]));
        assert_eq!(b.cells.len_at(2), Some(1));

        let e = edu();
        assert_eq!(e.cells.len(), 2);
        assert_eq!(e.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(e.cells.len_at(0), Some(32768));
        assert_eq!(e.cells.tag_at(1), Some(&b"REG\0"[..]));
        assert_eq!(e.cells.len_at(1), Some(1));
        assert_eq!(e.wram_len(), 32768);
    }

    #[test]
    fn begin_maps_the_wram_chip_on_both_boards() {
        assert_eq!(
            begin(&m15()),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                8192 | 0x8000_0000
            )]
        );
        assert_eq!(
            begin(&edu()),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                32768 | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_15_resets_the_latch_and_emits_the_legacy_sequence() {
        let mut b = m15();
        write(&mut b, 0x8003, 0x2A); // mode 3
        assert_eq!((b.latchea(), b.latched()), (0x8003, 0x2A));
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, P3F_M15_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 1),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 2),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 3),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        assert_eq!((b.latchea(), b.latched()), (0x8000, 0));
        assert!(
            !power(&mut b).iter().any(|op| op.0 == OpKind::SetChrMappingWritable as u8),
            "Power does not touch the CHR write protection"
        );
    }

    #[test]
    fn write_15_modes_and_chr_protection() {
        let mut b = m15();
        power(&mut b);
        // Mode 0 (latchea & 3 == 0): 4 PRG8 pages + mirror 1 for 0x15.
        let got = write(&mut b, 0x8000, 0x15);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChrMappingWritable as u8, 0, 0x2000, 1),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, (0x15 << 1) + 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, (0x15 << 1) + 1),
                (OpKind::SetPrg8 as u8, 0, 0xC000, (0x15 << 1) + 2),
                (OpKind::SetPrg8 as u8, 0, 0xE000, (0x15 << 1) + 3),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Mode 1 (latchea & 3 == 1): i>=2 gets b |= 7 only when latchea & 2.
        let got = write(&mut b, 0x8001, 0x2A);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChrMappingWritable as u8, 0, 0x2000, 1),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, (0x2A << 1) + 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, (0x2A << 1) + 1),
                (OpKind::SetPrg8 as u8, 0, 0xC000, ((0x2A | 7) << 1) + 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, ((0x2A | 7) << 1) + 1),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Mode 3: the second half keeps b (latchea & 2 set) and CHR writes get
        // protected (writable = 0).
        let got = write(&mut b, 0x8003, 0x2A);
        assert_eq!(got[0], (OpKind::SetChrMappingWritable as u8, 0, 0x2000, 0));
        assert_eq!(
            got[4],
            (OpKind::SetPrg8 as u8, 0, 0xC000, (0x2A << 1) + 0)
        );
        assert_eq!(
            got[5],
            (OpKind::SetPrg8 as u8, 0, 0xE000, (0x2A << 1) + 1)
        );
        // Mode 2: page = ((latched & 0x3F) << 1) + (latched >> 7) for all four,
        // and mirror = ((latched >> 6) & 1) ^ 1: 0xAA -> bit 7 = 1, bit 6 = 0
        // -> mirror 1.
        let got = write(&mut b, 0x8002, 0xAA);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChrMappingWritable as u8, 0, 0x2000, 1),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, (0x2A << 1) + 1),
                (OpKind::SetPrg8 as u8, 0, 0xA000, (0x2A << 1) + 1),
                (OpKind::SetPrg8 as u8, 0, 0xC000, (0x2A << 1) + 1),
                (OpKind::SetPrg8 as u8, 0, 0xE000, (0x2A << 1) + 1),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Mirror bit: 0x40 -> bit 6 = 1 -> mirror 0.
        let got = write(&mut b, 0x8000, 0x40);
        assert_eq!(got[1], (OpKind::SetMirror as u8, 0, 0, 0));
        // latchea is stored as the full 16-bit address, low two bits pick mode.
        write(&mut b, 0xFFFF, 0xBF);
        assert_eq!((b.latchea(), b.latched()), (0xFFFF, 0xBF));
        let got = write(&mut b, 0x8003, 0xBF);
        assert_eq!(got[0], (OpKind::SetChrMappingWritable as u8, 0, 0x2000, 0));
    }

    #[test]
    fn reset_15_restores_the_power_latch_and_syncs() {
        let mut b = m15();
        power(&mut b);
        write(&mut b, 0x8003, 0x2A);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(got.len(), 6, "Reset 15 = Sync only (no CHR mapping op)");
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0));
        assert_eq!(got[5], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!((b.latchea(), b.latched()), (0x8000, 0));
    }

    #[test]
    fn power_edu_sets_mi_0_and_the_four_windows() {
        let mut e = edu();
        write(&mut e, 0x8000, 0x05);
        assert_eq!(e.reg(), 0x05);
        assert_eq!(
            power(&mut e),
            vec![
                (OpKind::SetMirror as u8, 0, 2, 0), // literal: Mode0 = 2 (cart_class.h)
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, P3F_EDU2000_WRITE, 0x8000, 0xFFFF),
                (OpKind::CheatRam as u8, mem_cell(0), 32, 0x6000),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
            ]
        );
        assert_eq!(e.reg(), 0, "Power clears reg");
    }

    #[test]
    fn write_edu_stores_reg_and_syncs_without_mirror() {
        let mut e = edu();
        power(&mut e);
        let got = write(&mut e, 0xC5FF, 0xC5);
        assert_eq!(e.reg(), 0xC5);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 3),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x05),
            ]
        );
        let got = write(&mut e, 0x8000, 0x14);
        assert_eq!(e.reg(), 0x14);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x14),
            ]
        );
        assert!(
            !got.iter().any(|op| op.0 == OpKind::SetMirror as u8),
            "EDU2000 Sync never touches the mirror"
        );
    }

    #[test]
    fn resync_replays_sync_on_both_boards() {
        let mut b = m15();
        power(&mut b);
        write(&mut b, 0x8000, 0x2A);
        let got = resync(&b);
        assert_eq!(got.len(), 6);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x54));

        let mut e = edu();
        power(&mut e);
        write(&mut e, 0x8000, 0x54);
        assert_eq!(
            resync(&e),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 1),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x14),
            ]
        );
    }

    #[test]
    fn reset_is_empty_on_edu2000() {
        let mut e = edu();
        power(&mut e);
        let mut plan = Plan::new();
        e.reset_into(&mut plan).unwrap();
        assert!(ops(&plan).is_empty());
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut b = m15();
        let mut snap = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), STATE_LEN);
        let mut want = [0u8; STATE_LEN];
        encode_snapshot(15, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        assert_eq!(b.state_len(), STATE_LEN);

        let mut plan = Plan::new();
        MapperBoard::power(&mut b, &mut plan).unwrap();
        assert!(!ops(&plan).is_empty());
        assert!(MapperBoard::cells_mut(&mut b).is_some());
        assert_eq!(b.wram_len(), WRAM_LEN_M15);
    }

    /// Cross-language lock: the bridge's local `constexpr uint32_t` values
    /// must have the exact same names and values as this module's constants.
    #[test]
    fn bridge_handler_ids_match_this_module() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../mapper_p3f_rust.cpp"
        ))
        .expect("src/mapper_p3f_rust.cpp must be readable")
        .replace("\r\n", "\n");
        let expect = [
            ("P3F_M15_WRITE", P3F_M15_WRITE as u32),
            ("P3F_EDU2000_WRITE", P3F_EDU2000_WRITE as u32),
        ];
        for (name, value) in expect {
            let needle = format!("constexpr uint32_t {name} = {value};");
            assert!(
                src.contains(&needle),
                "mapper_p3f_rust.cpp must declare `{needle}`"
            );
        }
        assert_ne!(P3F_M15_WRITE, P3F_EDU2000_WRITE);
        for id in [P3F_M15_WRITE, P3F_EDU2000_WRITE] {
            assert!(id != 0 && id <= 255);
        }
    }
}
