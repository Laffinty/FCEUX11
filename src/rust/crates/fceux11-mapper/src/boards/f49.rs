//! Mapper family F49 (origF49, current generator F42) on the Rust backend
//! (P3 batch 2 worker C).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/sb-2000.cpp` (UNIF SB-2000, board code 616).
//!
//! * ex-state cells in legacy registration order: `WRAM` (524288, gmalloc'd
//!   in legacy and filled by `FCEU_MemoryRand(..., true)`; the bridge replays
//!   that fill on the cell at init), `PREG` (8), `IRQA` (1), `IRQC` (2),
//!   `IRQL` (2);
//! * Init calls `SetupCartPRGMapping(0x10, WRAM, 524288, 1)` (begin() emits
//!   op 22); with `info->battery` legacy also calls `addSaveGameBuf` on the
//!   same buffer (the bridge does the same with the WRAM cell);
//! * Reset = `preg[i] = i (i = 0..7); IRQa = 0;` and no Sync();
//! * Power = Reset(), Sync(), then installs CartBR read $6000-$7FFF, CartBW
//!   write $6000-$7FFF, CartBR read $8000-$FFFF, CartBW write $8000-$BFFF,
//!   write handler 231 on $4020-$5FFF and read handler 230 on $4020-$5FFF;
//! * Sync(): `setchr8(0)`, `setprg8r(0x10, $6000, 0)`, for i in 0..4
//!   `preg[i] & 0x80 ? setprg4r(0x10, $8000 + i*$1000, preg[i] & 0x7F) :
//!   setprg4r(0, $8000 + i*$1000, preg[i] & 0x7F)`, `setprg16($C000, 1)`;
//! * write 231 ($4020-$5FFF): $4032 clears bits of IRQA (`IRQa &= ~V`, empty
//!   plan); $4040-$4047 store `preg[A & 7] = V` and Sync(); everything else
//!   is an empty plan.  Note the $4027 PCM forwarding to $4015/$4011 is done
//!   by the C++ write thunk before calling Rust (it writes the APU bus, not
//!   mapper state); Rust returns an empty plan for $4027;
//! * read 230 ($4020-$5FFF): the read has no mapping side effect — the C++
//!   thunk handles $4033 (`X6502_IRQEnd(FCEU_IQFCOUNT); return 0xFF`) and the
//!   default (`FCEU_printf` + `return 0xFF`) itself, so the Rust read entry
//!   returns an empty plan;
//! * resync (GameStateRestore = StateRestore): Sync();
//! * snapshot: the 16-byte StrategyA body.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW,
    HANDLER_P3_F49_READ, HANDLER_P3_F49_WRITE,
};
use crate::state_cells::StateCells;

/// UNIF-only board code for SB-2000 (P3 batch 2 worker C sentinel).
pub const BOARD_UNIF_SB2000: u32 = 616;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy `WRAMSIZE = 512 * 1024`.
pub const WRAM_LEN: usize = 512 * 1024;
/// Legacy `preg[8]`.
pub const PREG_LEN: usize = 8;

/// PRG chip the WRAM buffer is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// Number of ex-state chunks: WRAM, PREG, IRQA, IRQC, IRQL.
pub const CELL_COUNT: usize = 5;

/// Whether the ABI spec's board belongs to the F49 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_UNIF_SB2000
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: pointer from a StateCells buffer owned by this F49.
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

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family F49 state machine (UNIF SB-2000).
pub struct F49 {
    spec: MapperSpec,
    cells: StateCells,
    wram: *mut u8,
    preg: *mut u8,
    irqa: *mut u8,
    irqc: *mut u8,
    irql: *mut u8,
}

impl F49 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy AddExState order: WRAM(524288), then StateRegs
        // PREG(8), IRQA(1), IRQC(2), IRQL(2).
        let wram = cells.add(b"WRAM\0", WRAM_LEN).map_err(|_| MapperError::BadSpec)?;
        let preg = cells.add(b"PREG\0", PREG_LEN).map_err(|_| MapperError::BadSpec)?;
        let irqa = cells.add(b"IRQA\0", 1).map_err(|_| MapperError::BadSpec)?;
        let irqc = cells.add(b"IRQC\0", 2).map_err(|_| MapperError::BadSpec)?;
        let irql = cells.add(b"IRQL\0", 2).map_err(|_| MapperError::BadSpec)?;
        Ok(Self { spec, cells, wram, preg, irqa, irqc, irql })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.spec.board
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Stable address of the WRAM cell (bridge fill / battery save).
    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    pub fn preg(&self, i: usize) -> u8 {
        if self.preg.is_null() { 0 } else { rd(off(self.preg, i & 7)) }
    }

    pub fn irqa(&self) -> u8 {
        if self.irqa.is_null() { 0 } else { rd(self.irqa) }
    }

    /// Legacy Sync().
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        for i in 0..4u32 {
            let p = rd(off(self.preg, i as usize));
            let bank = (p & 0x7F) as u32;
            let addr = 0x8000u32 + (i << 12);
            if (p & 0x80) != 0 {
                emit(plan, OpKind::SetPrg4r, CHIP_WRAM, addr, bank)?;
            } else {
                emit(plan, OpKind::SetPrg4r, 0, addr, bank)?;
            }
        }
        emit(plan, OpKind::SetPrg16, 0, 0xC000, 1)?;
        Ok(())
    }

    /// Legacy UNLSB2000Reset(): preg[i] = i, IRQa = 0; no Sync().
    fn reset_state(&mut self) {
        for i in 0..PREG_LEN {
            wr(off(self.preg, i), i as u8);
        }
        wr(self.irqa, 0);
    }

    /// Legacy Init: `SetupCartPRGMapping(0x10, WRAM, 524288, 1)`.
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

    /// Legacy UNLSB2000Power: Reset(); Sync(); then the six handler windows.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.reset_state();
        self.sync_into(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x8000, 0xBFFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_P3_F49_WRITE, 0x4020, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_P3_F49_READ, 0x4020, 0x5FFF)?;
        Ok(())
    }

    /// Legacy UNLSB2000Write (reached through handler 231 for every address
    /// except $4027, which the C++ thunk handles before calling Rust).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr {
            0x4032 => {
                // IRQa &= ~V
                let cur = rd(self.irqa);
                wr(self.irqa, cur & !val);
                Ok(())
            }
            0x4040..=0x4047 => {
                wr(off(self.preg, (addr & 7) as usize), val);
                self.sync_into(plan)
            }
            _ => Ok(()),
        }
    }

    /// Legacy UNLSB2000Read has no mapping side effect (the C++ thunk owns
    /// the $4033 IRQ acknowledge and the default open-bus reply).
    pub fn read_into(
        &mut self,
        _addr: u32,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy UNLSB2000Reset (info->Reset): no Sync().
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.reset_state();
        Ok(())
    }

    /// Legacy StateRestore (GameStateRestore): Sync().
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
    use crate::plan::{mem_cell, OpKind, Plan, HANDLER_CART_BR, HANDLER_CART_BW};
    use crate::state::encode_snapshot;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 0,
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

    fn make() -> F49 {
        F49::new(spec(BOARD_UNIF_SB2000)).unwrap()
    }

    fn power(b: &mut F49) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F49, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_sb2000() {
        assert!(owns_board(616));
        for board in [0u32, 614, 615, 103, 610] {
            assert!(!owns_board(board), "board {board} must not be owned by F49");
        }
        assert_eq!(F49::new(spec(615)).err(), Some(MapperError::BadSpec));
        assert_eq!(F49::new(spec(614)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_wram_preg_irqa_irqc_irql_in_legacy_order() {
        let b = make();
        assert_eq!(b.cells.len(), CELL_COUNT);
        assert_eq!(b.cells.tag_at(0), Some(&b"WRAM\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(WRAM_LEN as u32));
        assert_eq!(b.cells.tag_at(1), Some(&b"PREG\0"[..]));
        assert_eq!(b.cells.len_at(1), Some(8));
        assert_eq!(b.cells.tag_at(2), Some(&b"IRQA\0"[..]));
        assert_eq!(b.cells.len_at(2), Some(1));
        assert_eq!(b.cells.tag_at(3), Some(&b"IRQC\0"[..]));
        assert_eq!(b.cells.len_at(3), Some(2));
        assert_eq!(b.cells.tag_at(4), Some(&b"IRQL\0"[..]));
        assert_eq!(b.cells.len_at(4), Some(2));
        assert_eq!(b.preg(0), 0);
        assert_eq!(b.irqa(), 0);
    }

    #[test]
    fn begin_emits_the_setup_prg_mapping_op() {
        let b = make();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                (WRAM_LEN as u32) | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_resets_the_registers_syncs_and_installs_the_six_windows() {
        let mut b = make();
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg4r as u8, 0, 0x8000, 0),
                (OpKind::SetPrg4r as u8, 0, 0x9000, 1),
                (OpKind::SetPrg4r as u8, 0, 0xA000, 2),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 3),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 1),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x8000, 0xBFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F49_WRITE, 0x4020, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_P3_F49_READ, 0x4020, 0x5FFF),
            ]
        );
        for i in 0..8 {
            assert_eq!(b.preg(i), i as u8);
        }
        assert_eq!(b.irqa(), 0);
    }

    #[test]
    fn write_4032_clears_irqa_bits_with_an_empty_plan() {
        let mut b = make();
        power(&mut b);
        wr(b.irqa, 0xFF);
        assert!(write(&mut b, 0x4032, 0x0F).is_empty());
        assert_eq!(b.irqa(), 0xF0);
        assert!(write(&mut b, 0x4032, 0x01).is_empty());
        assert_eq!(b.irqa(), 0xF0);
    }

    #[test]
    fn write_4040_4047_stores_preg_and_syncs_high_bit_chip_select() {
        let mut b = make();
        power(&mut b);
        // preg[0] = 0x85 -> high bit set -> chip 0x10, bank 5.
        assert_eq!(
            write(&mut b, 0x4040, 0x85),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg4r as u8, CHIP_WRAM, 0x8000, 5),
                (OpKind::SetPrg4r as u8, 0, 0x9000, 1),
                (OpKind::SetPrg4r as u8, 0, 0xA000, 2),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 3),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 1),
            ]
        );
        assert_eq!(b.preg(0), 0x85);
        // preg[2] = 0xFF -> high bit set -> chip 0x10, bank 0x7F.
        let got = write(&mut b, 0x4042, 0xFF);
        assert_eq!(got[4], (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xA000, 0x7F));
        // preg[3] = 0x80 -> high bit set -> chip 0x10, bank 0.
        let got = write(&mut b, 0x4043, 0x80);
        assert_eq!(got[5], (OpKind::SetPrg4r as u8, CHIP_WRAM, 0xB000, 0));
        // preg[7] = 0x22 -> low chip, but setprg16($C000, 1) is last.
        let got = write(&mut b, 0x4047, 0x22);
        assert_eq!(got.last().copied(), Some((OpKind::SetPrg16 as u8, 0, 0xC000, 1)));
        assert_eq!(b.preg(7), 0x22);
    }

    #[test]
    fn write_other_addresses_are_empty() {
        let mut b = make();
        power(&mut b);
        for (addr, val) in [(0x4027u32, 0xFFu8), (0x4020, 1), (0x4050, 0x77), (0x5000, 0x88)] {
            assert!(write(&mut b, addr, val).is_empty(), "write ${addr:04x} must be empty");
        }
        for i in 0..8 {
            assert_eq!(b.preg(i), i as u8);
        }
        assert_eq!(b.irqa(), 0);
    }

    #[test]
    fn read_entry_is_always_empty() {
        let mut b = make();
        let mut plan = Plan::new();
        for addr in [0x4020u32, 0x4033, 0x4034, 0x5FFF] {
            b.read_into(addr, 0, &mut plan).unwrap();
            assert_eq!(plan.len, 0);
        }
    }

    #[test]
    fn reset_resets_registers_without_sync() {
        let mut b = make();
        power(&mut b);
        write(&mut b, 0x4040, 0x85);
        wr(b.irqa, 0x01);
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "legacy Reset does not call Sync");
        for i in 0..8 {
            assert_eq!(b.preg(i), i as u8);
        }
        assert_eq!(b.irqa(), 0);
    }

    #[test]
    fn resync_rebuilds_from_preg() {
        let mut b = make();
        power(&mut b);
        write(&mut b, 0x4041, 0x02);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg4r as u8, 0, 0x8000, 0),
                (OpKind::SetPrg4r as u8, 0, 0x9000, 2),
                (OpKind::SetPrg4r as u8, 0, 0xA000, 2),
                (OpKind::SetPrg4r as u8, 0, 0xB000, 3),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 1),
            ]
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let b = make();
        let mut snap = [0u8; 16];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(0, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        let mut small = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
    }
}
