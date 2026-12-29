//! Mapper 222 (origF40, current generator F37) on the Rust backend
//! (P3 batch 2 pilot).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy source: `src/boards/222.cpp`.  Single-board family:
//!
//! * state: five ex-state cells in legacy StateRegs order — `IRQC` (1),
//!   `IRQA` (1), `PRG` (2), `CHR` (8), `MIRR` (1);
//! * power: setprg16($C000, ~0); install the $8000-$FFFF CartBR read window
//!   and the $8000-$FFFF write handler (id 225).  Legacy M222Power does not
//!   reset the registers and does not Sync();
//! * write ($8000-$FFFF): case on `A & 0xF003`, then Sync() unconditionally
//!   (a non-case address such as $B001 still resyncs).  Case $F000 sets
//!   `IRQa = IRQCount = V`, then `IRQCount -= 8` when the legacy scanline is
//!   < 240 and `IRQCount += 4` otherwise (u8 wrapping), then
//!   `X6502_IRQEnd(FCEU_IQEXT)`;
//! * HBlank (M222IRQ): only when IRQa != 0, increment IRQCount and emit
//!   `IrqBegin(FCEU_IQEXT)` while IRQCount >= 238 (IRQa is not cleared);
//! * resync (GameStateRestore): Sync();
//! * reset: default empty plan (legacy mapper 222 has no Reset);
//! * snapshot: the 16-byte StrategyA body (mapper_number, mirror, wram,
//!   battery wram), same shape as the other post-P3 families.
//!
//! Scanline predicate note: the frozen `fceux11_mapper_write(ctx, addr, val,
//! bus_value, plan)` ABI carries no scanline parameter and `ffi.rs` is frozen.
//! The C++ bridge samples `g_cpu.scanline_ref() < 240` and passes it in the
//! existing `bus_value` byte (1 = < 240, 0 = >= 240); the -8 / +4 arithmetic
//! still lives here.

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3_F40_WRITE,
};
use crate::state_cells::StateCells;

/// The only iNES board this module owns.
pub const BOARD_M222: u32 = 222;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Number of ex-state chunks (legacy StateRegs: IRQC, IRQA, PRG, CHR, MIRR).
pub const CELL_COUNT: usize = 5;

/// FCEU_IQEXT (cart-ext IRQ line).
const IRQ_EXT: u8 = 1;

/// Legacy `IRQCount >= 238` threshold in M222IRQ.
const IRQ_THRESHOLD: u8 = 238;

/// Whether the ABI spec's board is the one this module owns.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M222
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same F40 and stays valid for the context lifetime.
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

/// Mapper 222 state machine.
pub struct F40 {
    spec: MapperSpec,
    cells: StateCells,
    irqc: *mut u8,
    irqa: *mut u8,
    prg: *mut u8,
    chr: *mut u8,
    mirr: *mut u8,
}

impl F40 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if spec.board != BOARD_M222 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy StateRegs order/lengths: IRQC(1), IRQA(1), PRG(2), CHR(8),
        // MIRR(1).
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let prg = add_cell(&mut cells, b"PRG\0", 2)?;
        let chr = add_cell(&mut cells, b"CHR\0", 8)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        Ok(Self {
            spec,
            cells,
            irqc,
            irqa,
            prg,
            chr,
            mirr,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn irqc(&self) -> u8 {
        rd(self.irqc)
    }

    fn set_irqc(&self, v: u8) {
        wr(self.irqc, v);
    }

    pub fn irqa(&self) -> u8 {
        rd(self.irqa)
    }

    fn set_irqa(&self, v: u8) {
        wr(self.irqa, v);
    }

    fn prg(&self, i: usize) -> u8 {
        rd(off(self.prg, i & 1))
    }

    fn set_prg(&self, i: usize, v: u8) {
        wr(off(self.prg, i & 1), v);
    }

    fn chr(&self, i: usize) -> u8 {
        rd(off(self.chr, i & 7))
    }

    fn set_chr(&self, i: usize, v: u8) {
        wr(off(self.chr, i & 7), v);
    }

    pub fn mirr(&self) -> u8 {
        rd(self.mirr)
    }

    fn set_mirr(&self, v: u8) {
        wr(self.mirr, v);
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy Sync(): setprg8($8000/$A000), 8 x setchr1, setmirror(mirr ^ 1).
    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.prg(0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.prg(1) as u32)?;
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                self.chr(i) as u32,
            )?;
        }
        emit(plan, OpKind::SetMirror, 0, ((self.mirr() ^ 1) & 1) as u32, 0)?;
        Ok(())
    }

    /// Legacy M222Power(): setprg16($C000, ~0); install the $8000-$FFFF read
    /// (CartBR) and write (handler 225) windows.  No register reset, no Sync.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_P3_F40_WRITE,
            0x8000,
            0xFFFF,
        )?;
        Ok(())
    }

    /// Legacy M222Write().  `bus_value` is 1 when the legacy scanline was
    /// < 240 (the -8 branch) and 0 otherwise (+4 branch).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.len = 0;
        match addr & 0xF003 {
            0x8000 => self.set_prg(0, val),
            0x9000 => self.set_mirr(val & 1),
            0xA000 => self.set_prg(1, val),
            0xB000 => self.set_chr(0, val),
            0xB002 => self.set_chr(1, val),
            0xC000 => self.set_chr(2, val),
            0xC002 => self.set_chr(3, val),
            0xD000 => self.set_chr(4, val),
            0xD002 => self.set_chr(5, val),
            0xE000 => self.set_chr(6, val),
            0xE002 => self.set_chr(7, val),
            0xF000 => {
                self.set_irqa(val);
                let count = if bus_value != 0 {
                    val.wrapping_sub(8)
                } else {
                    val.wrapping_add(4)
                };
                self.set_irqc(count);
                emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
            }
            _ => {}
        }
        self.sync_into(plan)
    }

    /// Legacy M222IRQ() (GameHBIRQHook).
    pub fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match kind {
            EVENT_HBLANK => {
                if self.irqa() != 0 {
                    let count = self.irqc().wrapping_add(1);
                    self.set_irqc(count);
                    if count >= IRQ_THRESHOLD {
                        emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                    }
                }
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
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
    use crate::core::MapperError;
    use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 222,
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

    fn power(b: &mut F40) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F40, addr: u32, val: u8, bus_value: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, bus_value, &mut plan).unwrap();
        ops(&plan)
    }

    fn hb(b: &F40) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.event_into(EVENT_HBLANK, &mut plan).unwrap();
        ops(&plan)
    }

    fn sync_ops(b: &F40) -> Vec<(u8, u8, u32, u32)> {
        // Sync(): 2 PRG8 + 8 CHR1 + 1 mirror = 11 ops.
        let mut out = vec![
            (OpKind::SetPrg8 as u8, 0, 0x8000, b.prg(0) as u32),
            (OpKind::SetPrg8 as u8, 0, 0xA000, b.prg(1) as u32),
        ];
        for i in 0..8usize {
            out.push((
                OpKind::SetChr1 as u8,
                0,
                (i as u32) << 10,
                b.chr(i) as u32,
            ));
        }
        out.push((
            OpKind::SetMirror as u8,
            0,
            ((b.mirr() ^ 1) & 1) as u32,
            0,
        ));
        out
    }

    #[test]
    fn owns_only_mapper_222() {
        assert!(owns_board(222));
        for board in [0u32, 1, 2, 33, 58, 90, 188, 221, 223, 471] {
            assert!(!owns_board(board), "board {board} must not be owned by F40");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F40::new(spec(221)).err(), Some(MapperError::BadSpec));
        assert_eq!(F40::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_the_legacy_state_regs_order() {
        let b = F40::new(spec(222)).unwrap();
        let cells = &b.cells;
        assert_eq!(cells.len(), CELL_COUNT);
        assert_eq!(cells.tag_at(0), Some(&b"IRQC\0"[..]));
        assert_eq!(cells.len_at(0), Some(1));
        assert_eq!(cells.tag_at(1), Some(&b"IRQA\0"[..]));
        assert_eq!(cells.len_at(1), Some(1));
        assert_eq!(cells.tag_at(2), Some(&b"PRG\0"[..]));
        assert_eq!(cells.len_at(2), Some(2));
        assert_eq!(cells.tag_at(3), Some(&b"CHR\0"[..]));
        assert_eq!(cells.len_at(3), Some(8));
        assert_eq!(cells.tag_at(4), Some(&b"MIRR\0"[..]));
        assert_eq!(cells.len_at(4), Some(1));
        // Every cell is its exact legacy width.
        for (i, len) in [1usize, 1, 2, 8, 1].iter().enumerate() {
            assert_eq!(cells.capacity_at(i), Some(*len as u32));
        }
    }

    #[test]
    fn power_emits_the_legacy_plan_in_order() {
        let mut b = F40::new(spec(222)).unwrap();
        let got = power(&mut b);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0xFFFF_FFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (
                    OpKind::InstallWrite as u8,
                    HANDLER_P3_F40_WRITE,
                    0x8000,
                    0xFFFF
                ),
            ]
        );
        // Power does not reset the registers or Sync.
        assert_eq!(b.irqc(), 0);
        assert_eq!(b.irqa(), 0);
        assert_eq!(b.mirr(), 0);
    }

    #[test]
    fn write_case_table_aliases_and_unconditional_sync() {
        let mut b = F40::new(spec(222)).unwrap();
        power(&mut b);

        // $8000 / alias $8FF0 -> prg_reg[0].
        assert_eq!(
            write(&mut b, 0x8000, 0x01, 1),
            sync_ops(&b)
        );
        assert_eq!(b.prg(0), 0x01);
        write(&mut b, 0x8FF0, 0x2A, 1);
        assert_eq!(b.prg(0), 0x2A);
        // Default tail after a write is still the full Sync.
        let got = write(&mut b, 0x8FF0, 0x2A, 1);
        assert_eq!(got.len(), 11);
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x2A));

        // $A000 / alias $AFF0 -> prg_reg[1].
        write(&mut b, 0xA000, 0x0E, 1);
        write(&mut b, 0xAFF0, 0xFF, 1);
        assert_eq!(b.prg(1), 0xFF);

        // $9000 / alias $9FF0 -> mirr = V & 1 (Sync uses mirr ^ 1).
        write(&mut b, 0x9000, 0x00, 1);
        assert_eq!(b.mirr(), 0);
        assert_eq!(sync_ops(&b).last().copied(), Some((OpKind::SetMirror as u8, 0, 1, 0)));
        write(&mut b, 0x9000, 0x01, 1);
        assert_eq!(b.mirr(), 1);
        assert_eq!(sync_ops(&b).last().copied(), Some((OpKind::SetMirror as u8, 0, 0, 0)));
        write(&mut b, 0x9FF0, 0xFE, 1);
        assert_eq!(b.mirr(), 0);

        // The 8 CHR registers: even addresses at +0, odd at +2.
        let pairs = [
            (0xB000u32, 0u8),
            (0xB002, 1),
            (0xC000, 2),
            (0xC002, 3),
            (0xD000, 4),
            (0xD002, 5),
            (0xE000, 6),
            (0xE002, 7),
        ];
        for (i, (addr, idx)) in pairs.iter().enumerate() {
            write(&mut b, *addr, (i as u8) + 1, 1);
            assert_eq!(b.chr(*idx as usize), (i as u8) + 1);
        }
        // Alias $BFF0 -> chr_reg[0].
        write(&mut b, 0xBFF0, 0x09, 1);
        assert_eq!(b.chr(0), 0x09);

        // $B001 has no case: registers untouched, Sync still emitted.
        let before = (b.prg(0), b.prg(1), b.chr(0), b.mirr());
        let got = write(&mut b, 0xB001, 0xAA, 1);
        assert_eq!(got.len(), 11);
        assert_eq!((b.prg(0), b.prg(1), b.chr(0), b.mirr()), before);
        // $F003 has no case: Sync still emitted.
        let got = write(&mut b, 0xF003, 0xAA, 1);
        assert_eq!(got.len(), 11);
        assert_eq!((b.prg(0), b.prg(1), b.chr(0), b.mirr()), before);
    }

    #[test]
    fn f000_write_sets_irqa_and_count_from_the_scanline_branch() {
        let mut b = F40::new(spec(222)).unwrap();
        power(&mut b);

        // scanline < 240 (bus_value = 1): IRQCount = V - 8 (u8 wrapping).
        let got = write(&mut b, 0xF000, 0x05, 1);
        assert_eq!(b.irqa(), 0x05);
        assert_eq!(b.irqc(), 0xFD); // 5 - 8 = -3 -> 0xFD
        assert_eq!(got[0], (OpKind::IrqEnd as u8, IRQ_EXT, 0, 0));
        assert_eq!(&got[1..], &sync_ops(&b)[..]);

        // Even V == 0 counts as -8: 0 - 8 = 0xF8.
        write(&mut b, 0xF000, 0x00, 1);
        assert_eq!(b.irqa(), 0);
        assert_eq!(b.irqc(), 0xF8);

        write(&mut b, 0xF000, 0x10, 1);
        assert_eq!(b.irqa(), 0x10);
        assert_eq!(b.irqc(), 0x08);

        // scanline >= 240 (bus_value = 0): IRQCount = V + 4 (u8 wrapping).
        write(&mut b, 0xF000, 0x20, 0);
        assert_eq!(b.irqa(), 0x20);
        assert_eq!(b.irqc(), 0x24);
        write(&mut b, 0xF000, 0xFF, 0);
        assert_eq!(b.irqc(), 0x03); // 0xFF + 4 wraps
        write(&mut b, 0xF000, 0x05, 0);
        assert_eq!(b.irqc(), 0x09);

        // The address alias still hits case $F000 (A & 0xF003).
        write(&mut b, 0xF000, 0x20, 0);
        assert_eq!(b.irqc(), 0x24);
        let got = write(&mut b, 0xF003, 0x10, 1);
        // $F003 is not case $F000: it only Syncs, count stays 0x24.
        assert_eq!(got[0].0, OpKind::SetPrg8 as u8);
        assert_eq!(b.irqc(), 0x24);
    }

    #[test]
    fn hblank_counts_only_with_irqa_and_triggers_at_238_without_clearing_it() {
        let mut b = F40::new(spec(222)).unwrap();
        power(&mut b);

        // IRQa = 0: HBlank is a no-op and the counter does not move.
        write(&mut b, 0xF000, 0x00, 1); // irqc = 0xF8, irqa = 0
        assert_eq!(b.irqa(), 0);
        for _ in 0..4 {
            assert!(hb(&b).is_empty());
        }
        assert_eq!(b.irqc(), 0xF8);

        // IRQa = 0x10 at scanline < 240 -> irqc = 0x08 (8).
        write(&mut b, 0xF000, 0x10, 1);
        assert_eq!(b.irqc(), 0x08);
        // 229 hblanks: 8 + 229 = 237 < 238 -> silent.
        for i in 0..229 {
            assert!(
                hb(&b).is_empty(),
                "hblank {i} must stay below the 238 threshold"
            );
        }
        assert_eq!(b.irqc(), 237);
        // 230th: 238 -> IrqBegin(1); IRQa stays set.
        assert_eq!(hb(&b), vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.irqc(), 238);
        assert_eq!(b.irqa(), 0x10);
        // 231st: 239 >= 238 -> IrqBegin again (no saturation/clear).
        assert_eq!(hb(&b), vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.irqc(), 239);
        assert_eq!(b.irqa(), 0x10);

        // A count written above the threshold (0xFD -> 0xFE) fires immediately.
        write(&mut b, 0xF000, 0xF5, 0); // 0xF5 + 4 = 0xF9
        assert_eq!(b.irqc(), 0xF9);
        assert_eq!(hb(&b), vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.irqc(), 0xFA);

        // Writing IRQa = 0 silences the hook again (count stays put).
        write(&mut b, 0xF000, 0x00, 1);
        assert_eq!(hb(&b), Vec::<(u8, u8, u32, u32)>::new());
    }

    #[test]
    fn resync_reapplies_sync_and_reset_is_empty() {
        let mut b = F40::new(spec(222)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x03, 1);
        write(&mut b, 0xA000, 0x0E, 1);
        write(&mut b, 0xB000, 0x01, 1);
        write(&mut b, 0xE002, 0x08, 1);
        write(&mut b, 0x9000, 0x01, 1);

        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        assert_eq!(ops(&plan), sync_ops(&b));
        assert_eq!(ops(&plan).len(), 11);

        use crate::dispatch::MapperBoard;
        let mut plan = Plan::new();
        plan.len = 2;
        MapperBoard::reset(&mut b, &mut plan).unwrap();
        assert_eq!(plan.len, 0, "legacy mapper 222 has no Reset");
    }

    #[test]
    fn unknown_event_kind_is_a_bad_spec() {
        let b = F40::new(spec(222)).unwrap();
        let mut plan = Plan::new();
        assert_eq!(
            b.event_into(99, &mut plan).err(),
            Some(MapperError::BadSpec)
        );
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(222);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let b = F40::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = b.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &222u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        let mut short = [0xAAu8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
