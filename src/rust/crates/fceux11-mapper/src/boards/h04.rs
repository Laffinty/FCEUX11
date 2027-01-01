//! Mapper family H04 (origH04; current generator family F26, HBlank) on the
//! Rust backend (P3 batch 3 worker B).
//!
//! Legacy source: `src/boards/164.cpp` (iNES 162 = UNIF FS304, 163, 164).  All
//! three boards share the four cells in legacy StateRegs order: `WRAM`
//! (8192), `STB` (1, laststrobe), `TRG` (1, trigger), `REGS` (8, reg[0..7]).
//! Every Init calls `SetupCartPRGMapping(0x10, WRAM, 8192, 1)` (begin(),
//! op 22), installs Power + Close + GameStateRestore (`WSync`) and has no
//! Reset.
//!
//! * 162 (UNLFS304_Init, board code 162; UNIF `FS304` shares this Init):
//!   Power sets reg[0]=3, reg[1]=0, reg[2]=0, reg[3]=7, installs the
//!   $5000-$5FFF write (Write3), the $6000-$FFFF CartBR read and the
//!   $6000-$7FFF CartBW write, the cheat RAM range (8 pages), then Sync3():
//!   setchr8(0), setprg8r(0x10, $6000, 0), and setprg32($8000, page) where
//!   page depends on (reg[3] & 7):
//!     0/2: (reg[0] & 0x0C) | (reg[1] & 2) | ((reg[2] & 0x0F) << 4)
//!     1/3: (reg[0] & 0x0C) | ((reg[2] & 0x0F) << 4)
//!     4/6: (reg[0] & 0x0E) | ((reg[1] >> 1) & 1) | ((reg[2] & 0x0F) << 4)
//!     5/7: (reg[0] & 0x0F) | ((reg[2] & 0x0F) << 4)
//!   Write3 stores reg[(A >> 8) & 3] = V and Sync3()s.
//! * 163 (Mapper163_Init): Power memsets reg[0..7] to 0, sets laststrobe = 1
//!   (trigger is left untouched), installs the $5000-$5FFF read (ReadLow,
//!   bridge id 242) and write (Write2) windows, the CartBR / CartBW windows and
//!   the cheat RAM range, then Sync() (the shared 164.cpp Sync(): setprg8r,
//!   setprg32((reg[0] << 4) | (reg[1] & 0xF)), setchr8(0)).  Write2:
//!     A == 0x5101: if (laststrobe && !V) trigger ^= 1; laststrobe = V;
//!     A == 0x5100 && V == 6: setprg32($8000, 3) (no Sync, reg untouched);
//!     else A & 0x7300: 0x5200 -> reg[0] = V + Sync; 0x5000 -> reg[1] = V +
//!       Sync + setchr8(0) when !(reg[1] & 0x80) and scanline_ref() < 128
//!       (passed in as the ABI bus_value); 0x5300 -> reg[2] = V (no Sync);
//!       0x5100 -> reg[3] = V + Sync.
//!   The HBlank hook (M163HB): when reg[1] & 0x80, scanline_ref() == 239
//!   selects CHR4 page 0 at $0000/$1000 and scanline_ref() == 127 selects
//!   CHR4 page 1.
//! * 164 (Mapper164_Init): Power memsets reg[0..7] to 0 and sets reg[1] = 0xFF,
//!   installs the $5000-$5FFF write (Write), the CartBR / CartBW windows, the
//!   cheat RAM range, then Sync().  Write: A & 0x7300 == 0x5100 -> reg[0],
//!   0x5000 -> reg[1], 0x5300 -> reg[2] (no Sync), 0x5200 -> reg[3] (first
//!   three except 0x5300 call Sync()).
//! * resync (GameStateRestore): WSync() = Sync3() on 162, Sync() on 163/164.
//!
//! Handler ids (bridge-local `constexpr uint32_t`, same names here):
//!   236 P3F_FS304_WRITE  237 P3F_M163_WRITE  238 P3F_M164_WRITE
//!   242 P3F_M163_READ

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};
use crate::state_cells::StateCells;

/// iNES board 162 (UNLFS304_Init; UNIF FS304 uses the same Init symbol).
pub const BOARD_M162: u32 = 162;
/// iNES board 163.
pub const BOARD_M163: u32 = 163;
/// iNES board 164.
pub const BOARD_M164: u32 = 164;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE on all three boards.
pub const WRAM_LEN: usize = 8192;

/// PRG chip the WRAM is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// Bridge-local handler ids (must equal the `constexpr uint32_t` values in
/// src/mapper_p3f_rust.cpp; the cross-language lock test pins the pairs).
pub const P3F_FS304_WRITE: u8 = 236;
pub const P3F_M163_WRITE: u8 = 237;
pub const P3F_M164_WRITE: u8 = 238;
pub const P3F_M163_READ: u8 = 242;

/// Whether the ABI spec's board belongs to the H04 family.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M162 | BOARD_M163 | BOARD_M164)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer comes from a StateCells buffer owned by the same
    // H04 and stays valid for the context lifetime.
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

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family H04 state machine (iNES 162 / 163 / 164).
pub struct H04 {
    spec: MapperSpec,
    board: u32,
    cells: StateCells,
    wram: *mut u8,
    stb: *mut u8,
    trg: *mut u8,
    regs: *mut u8,
}

impl H04 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let board = spec.board;
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then StateRegs
        // -> STB(1), TRG(1), REGS(8).
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let stb = add_cell(&mut cells, b"STB\0", 1)?;
        let trg = add_cell(&mut cells, b"TRG\0", 1)?;
        let regs = add_cell(&mut cells, b"REGS\0", 8)?;
        Ok(Self {
            spec,
            board,
            cells,
            wram,
            stb,
            trg,
            regs,
        })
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

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn reg(&self, i: usize) -> u8 {
        rd(off(self.regs, i & 7))
    }

    fn set_reg(&self, i: usize, v: u8) {
        wr(off(self.regs, i & 7), v);
    }

    fn laststrobe(&self) -> u8 {
        rd(self.stb)
    }

    fn set_laststrobe(&self, v: u8) {
        wr(self.stb, v);
    }

    fn trigger(&self) -> u8 {
        rd(self.trg)
    }

    fn set_trigger(&self, v: u8) {
        wr(self.trg, v);
    }

    /// Legacy 164.cpp Sync() (shared by 163 and 164).
    fn sync_shared(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        let page = ((self.reg(0) as u32) << 4) | ((self.reg(1) & 0x0F) as u32);
        emit(plan, OpKind::SetPrg32, 0, 0x8000, page)?;
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        Ok(())
    }

    /// Legacy Sync3() (mapper 162 / UNIF FS304).
    fn sync_162(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let r0 = self.reg(0);
        let r1 = self.reg(1);
        let r2 = self.reg(2);
        let r3 = self.reg(3);
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        let page = match r3 & 7 {
            0 | 2 => {
                ((r0 & 0x0C) as u32) | ((r1 & 2) as u32) | (((r2 & 0x0F) as u32) << 4)
            }
            1 | 3 => ((r0 & 0x0C) as u32) | (((r2 & 0x0F) as u32) << 4),
            4 | 6 => {
                ((r0 & 0x0E) as u32)
                    | (((r1 >> 1) & 1) as u32)
                    | (((r2 & 0x0F) as u32) << 4)
            }
            _ => ((r0 & 0x0F) as u32) | (((r2 & 0x0F) as u32) << 4),
        };
        emit(plan, OpKind::SetPrg32, 0, 0x8000, page)?;
        Ok(())
    }

    fn sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.board == BOARD_M162 {
            self.sync_162(plan)
        } else {
            self.sync_shared(plan)
        }
    }

    /// Legacy Init phase: SetupCartPRGMapping(0x10, WRAM, 8192, 1).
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

    /// Legacy Power3 (162) / Power2 (163) / Power (164).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.board {
            BOARD_M162 => {
                self.set_reg(0, 3);
                self.set_reg(1, 0);
                self.set_reg(2, 0);
                self.set_reg(3, 7);
                emit(plan, OpKind::InstallWrite, P3F_FS304_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
                plan.push(PlanOp::cheat_ram(
                    mem_cell(0),
                    0,
                    (WRAM_LEN >> 10) as u32,
                    0x6000,
                ))?;
                self.sync_162(plan)
            }
            BOARD_M163 => {
                for i in 0..8usize {
                    self.set_reg(i, 0);
                }
                self.set_laststrobe(1);
                emit(plan, OpKind::InstallRead, P3F_M163_READ, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallWrite, P3F_M163_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
                plan.push(PlanOp::cheat_ram(
                    mem_cell(0),
                    0,
                    (WRAM_LEN >> 10) as u32,
                    0x6000,
                ))?;
                self.sync_shared(plan)
            }
            _ => {
                for i in 0..8usize {
                    self.set_reg(i, 0);
                }
                self.set_reg(1, 0xFF);
                emit(plan, OpKind::InstallWrite, P3F_M164_WRITE, 0x5000, 0x5FFF)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
                plan.push(PlanOp::cheat_ram(
                    mem_cell(0),
                    0,
                    (WRAM_LEN >> 10) as u32,
                    0x6000,
                ))?;
                self.sync_shared(plan)
            }
        }
    }

    /// Legacy Write3 (162) / Write2 (163) / Write (164).  `bus_value` carries
    /// `scanline_ref() < 128` for mapper 163 writes.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.board {
            BOARD_M162 => {
                self.set_reg(((addr >> 8) & 3) as usize, val);
                self.sync_162(plan)
            }
            BOARD_M163 => {
                if addr == 0x5101 {
                    if self.laststrobe() != 0 && val == 0 {
                        let t = self.trigger() ^ 1;
                        self.set_trigger(t);
                    }
                    self.set_laststrobe(val);
                    return Ok(());
                }
                if addr == 0x5100 && val == 6 {
                    // Legacy: setprg32(0x8000, 3) without Sync and without
                    // storing the register.
                    emit(plan, OpKind::SetPrg32, 0, 0x8000, 3)?;
                    return Ok(());
                }
                match addr & 0x7300 {
                    0x5200 => {
                        self.set_reg(0, val);
                        self.sync_shared(plan)?;
                    }
                    0x5000 => {
                        self.set_reg(1, val);
                        self.sync_shared(plan)?;
                        if (val & 0x80) == 0 && bus_value != 0 {
                            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                        }
                    }
                    0x5300 => self.set_reg(2, val),
                    0x5100 => {
                        self.set_reg(3, val);
                        self.sync_shared(plan)?;
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => {
                match addr & 0x7300 {
                    0x5100 => {
                        self.set_reg(0, val);
                        self.sync_shared(plan)?;
                    }
                    0x5000 => {
                        self.set_reg(1, val);
                        self.sync_shared(plan)?;
                    }
                    0x5300 => self.set_reg(2, val),
                    0x5200 => {
                        self.set_reg(3, val);
                        self.sync_shared(plan)?;
                    }
                    _ => {}
                }
                Ok(())
            }
        }
    }

    /// No legacy Reset on any of the three boards (empty plan).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy StateRestore(): WSync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync(plan)
    }

    /// HBlank: only mapper 163 installs the hook (M163HB).
    pub fn event_into(
        &mut self,
        kind: u32,
        _a: u32,
        b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if kind != EVENT_HBLANK || self.board != BOARD_M163 {
            return Ok(());
        }
        if (self.reg(1) & 0x80) == 0 {
            return Ok(());
        }
        if b == 239 {
            emit(plan, OpKind::SetChr4, 0, 0x0000, 0)?;
            emit(plan, OpKind::SetChr4, 0, 0x1000, 0)?;
        } else if b == 127 {
            emit(plan, OpKind::SetChr4, 0, 0x0000, 1)?;
            emit(plan, OpKind::SetChr4, 0, 0x1000, 1)?;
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

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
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

    fn b162() -> H04 {
        H04::new(spec(BOARD_M162)).unwrap()
    }

    fn b163() -> H04 {
        H04::new(spec(BOARD_M163)).unwrap()
    }

    fn b164() -> H04 {
        H04::new(spec(BOARD_M164)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn power(b: &mut H04) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H04, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        write_bus(b, addr, val, 0)
    }

    fn write_bus(b: &mut H04, addr: u32, val: u8, bus: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, bus, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H04) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn hb(b: &mut H04, scanline: u32) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.event_into(EVENT_HBLANK, 0, scanline, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_162_163_164() {
        for b in [162u32, 163, 164] {
            assert!(owns_board(b), "H04 must own {b}");
        }
        for board in [0u32, 161, 165, 631, 632] {
            assert!(!owns_board(board), "board {board} must not be owned by H04");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(H04::new(spec(161)).err(), Some(MapperError::BadSpec));
        assert_eq!(H04::new(spec(165)).err(), Some(MapperError::BadSpec));
        assert_eq!(H04::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        for b in [b162(), b163(), b164()] {
            assert_eq!(b.cells.len(), 4);
            assert_eq!(b.cells.tag_at(0), Some(&b"WRAM\0"[..]));
            assert_eq!(b.cells.len_at(0), Some(8192));
            assert_eq!(b.cells.tag_at(1), Some(&b"STB\0"[..]));
            assert_eq!(b.cells.len_at(1), Some(1));
            assert_eq!(b.cells.tag_at(2), Some(&b"TRG\0"[..]));
            assert_eq!(b.cells.len_at(2), Some(1));
            assert_eq!(b.cells.tag_at(3), Some(&b"REGS\0"[..]));
            assert_eq!(b.cells.len_at(3), Some(8));
        }
    }

    #[test]
    fn begin_maps_the_wram_chip_on_all_three() {
        let want = vec![(
            OpKind::SetupPrgMapping as u8,
            CHIP_WRAM,
            mem_cell(0) as u32,
            8192 | 0x8000_0000,
        )];
        let mut plan = Plan::new();
        for b in [b162(), b163(), b164()] {
            b.begin(&mut plan).unwrap();
            assert_eq!(ops(&plan), want);
        }
    }

    #[test]
    fn power_162_sets_the_four_registers_and_sync3() {
        let mut b = b162();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::InstallWrite as u8, P3F_FS304_WRITE, 0x5000, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 3),
            ]
        );
        assert_eq!(
            (b.reg(0), b.reg(1), b.reg(2), b.reg(3)),
            (3, 0, 0, 7),
            "Power3 sets reg[0]=3 reg[1]=0 reg[2]=0 reg[3]=7"
        );
        assert!(
            !power(&mut b).iter().any(|op| op.0 == OpKind::SetMirror as u8),
            "Sync3 never touches the mirror"
        );
    }

    #[test]
    fn write_162_masks_the_register_index_and_sync3_branches() {
        let mut b = b162();
        power(&mut b);
        // (A >> 8) & 3: 5400 -> reg[0], 5F00 -> reg[3], 5FFF -> reg[3].
        let got = write(&mut b, 0x5400, 0x05);
        assert_eq!(b.reg(0), 0x05);
        assert_eq!(got.len(), 3);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 5));

        let got = write(&mut b, 0x5F00, 0x09);
        assert_eq!(b.reg(3), 0x09);
        // case 1|3: (r0 & 0x0C) | ((r2 & 0x0F) << 4) = 4 | 0 = 4.
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 4));

        let got = write(&mut b, 0x5FFF, 0x0B);
        assert_eq!(b.reg(3), 0x0B);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 4));

        // case 2: reg[3] = 2 -> (r0 & 0x0C) | (r1 & 2) | ((r2 & 0x0F) << 4).
        let got = write(&mut b, 0x5300, 0x02);
        assert_eq!(b.reg(3), 2);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 4));
        let got = write(&mut b, 0x5100, 0x02);
        assert_eq!(b.reg(1), 2);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 6));
        // case 0: same formula as case 2.
        let got = write(&mut b, 0x5300, 0x00);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 6));
        // case 4|6: (r0 & 0x0E) | ((r1 >> 1) & 1) | ((r2 & 0x0F) << 4).
        let got = write(&mut b, 0x5300, 0x04);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 5));
        let got = write(&mut b, 0x5300, 0x06);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 5));
        // case 5|7: (r0 & 0x0F) | ((r2 & 0x0F) << 4) -> reg[0] is 5.
        let got = write(&mut b, 0x5300, 0x05);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 5));
        let got = write(&mut b, 0x5300, 0x08);
        assert_eq!(b.reg(3), 8);
        assert_eq!(got[2], (OpKind::SetPrg32 as u8, 0, 0x8000, 6));
    }

    #[test]
    fn power_163_clears_regs_strobes_and_installs_read_low() {
        let mut b = b163();
        write(&mut b, 0x5200, 0x11);
        write(&mut b, 0x5101, 0x01);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::InstallRead as u8, P3F_M163_READ, 0x5000, 0x5FFF),
                (OpKind::InstallWrite as u8, P3F_M163_WRITE, 0x5000, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        assert_eq!(
            (b.reg(0), b.reg(1), b.reg(2), b.reg(3)),
            (0, 0, 0, 0),
            "Power2 memsets reg"
        );
        assert_eq!(b.laststrobe(), 1, "Power2 sets laststrobe = 1");
        assert_eq!(b.trigger(), 0, "Power2 leaves trigger untouched");
    }

    #[test]
    fn write_163_strobe_trigger_and_registers() {
        let mut b = b163();
        power(&mut b);
        // 5101 falling edge toggles the trigger; holding 0 does not.
        assert!(write(&mut b, 0x5101, 0x00).is_empty());
        assert_eq!((b.laststrobe(), b.trigger()), (0, 1));
        assert!(write(&mut b, 0x5101, 0x00).is_empty());
        assert_eq!((b.laststrobe(), b.trigger()), (0, 1));
        assert!(write(&mut b, 0x5101, 0x01).is_empty());
        assert_eq!((b.laststrobe(), b.trigger()), (1, 1));
        assert!(write(&mut b, 0x5101, 0x00).is_empty());
        assert_eq!((b.laststrobe(), b.trigger()), (0, 0));

        // 5200 -> reg[0] + Sync (reg[1] = 0 -> page 0x10).
        let got = write(&mut b, 0x5200, 0x01);
        assert_eq!(b.reg(0), 1);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x10),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // 5000 -> reg[1] + Sync + setchr8(0) when !(reg[1] & 0x80) and the
        // scanline (bus_value) is < 128.
        let got = write_bus(&mut b, 0x5000, 0x02, 1);
        assert_eq!(b.reg(1), 2);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x12),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        // Same write on scanline >= 128 (bus_value 0): no extra setchr8.
        let got = write_bus(&mut b, 0x5000, 0x02, 0);
        assert_eq!(got.len(), 3);
        // Bit 7 set: never the extra setchr8 even when bus_value is 1.
        let got = write_bus(&mut b, 0x5000, 0x82, 1);
        assert_eq!(got.len(), 3);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x12));

        // 5300 -> reg[2] only, no Sync.
        assert!(write(&mut b, 0x5300, 0x04).is_empty());
        assert_eq!(b.reg(2), 4);
        // 5100 V != 6 -> reg[3] + Sync.
        let got = write(&mut b, 0x5100, 0x08);
        assert_eq!(b.reg(3), 8);
        assert_eq!(got.len(), 3);
        // 5100 V == 6 -> direct setprg32(0x8000, 3), no Sync, reg[3] untouched.
        let got = write(&mut b, 0x5100, 0x06);
        assert_eq!(got, vec![(OpKind::SetPrg32 as u8, 0, 0x8000, 3)]);
        assert_eq!(b.reg(3), 8);
        // Outside the masked windows: nothing.
        assert!(write(&mut b, 0x6000, 0xAA).is_empty());
    }

    #[test]
    fn hblank_163_selects_chr4_pages_by_scanline_ref() {
        let mut b = b163();
        power(&mut b);
        write_bus(&mut b, 0x5000, 0x80, 1);
        assert_eq!(b.reg(1), 0x80);
        assert_eq!(
            hb(&mut b, 127),
            vec![
                (OpKind::SetChr4 as u8, 0, 0x0000, 1),
                (OpKind::SetChr4 as u8, 0, 0x1000, 1),
            ]
        );
        assert_eq!(
            hb(&mut b, 239),
            vec![
                (OpKind::SetChr4 as u8, 0, 0x0000, 0),
                (OpKind::SetChr4 as u8, 0, 0x1000, 0),
            ]
        );
        for sl in [0u32, 126, 128, 238, 240] {
            assert!(hb(&mut b, sl).is_empty(), "scanline {sl} must be inert");
        }
        // Bit 7 clear: the hook is inert even on 127 / 239.
        write_bus(&mut b, 0x5000, 0x02, 1);
        assert!(hb(&mut b, 127).is_empty());
        assert!(hb(&mut b, 239).is_empty());
    }

    #[test]
    fn hblank_is_inert_on_162_and_164() {
        for mut b in [b162(), b164()] {
            power(&mut b);
            assert!(hb(&mut b, 127).is_empty());
            assert!(hb(&mut b, 239).is_empty());
        }
    }

    #[test]
    fn power_164_sets_reg1_ff_and_syncs() {
        let mut b = b164();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::InstallWrite as u8, P3F_M164_WRITE, 0x5000, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x0F),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        assert_eq!(b.reg(1), 0xFF);
        assert_eq!((b.reg(0), b.reg(2), b.reg(3)), (0, 0, 0));
    }

    #[test]
    fn write_164_masks_the_windows() {
        let mut b = b164();
        power(&mut b);
        // 5100 -> reg[0] + Sync.
        let got = write(&mut b, 0x5100, 0x02);
        assert_eq!(b.reg(0), 2);
        assert_eq!(got.len(), 3);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x2F));
        // 5000 -> reg[1] + Sync.
        let got = write(&mut b, 0x5000, 0x03);
        assert_eq!(b.reg(1), 3);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x23));
        // 5200 -> reg[3] + Sync (page unchanged: Sync ignores reg[3]).
        let got = write(&mut b, 0x5200, 0x05);
        assert_eq!(b.reg(3), 0x05);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x23));
        // 5300 -> reg[2] only, no Sync.
        assert!(write(&mut b, 0x5300, 0xAA).is_empty());
        assert_eq!(b.reg(2), 0xAA);
        // 5101 / 5500 alias reg[0]; 5400 / 5800 / 5C00 alias reg[1];
        // 5301 aliases reg[2].
        assert_eq!(write(&mut b, 0x5101, 0x04)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x43));
        assert_eq!(b.reg(0), 4);
        assert_eq!(write(&mut b, 0x5500, 0x06)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x63));
        assert_eq!(b.reg(0), 6);
        assert_eq!(write(&mut b, 0x5400, 0x07)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x67));
        assert_eq!(b.reg(1), 7);
        assert_eq!(write(&mut b, 0x5800, 0x08)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x68));
        assert_eq!(write(&mut b, 0x5C00, 0x09)[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x69));
        assert_eq!(b.reg(1), 9);
        assert!(write(&mut b, 0x5301, 0x55).is_empty());
        assert_eq!(b.reg(2), 0x55);
        // Outside every window: nothing.
        assert!(write(&mut b, 0x4FFF, 0xEE).is_empty());
        assert!(write(&mut b, 0x6000, 0xCC).is_empty());
        // reg[0] is shifted as a full integer before OR-ing reg[1] & 0x0F.
        let got = write(&mut b, 0x5100, 0xFF);
        assert_eq!(b.reg(0), 0xFF);
        assert_eq!(got[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0xFF9));
    }

    #[test]
    fn resync_replays_wsync_and_reset_is_empty() {
        let mut b = b162();
        power(&mut b);
        write(&mut b, 0x5000, 0x05);
        let got = resync(&b);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 5),
            ]
        );
        let mut b = b163();
        power(&mut b);
        write(&mut b, 0x5200, 0x01);
        write(&mut b, 0x5000, 0x02);
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x12),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        let mut b = b164();
        power(&mut b);
        write(&mut b, 0x5100, 0x02);
        write(&mut b, 0x5000, 0x0F);
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0x2F),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );

        for mut b in [b162(), b163(), b164()] {
            let mut plan = Plan::new();
            b.reset_into(&mut plan).unwrap();
            assert!(ops(&plan).is_empty(), "no Reset on any H04 board");
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut b = b163();
        let mut snap = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), STATE_LEN);
        let mut want = [0u8; STATE_LEN];
        encode_snapshot(163, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        assert_eq!(b.state_len(), STATE_LEN);

        let mut plan = Plan::new();
        MapperBoard::power(&mut b, &mut plan).unwrap();
        assert!(!ops(&plan).is_empty());
        assert!(MapperBoard::cells_mut(&mut b).is_some());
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
            ("P3F_FS304_WRITE", P3F_FS304_WRITE as u32),
            ("P3F_M163_WRITE", P3F_M163_WRITE as u32),
            ("P3F_M164_WRITE", P3F_M164_WRITE as u32),
            ("P3F_M163_READ", P3F_M163_READ as u32),
        ];
        for (name, value) in expect {
            let needle = format!("constexpr uint32_t {name} = {value};");
            assert!(
                src.contains(&needle),
                "mapper_p3f_rust.cpp must declare `{needle}`"
            );
        }
        let writes = [P3F_FS304_WRITE, P3F_M163_WRITE, P3F_M164_WRITE];
        for (i, a) in writes.iter().enumerate() {
            assert!(a != &0 && a <= &255);
            for b in &writes[i + 1..] {
                assert_ne!(a, b);
            }
            assert_ne!(*a, P3F_M163_READ);
        }
        assert!(P3F_M163_READ != 0 && P3F_M163_READ != 22 && P3F_M163_READ <= 255);
    }
}
