//! Mapper family H02 (origH02; current generator family F07, HBlank) on the
//! Rust backend (P3 batch 3 worker B).
//!
//! Legacy sources: `src/boards/sc-127.cpp` (iNES 35) and
//! `src/boards/famicombox.cpp` (UNIF SSS-NROM-256, board code 631).
//!
//! * iNES 35 (SC-127): cells `WRAM` (8192), `REGS` (8), `CHRS` (8), `IRQc`
//!   (2, uint16 LE), `IRQa` (2, uint16 LE) in legacy StateRegs order.  Init
//!   registers `SetupCartPRGMapping(0x10, WRAM, 8192, 1)` (begin(), op 22).
//!   Power clears IRQc/IRQa, Sync(), installs the five windows and the cheat
//!   RAM range (8 pages at $6000).  Every write handler stores its register
//!   and calls Sync(); $C002 ends the FCEU_IQEXT line and disarms, $C003 arms,
//!   $C005 loads the 16-bit count.  HBlank counts the 16-bit counter down and
//!   asserts FCEU_IQEXT when it reaches zero (once).  Reset only clears
//!   IRQc/IRQa (no Sync); StateRestore = Sync().
//! * UNIF SSS-NROM-256 (board 631): cells `WRAM` (16384), `REGS` (8); same
//!   Init-phase chip mapping (begin(), op 22).  Power initialises
//!   regs[0..=6] = 0, regs[7] = 0xff, Sync(), installs the seven windows (the
//!   $5000-$5FFF write handler is a no-op and never forwards to CartBW) and
//!   the cheat RAM range (16 pages at $6000).  Sync() maps the low 2 KiB WRAM
//!   pages with setprg2r(0x10, $0800/$1000/$1800, 0/1/2), the WRAM at $6000,
//!   PRG16(0) at $8000, PRG16(~0) at $C000 and setchr8(0) (no mirror).
//!   Reset clears regs[1..=6] without Sync; the HBlank hook is installed
//!   (legacy GameHBIRQHook = SSSNROMIRQHook) but its body is empty.
//!   Legacy Power replays FCEU_MemoryRand on the WRAM buffer; the bridge
//!   replays it in the Power thunk (see mapper_p3f_rust.cpp).
//! * resync (GameStateRestore): Sync() on both boards.
//! * the self-test read handler (631, id 241) lives in the C++ bridge: it
//!   writes 0xff into the Rust-owned REGS[0] cell and returns the constant
//!   dip bytes, exactly like legacy SSSNROMRead.
//!
//! Handler ids (bridge-local `constexpr uint32_t`, same names here):
//!   232 P3F_SC127_WRITE      233 P3F_SSSNROM_WRITE
//!   240 P3F_SC127_PROT_READ  241 P3F_SSSNROM_READ

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};
use crate::state_cells::StateCells;

/// iNES board 35.
pub const BOARD_M35: u32 = 35;
/// UNIF-only board code for SSS-NROM-256 (P3 batch 3 worker B sentinel).
pub const BOARD_UNIF_SSSNROM: u32 = 631;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE on both boards.
pub const WRAM_LEN_M35: usize = 8192;
pub const WRAM_LEN_SSSNROM: usize = 16384;

/// PRG chip the WRAM is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// FCEU_IQEXT (cart-ext IRQ line).
const IRQ_EXT: u8 = 1;

/// Bridge-local handler ids (must equal the `constexpr uint32_t` values in
/// src/mapper_p3f_rust.cpp; the cross-language lock test pins the pairs).
pub const P3F_SC127_WRITE: u8 = 232;
pub const P3F_SSSNROM_WRITE: u8 = 233;
pub const P3F_SC127_PROT_READ: u8 = 240;
pub const P3F_SSSNROM_READ: u8 = 241;

/// Whether the ABI spec's board belongs to the H02 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M35 | BOARD_UNIF_SSSNROM)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer comes from a StateCells buffer owned by the same
    // H02 and stays valid for the context lifetime.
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
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay inside the cell they own.
    unsafe { p.add(i) }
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

/// Mapper family H02 state machine (iNES 35 + UNIF SSS-NROM-256).
pub struct H02 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    wram: *mut u8,
    regs: *mut u8,
    chrs: *mut u8,
    irqc: *mut u8,
    irqa: *mut u8,
}

impl H02 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        if board == BOARD_M35 {
            // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then StateRegs
            // -> REGS(8), CHRS(8), IRQc(2), IRQa(2).
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_M35)?;
            let regs = add_cell(&mut cells, b"REGS\0", 8)?;
            let chrs = add_cell(&mut cells, b"CHRS\0", 8)?;
            let irqc = add_cell(&mut cells, b"IRQc\0", 2)?;
            let irqa = add_cell(&mut cells, b"IRQa\0", 2)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                regs,
                chrs,
                irqc,
                irqa,
            })
        } else {
            // Legacy order: AddExState(WRAM, 16384, 0, "WRAM") then StateRegs
            // -> REGS(8).
            let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_SSSNROM)?;
            let regs = add_cell(&mut cells, b"REGS\0", 8)?;
            Ok(Self {
                spec,
                board,
                cells,
                wram,
                regs,
                chrs: core::ptr::null_mut(),
                irqc: core::ptr::null_mut(),
                irqa: core::ptr::null_mut(),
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
        if self.board == BOARD_M35 {
            WRAM_LEN_M35
        } else {
            WRAM_LEN_SSSNROM
        }
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn reg(&self, i: usize) -> u8 {
        rd(off(self.regs, i & 7))
    }

    fn set_reg(&self, i: usize, v: u8) {
        wr(off(self.regs, i & 7), v);
    }

    fn chr(&self, i: usize) -> u8 {
        rd(off(self.chrs, i & 7))
    }

    fn set_chr(&self, i: usize, v: u8) {
        wr(off(self.chrs, i & 7), v);
    }

    fn irqc(&self) -> u16 {
        rd_u16(self.irqc)
    }

    fn set_irqc(&self, v: u16) {
        wr_u16(self.irqc, v);
    }

    fn irqa(&self) -> u16 {
        rd_u16(self.irqa)
    }

    fn set_irqa(&self, v: u16) {
        wr_u16(self.irqa, v);
    }

    /// Legacy sc-127.cpp Sync().
    fn sync_m35(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.reg(0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.reg(1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, self.reg(2) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        for i in 0..8usize {
            emit(plan, OpKind::SetChr1, 0, (i as u32) << 10, self.chr(i) as u32)?;
        }
        emit(plan, OpKind::SetMirror, 0, (self.reg(3) ^ 1) as u32, 0)?;
        Ok(())
    }

    /// Legacy famicombox.cpp Sync().
    fn sync_sss(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg2r, CHIP_WRAM, 0x0800, 0)?;
        emit(plan, OpKind::SetPrg2r, CHIP_WRAM, 0x1000, 1)?;
        emit(plan, OpKind::SetPrg2r, CHIP_WRAM, 0x1800, 2)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 1)?;
        emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.board == BOARD_M35 {
            self.sync_m35(plan)
        } else {
            self.sync_sss(plan)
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

    /// Legacy UNLSC127Power / SSSNROMPower.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M35 {
            self.set_irqc(0);
            self.set_irqa(0);
            self.sync_m35(plan)?;
            emit(plan, OpKind::InstallRead, P3F_SC127_PROT_READ, 0x5800, 0x5800)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            emit(plan, OpKind::InstallWrite, P3F_SC127_WRITE, 0x8000, 0xFFFF)?;
            plan.push(PlanOp::cheat_ram(
                mem_cell(0),
                0,
                (WRAM_LEN_M35 >> 10) as u32,
                0x6000,
            ))?;
            return Ok(());
        }
        for i in 0..7usize {
            self.set_reg(i, 0);
        }
        self.set_reg(7, 0xFF);
        self.sync_sss(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x0800, 0x1FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x0800, 0x1FFF)?;
        emit(plan, OpKind::InstallRead, P3F_SSSNROM_READ, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallWrite, P3F_SSSNROM_WRITE, 0x5000, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        plan.push(PlanOp::cheat_ram(
            mem_cell(0),
            0,
            (WRAM_LEN_SSSNROM >> 10) as u32,
            0x6000,
        ))?;
        Ok(())
    }

    /// Write handlers forwarded through the ABI: 35 = UNLSC127Write,
    /// 631 = SSSNROMWrite (empty).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if self.board != BOARD_M35 {
            return Ok(());
        }
        match addr {
            0x8000 => self.set_reg(0, val),
            0x8001 => self.set_reg(1, val),
            0x8002 => self.set_reg(2, val),
            0x9000 => self.set_chr(0, val),
            0x9001 => self.set_chr(1, val),
            0x9002 => self.set_chr(2, val),
            0x9003 => self.set_chr(3, val),
            0x9004 => self.set_chr(4, val),
            0x9005 => self.set_chr(5, val),
            0x9006 => self.set_chr(6, val),
            0x9007 => self.set_chr(7, val),
            0xC002 => {
                self.set_irqa(0);
                emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
            }
            0xC005 => self.set_irqc(val as u16),
            0xC003 => self.set_irqa(1),
            0xD001 => self.set_reg(3, val),
            _ => {}
        }
        self.sync_m35(plan)?;
        Ok(())
    }

    /// Legacy UNLSC127Reset / SSSNROMReset (no Sync on either board).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.board == BOARD_M35 {
            self.set_irqc(0);
            self.set_irqa(0);
        } else {
            for i in 1..7usize {
                self.set_reg(i, 0);
            }
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync(plan)
    }

    /// HBlank hook.  sc-127: UNLSC127IRQ counts the 16-bit counter down and
    /// asserts FCEU_IQEXT when it reaches zero.  SSS-NROM-256: empty hook.
    pub fn event_into(
        &mut self,
        kind: u32,
        _a: u32,
        _b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if kind != EVENT_HBLANK || self.board != BOARD_M35 {
            return Ok(());
        }
        if self.irqa() != 0 {
            let c = self.irqc();
            if c > 0 {
                self.set_irqc(c - 1);
            }
            if self.irqc() == 0 {
                emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                self.set_irqa(0);
            }
        }
        Ok(())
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
    use crate::events::EVENT_HBLANK;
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

    fn s35() -> H02 {
        H02::new(spec(BOARD_M35, 35)).unwrap()
    }

    fn sss() -> H02 {
        H02::new(spec(BOARD_UNIF_SSSNROM, 0)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn power(b: &mut H02) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H02, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn begin(b: &H02) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H02) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn hb(b: &mut H02) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.event_into(EVENT_HBLANK, 0, 0, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_35_and_631() {
        assert!(owns_board(35));
        assert!(owns_board(631));
        for board in [0u32, 15, 34, 36, 630, 632] {
            assert!(!owns_board(board), "board {board} must not be owned by H02");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(H02::new(spec(34, 34)).err(), Some(MapperError::BadSpec));
        assert_eq!(H02::new(spec(632, 0)).err(), Some(MapperError::BadSpec));
        assert_eq!(H02::new(spec(0, 0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b = s35();
        assert_eq!(b.cells.len(), 5);
        let want: [(&[u8], u32); 5] = [
            (b"WRAM\0", 8192),
            (b"REGS\0", 8),
            (b"CHRS\0", 8),
            (b"IRQc\0", 2),
            (b"IRQa\0", 2),
        ];
        for (i, (tag, len)) in want.iter().enumerate() {
            assert_eq!(b.cells.tag_at(i), Some(*tag), "35 cell {i} tag");
            assert_eq!(b.cells.len_at(i), Some(*len), "35 cell {i} len");
        }

        let k = sss();
        assert_eq!(k.cells.len(), 2);
        assert_eq!(k.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(k.cells.len_at(0), Some(16384));
        assert_eq!(k.cells.tag_at(1), Some(&b"REGS\0"[..]));
        assert_eq!(k.cells.len_at(1), Some(8));
        assert!(!k.wram_ptr().is_null());
    }

    #[test]
    fn begin_maps_the_wram_chip_on_both_boards() {
        assert_eq!(
            begin(&s35()),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                8192 | 0x8000_0000
            )]
        );
        assert_eq!(
            begin(&sss()),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                16384 | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_35_emits_sync_plus_five_windows_and_cheat_ram() {
        let mut b = s35();
        write(&mut b, 0x8000, 0x11);
        write(&mut b, 0x8001, 0x22);
        write(&mut b, 0x8002, 0x33);
        assert_eq!((b.reg(0), b.reg(1), b.reg(2)), (0x11, 0x22, 0x33));
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33),
                (OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
                (OpKind::SetChr1 as u8, 0, 0x0000, 0),
                (OpKind::SetChr1 as u8, 0, 0x0400, 0),
                (OpKind::SetChr1 as u8, 0, 0x0800, 0),
                (OpKind::SetChr1 as u8, 0, 0x0C00, 0),
                (OpKind::SetChr1 as u8, 0, 0x1000, 0),
                (OpKind::SetChr1 as u8, 0, 0x1400, 0),
                (OpKind::SetChr1 as u8, 0, 0x1800, 0),
                (OpKind::SetChr1 as u8, 0, 0x1C00, 0),
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::InstallRead as u8, P3F_SC127_PROT_READ, 0x5800, 0x5800),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, P3F_SC127_WRITE, 0x8000, 0xFFFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
            ]
        );
        // Power zeroes the IRQ cells (the registers survive: legacy Power does
        // not clear them).
        assert_eq!((b.irqc(), b.irqa()), (0, 0));
        assert_eq!((b.reg(0), b.reg(1), b.reg(2)), (0x11, 0x22, 0x33));
    }

    #[test]
    fn power_sss_sets_regs_and_installs_the_seven_windows() {
        let mut k = sss();
        write(&mut k, 0x8000, 0x99);
        write(&mut k, 0x7FFF, 0x66);
        assert_eq!(write(&mut k, 0x5000, 0x12), write(&mut k, 0x5FFF, 0x34));
        assert!(write(&mut k, 0x5000, 0x12).is_empty(), "631 write handler is a no-op");
        assert_eq!(
            power(&mut k),
            vec![
                (OpKind::SetPrg2r as u8, CHIP_WRAM, 0x0800, 0),
                (OpKind::SetPrg2r as u8, CHIP_WRAM, 0x1000, 1),
                (OpKind::SetPrg2r as u8, CHIP_WRAM, 0x1800, 2),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 1),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x0800, 0x1FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x0800, 0x1FFF),
                (OpKind::InstallRead as u8, P3F_SSSNROM_READ, 0x5000, 0x5FFF),
                (OpKind::InstallWrite as u8, P3F_SSSNROM_WRITE, 0x5000, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::CheatRam as u8, mem_cell(0), 16, 0x6000),
            ]
        );
        assert_eq!(
            b_regs(&k),
            (0, 0xFF),
            "Power sets regs[0..=6]=0 and regs[7]=0xff"
        );
    }

    fn b_regs(b: &H02) -> (u8, u8) {
        (b.reg(0), b.reg(7))
    }

    #[test]
    fn write_35_registers_chr_irq_and_always_syncs() {
        let mut b = s35();
        power(&mut b);
        // register write 8000 -> reg0 + full sync.
        let got = write(&mut b, 0x8000, 0x2A);
        assert_eq!(b.reg(0), 0x2A);
        assert_eq!(got.len(), 14);
        assert_eq!(
            got[1],
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0x2A),
            "8000 writes reg0"
        );
        // CHR write 9007 -> chr[7] + sync.
        let got = write(&mut b, 0x9007, 0x28);
        assert_eq!(b.chr(7), 0x28);
        assert_eq!(
            got[12],
            (OpKind::SetChr1 as u8, 0, 0x1C00, 0x28),
            "9007 writes chr[7]"
        );
        // mirror register D001 -> reg3 (mirror = reg3 ^ 1) + sync.
        let got = write(&mut b, 0xD001, 0x01);
        assert_eq!(b.reg(3), 1);
        assert_eq!(got[13], (OpKind::SetMirror as u8, 0, 0, 0));
        let got = write(&mut b, 0xD001, 0x00);
        assert_eq!(got[13], (OpKind::SetMirror as u8, 0, 1, 0));
        // Unknown addresses still Sync() (legacy falls out of the switch).
        let got = write(&mut b, 0x9008, 0x77);
        assert_eq!(got.len(), 14);
        let got = write(&mut b, 0xFFFF, 0x55);
        assert_eq!(got.len(), 14);
        // $C002 disarms and ends the IRQ line, then syncs.
        let got = write(&mut b, 0xC002, 0x00);
        assert_eq!((b.irqa(), b.irqc()), (0, 0));
        assert_eq!(got[0], (OpKind::IrqEnd as u8, IRQ_EXT, 0, 0));
        assert_eq!(got.len(), 15);
        // $C005 loads the 16-bit count, $C003 arms.
        write(&mut b, 0xC005, 0xAB);
        assert_eq!(b.irqc(), 0xAB);
        write(&mut b, 0xC003, 0x01);
        assert_eq!(b.irqa(), 1);
    }

    #[test]
    fn hblank_counts_down_and_fires_once() {
        let mut b = s35();
        power(&mut b);
        // Inert while disarmed.
        assert!(hb(&mut b).is_empty());
        // Armed with count 3: two decrements, then IRQ + disarm.
        write(&mut b, 0xC005, 0x03);
        write(&mut b, 0xC003, 0x01);
        assert!(hb(&mut b).is_empty());
        assert_eq!(b.irqc(), 2);
        assert!(hb(&mut b).is_empty());
        assert_eq!(b.irqc(), 1);
        assert_eq!(
            hb(&mut b),
            vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!((b.irqc(), b.irqa()), (0, 0));
        // Fired once: further HBlanks are inert.
        assert!(hb(&mut b).is_empty());
        // Armed with count 0: fires immediately.
        write(&mut b, 0xC003, 0x01);
        assert_eq!(
            hb(&mut b),
            vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.irqa(), 0);
        // Disarm before the counter reaches zero: no IRQ.
        write(&mut b, 0xC005, 0x02);
        write(&mut b, 0xC003, 0x01);
        assert!(hb(&mut b).is_empty());
        assert_eq!(b.irqc(), 1);
        write(&mut b, 0xC002, 0x00);
        assert!(hb(&mut b).is_empty());
        assert_eq!(b.irqc(), 1);
    }

    #[test]
    fn reset_35_only_clears_the_irq_cells_without_sync() {
        let mut b = s35();
        power(&mut b);
        write(&mut b, 0xC005, 0x02);
        write(&mut b, 0xC003, 0x01);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert!(ops(&plan).is_empty(), "35 Reset does not Sync");
        assert_eq!((b.irqc(), b.irqa()), (0, 0));
    }

    #[test]
    fn reset_sss_clears_regs_1_to_6_only() {
        let mut k = sss();
        power(&mut k);
        // regs[0] and regs[7] were set by Power / the read handler.
        k.set_reg(0, 0xFF);
        k.set_reg(1, 0x11);
        k.set_reg(6, 0x66);
        let mut plan = Plan::new();
        k.reset_into(&mut plan).unwrap();
        assert!(ops(&plan).is_empty(), "631 Reset does not Sync");
        assert_eq!((k.reg(0), k.reg(1), k.reg(6), k.reg(7)), (0xFF, 0, 0, 0xFF));
    }

    #[test]
    fn resync_replays_sync_and_rejects_other_events() {
        let mut b = s35();
        power(&mut b);
        write(&mut b, 0x8000, 0x2A);
        write(&mut b, 0x8001, 0x1B);
        let got = resync(&b);
        assert_eq!(got.len(), 14);
        assert_eq!(got[0], (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0));
        assert_eq!(got[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x2A));
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x1B));
        assert_eq!(got[13], (OpKind::SetMirror as u8, 0, 1, 0));

        let k = sss();
        let got = resync(&k);
        assert_eq!(got.len(), 7);
        assert_eq!(got[0], (OpKind::SetPrg2r as u8, CHIP_WRAM, 0x0800, 0));

        // A non-HBlank event on 631 (its hook body is empty) does nothing.
        let mut k2 = sss();
        let mut plan = Plan::new();
        k2.event_into(crate::events::EVENT_PPU_CHR_READ, 0, 0, &mut plan)
            .unwrap();
        assert!(ops(&plan).is_empty());
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut b = s35();
        let mut snap = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), STATE_LEN);
        let mut want = [0u8; STATE_LEN];
        encode_snapshot(35, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        assert_eq!(b.state_len(), STATE_LEN);

        // MapperBoard trait view: cells and power go through the same machine.
        let mut plan = Plan::new();
        MapperBoard::power(&mut b, &mut plan).unwrap();
        assert!(!ops(&plan).is_empty());
        assert!(MapperBoard::cells_mut(&mut b).is_some());
        assert_eq!(b.wram_len(), WRAM_LEN_M35);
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
            ("P3F_SC127_WRITE", P3F_SC127_WRITE as u32),
            ("P3F_SSSNROM_WRITE", P3F_SSSNROM_WRITE as u32),
            ("P3F_SC127_PROT_READ", P3F_SC127_PROT_READ as u32),
            ("P3F_SSSNROM_READ", P3F_SSSNROM_READ as u32),
        ];
        for (name, value) in expect {
            let needle = format!("constexpr uint32_t {name} = {value};");
            assert!(
                src.contains(&needle),
                "mapper_p3f_rust.cpp must declare `{needle}`"
            );
        }
        // Write-table ids and read-table ids are distinct and legal.
        assert_ne!(P3F_SC127_WRITE, P3F_SSSNROM_WRITE);
        assert_ne!(P3F_SC127_PROT_READ, P3F_SSSNROM_READ);
        for id in [
            P3F_SC127_WRITE,
            P3F_SSSNROM_WRITE,
            P3F_SC127_PROT_READ,
            P3F_SSSNROM_READ,
        ] {
            assert!(id != 0 && id != 22 && id <= 255);
        }
    }
}
