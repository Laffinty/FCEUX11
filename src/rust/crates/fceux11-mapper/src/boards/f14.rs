//! Mapper family origF14 (current generator F12) on the Rust backend
//! (P3 batch 2 worker B).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources: `src/boards/117.cpp`, `src/boards/183.cpp`,
//! `src/boards/tf-1201.cpp`.  Boards: iNES 117 / 183 and UNIF TF1201 -> 608.
//!
//! Every board shares a single 16-byte StrategyA snapshot body.  The per-board
//! state cells mirror the legacy `SFORMAT` registration order and tags byte
//! for byte:
//!
//! * 117: IRQA(1), IRQC(1), IRQL(1), PREG(4), CREG(8), MREG(1);
//! * 183: PRG(4), CHR(8), MIRR(1), IRQC(1), IRQP(1), IRQA(1);
//! * 608: PRG0(1), PRG1(1), MIRR(1), SWAP(1), CHR(8), IRQC(1), IRQP(1),
//!   IRQA(1).
//!
//! All three boards arm an HBlank IRQ hook (`GameHBIRQHook`); the C++ bridge
//! installs it through `F14RustHBlank`, which calls
//! `event_into(EVENT_HBLANK)`.  The legacy 608 write handler samples
//! `g_cpu.scanline_ref() < 240`; the bridge passes that predicate in the
//! existing bus_value byte (1 = < 240, 0 = >= 240).
//!
//! Legacy quirk (608): `StateRegs` registers two chunks (`PRG0` and
//! `PRG1`) that both point at the single `prg0` variable, while the
//! real `prg1` variable is never saved.  This module keeps the two cells
//! mirrored to `prg0` on every write and stores the real `prg1` in an
//! unsaved field; `resync_into` replays the legacy load order (the PRG1
//! chunk is applied after PRG0) before re-syncing.

use crate::core::{MapperError, MapperSpec};
use crate::events::EVENT_HBLANK;
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_P3B_F14_M117_WRITE,
    HANDLER_P3B_F14_M183_WRITE, HANDLER_P3B_F14_UNLTF1201_WRITE,
};
use crate::state_cells::StateCells;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// The only board codes this module owns.
pub const BOARD_M117: u32 = 117;
pub const BOARD_M183: u32 = 183;
pub const BOARD_UNLTF1201: u32 = 608;

/// Mirroring codes (legacy MI_H / MI_V / MI_0 / MI_1).
const MI_H: u32 = 0;
const MI_V: u32 = 1;
const MI_0: u32 = 2;
const MI_1: u32 = 3;

/// FCEU_IQEXT (cart-ext IRQ line).
const IRQ_EXT: u8 = 1;

/// The board variant this context implements.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    M117,
    M183,
    UnlTF1201,
}

/// Whether the ABI spec's board is one this module owns.
pub fn owns_board(board: u32) -> bool {
    matches!(board, BOARD_M117 | BOARD_M183 | BOARD_UNLTF1201)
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

/// Mapper family origF14 state machine.
pub struct F14 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    /// Per-kind cell pointers (unused slots are null):
    /// * M117:    c0 IRQA, c1 IRQC, c2 IRQL, c3 PREG(4), c4 CREG(8), c5 MREG
    /// * M183:    c0 PRG(4), c1 CHR(8), c2 MIRR, c3 IRQC, c4 IRQP, c5 IRQA
    /// * TF1201:  c0 PRG0, c1 PRG1, c2 MIRR, c3 SWAP, c4 CHR(8), c5 IRQC,
    ///            c6 IRQP, c7 IRQA
    c0: *mut u8,
    c1: *mut u8,
    c2: *mut u8,
    c3: *mut u8,
    c4: *mut u8,
    c5: *mut u8,
    c6: *mut u8,
    c7: *mut u8,
    /// Legacy TF1201 `prg1`: never registered with StateRegs, so not a
    /// cell (it does not survive save-states).
    prg1: u8,
}

impl F14 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = match spec.board {
            BOARD_M117 => Kind::M117,
            BOARD_M183 => Kind::M183,
            BOARD_UNLTF1201 => Kind::UnlTF1201,
            _ => return Err(MapperError::BadSpec),
        };
        let mut cells = StateCells::new();
        let null = core::ptr::null_mut();
        let (c0, c1, c2, c3, c4, c5, c6, c7) = match kind {
            Kind::M117 => (
                add_cell(&mut cells, b"IRQA\0", 1)?,
                add_cell(&mut cells, b"IRQC\0", 1)?,
                add_cell(&mut cells, b"IRQL\0", 1)?,
                add_cell(&mut cells, b"PREG\0", 4)?,
                add_cell(&mut cells, b"CREG\0", 8)?,
                add_cell(&mut cells, b"MREG\0", 1)?,
                null,
                null,
            ),
            Kind::M183 => (
                add_cell(&mut cells, b"PRG\0", 4)?,
                add_cell(&mut cells, b"CHR\0", 8)?,
                add_cell(&mut cells, b"MIRR\0", 1)?,
                add_cell(&mut cells, b"IRQC\0", 1)?,
                add_cell(&mut cells, b"IRQP\0", 1)?,
                add_cell(&mut cells, b"IRQA\0", 1)?,
                null,
                null,
            ),
            Kind::UnlTF1201 => (
                add_cell(&mut cells, b"PRG0\0", 1)?,
                add_cell(&mut cells, b"PRG1\0", 1)?,
                add_cell(&mut cells, b"MIRR\0", 1)?,
                add_cell(&mut cells, b"SWAP\0", 1)?,
                add_cell(&mut cells, b"CHR\0", 8)?,
                add_cell(&mut cells, b"IRQC\0", 1)?,
                add_cell(&mut cells, b"IRQP\0", 1)?,
                add_cell(&mut cells, b"IRQA\0", 1)?,
            ),
        };
        Ok(Self {
            spec,
            kind,
            cells,
            c0,
            c1,
            c2,
            c3,
            c4,
            c5,
            c6,
            c7,
            prg1: 0,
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

    /// Legacy 117 Sync(): 4 x setprg8, 8 x setchr1, setmirror(mirror ^ 1).
    fn sync_117(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x8000, rd(self.c3, 0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, rd(self.c3, 1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, rd(self.c3, 2) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, rd(self.c3, 3) as u32)?;
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                rd(self.c4, i) as u32,
            )?;
        }
        emit(plan, OpKind::SetMirror, 0, (rd(self.c5, 0) ^ 1) as u32, 0)?;
        Ok(())
    }

    /// Legacy 183 SyncPrg(): $6000 = prg[3], $8000.. = prg[0..3], $E000 = ~0.
    fn sync_prg_183(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetPrg8, 0, 0x6000, rd(self.c0, 3) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, rd(self.c0, 0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, rd(self.c0, 1) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xC000, rd(self.c0, 2) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        Ok(())
    }

    /// Legacy 183 SyncChr(): 8 x setchr1.
    fn sync_chr_183(&self, plan: &mut Plan) -> Result<(), MapperError> {
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                rd(self.c1, i) as u32,
            )?;
        }
        Ok(())
    }

    /// Legacy 183 SyncMirr(): switch on mirr (0..3).
    fn sync_mirr_183(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let m = match rd(self.c2, 0) {
            0 => MI_V,
            1 => MI_H,
            2 => MI_0,
            _ => MI_1,
        };
        emit(plan, OpKind::SetMirror, 0, m, 0)?;
        Ok(())
    }

    /// Legacy TF1201 `prg0`, mirrored into both PRG0 and PRG1 cells.
    fn prg0(&self) -> u8 {
        rd(self.c0, 0)
    }

    fn set_prg0(&self, v: u8) {
        wr(self.c0, 0, v);
        wr(self.c1, 0, v);
    }

    /// Legacy TF1201 SyncPrg(): swap & 3 selects which window holds ~1.
    fn sync_prg_608(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let p0 = self.prg0() as u32;
        if (rd(self.c3, 0) & 3) != 0 {
            emit(plan, OpKind::SetPrg8, 0, 0x8000, !1u32)?;
            emit(plan, OpKind::SetPrg8, 0, 0xC000, p0)?;
        } else {
            emit(plan, OpKind::SetPrg8, 0, 0x8000, p0)?;
            emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
        }
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.prg1 as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
        Ok(())
    }

    /// Legacy TF1201 SyncChr(): 8 x setchr1 + setmirror(mirr ^ 1).
    fn sync_chr_608(&self, plan: &mut Plan) -> Result<(), MapperError> {
        for i in 0..8usize {
            emit(
                plan,
                OpKind::SetChr1,
                0,
                (i as u32) << 10,
                rd(self.c4, i) as u32,
            )?;
        }
        emit(plan, OpKind::SetMirror, 0, (rd(self.c2, 0) ^ 1) as u32, 0)?;
        Ok(())
    }

    /// Legacy Power() in source order.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M117 => {
                wr(self.c3, 0, 0xFC);
                wr(self.c3, 1, 0xFD);
                wr(self.c3, 2, 0xFE);
                wr(self.c3, 3, 0xFF);
                self.sync_117(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F14_M117_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::M183 => {
                wr(self.c5, 0, 0);
                wr(self.c4, 0, 0);
                wr(self.c3, 0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F14_M183_WRITE,
                    0x6000,
                    0xFFFF,
                )?;
                self.sync_prg_183(plan)?;
                self.sync_chr_183(plan)?;
            }
            Kind::UnlTF1201 => {
                wr(self.c6, 0, 0);
                wr(self.c5, 0, 0);
                wr(self.c7, 0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3B_F14_UNLTF1201_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                self.sync_prg_608(plan)?;
                self.sync_chr_608(plan)?;
            }
        }
        Ok(())
    }

    /// Legacy write handlers; `bus_value` is 1 when the legacy scanline
    /// was < 240 (only the 608 $F001/$F003 case consumes it).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M117 => {
                if addr < 0x8004 {
                    wr(self.c3, (addr & 3) as usize, val);
                    self.sync_117(plan)?;
                } else if (0xA000..=0xA007).contains(&addr) {
                    wr(self.c4, (addr & 7) as usize, val);
                    self.sync_117(plan)?;
                } else {
                    match addr {
                        0xC001 => wr(self.c2, 0, val),
                        0xC003 => {
                            let latch = rd(self.c2, 0);
                            wr(self.c1, 0, latch);
                            let a = rd(self.c0, 0) | 2;
                            wr(self.c0, 0, a);
                        }
                        0xE000 => {
                            let a = (rd(self.c0, 0) & !1) | (val & 1);
                            wr(self.c0, 0, a);
                            emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                        }
                        0xC002 => {
                            emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                        }
                        0xD000 => wr(self.c5, 0, val & 1),
                        _ => {}
                    }
                }
            }
            Kind::M183 => {
                let masked = addr & 0xF80C;
                if (addr & 0xF800) == 0x6800 {
                    wr(self.c0, 3, (addr & 0x3F) as u8);
                    self.sync_prg_183(plan)?;
                } else if (0xB000..=0xE00C).contains(&masked) {
                    let index = (((addr >> 11).wrapping_sub(6)) | (addr >> 3)) & 7;
                    let shift = addr & 4;
                    let cur = rd(self.c1, index as usize);
                    let v = (cur & (0xF0u8 >> shift)) | ((val & 0x0F) << shift);
                    wr(self.c1, index as usize, v);
                    self.sync_chr_183(plan)?;
                } else {
                    match masked {
                        0x8800 => {
                            wr(self.c0, 0, val);
                            self.sync_prg_183(plan)?;
                        }
                        0xA800 => {
                            wr(self.c0, 1, val);
                            self.sync_prg_183(plan)?;
                        }
                        0xA000 => {
                            wr(self.c0, 2, val);
                            self.sync_prg_183(plan)?;
                        }
                        0x9800 => {
                            wr(self.c2, 0, val & 3);
                            self.sync_mirr_183(plan)?;
                        }
                        0xF000 => {
                            let c = rd(self.c3, 0);
                            wr(self.c3, 0, (c & 0xF0) | (val & 0x0F));
                        }
                        0xF004 => {
                            let c = rd(self.c3, 0);
                            wr(self.c3, 0, (c & 0x0F) | ((val & 0x0F) << 4));
                        }
                        0xF008 => {
                            wr(self.c5, 0, val);
                            if val == 0 {
                                wr(self.c4, 0, 0);
                            }
                            emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                        }
                        0xF00C => wr(self.c4, 0, 16),
                        _ => {}
                    }
                }
            }
            Kind::UnlTF1201 => {
                let a = (addr & 0xF003) | ((addr & 0xC) >> 2);
                if (0xB000..=0xE003).contains(&a) {
                    let index = (((a >> 11).wrapping_sub(6)) | (a & 1)) & 7;
                    let sar = (a & 2) << 1;
                    let cur = rd(self.c4, index as usize);
                    let v = (cur & (0xF0u8 >> sar)) | ((val & 0x0F) << sar);
                    wr(self.c4, index as usize, v);
                    self.sync_chr_608(plan)?;
                } else {
                    match a & 0xF003 {
                        0x8000 => {
                            self.set_prg0(val);
                            self.sync_prg_608(plan)?;
                        }
                        0xA000 => {
                            self.prg1 = val;
                            self.sync_prg_608(plan)?;
                        }
                        0x9000 => {
                            wr(self.c2, 0, val & 1);
                            self.sync_chr_608(plan)?;
                        }
                        0x9001 => {
                            wr(self.c3, 0, val & 3);
                            self.sync_prg_608(plan)?;
                        }
                        0xF000 => {
                            let c = rd(self.c5, 0);
                            wr(self.c5, 0, (c & 0xF0) | (val & 0x0F));
                        }
                        0xF002 => {
                            let c = rd(self.c5, 0);
                            wr(self.c5, 0, (c & 0x0F) | ((val & 0x0F) << 4));
                        }
                        0xF001 | 0xF003 => {
                            wr(self.c7, 0, val & 2);
                            emit(plan, OpKind::IrqEnd, IRQ_EXT, 0, 0)?;
                            if bus_value != 0 {
                                let c = rd(self.c5, 0).wrapping_sub(8);
                                wr(self.c5, 0, c);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    /// Legacy HBlank IRQ hooks (GameHBIRQHook).
    pub fn event_into(&self, kind: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match kind {
            EVENT_HBLANK => {
                match self.kind {
                    Kind::M117 => {
                        // if (IRQa == 3 && IRQCount) { IRQCount--; if
                        // (!IRQCount) { IRQa &= 1; IRQBegin; } }
                        if rd(self.c0, 0) == 3 && rd(self.c1, 0) != 0 {
                            let c = rd(self.c1, 0) - 1;
                            wr(self.c1, 0, c);
                            if c == 0 {
                                let a = rd(self.c0, 0) & 1;
                                wr(self.c0, 0, a);
                                emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                            }
                        }
                    }
                    Kind::M183 => {
                        // if (IRQa) { IRQCount++; if ((IRQCount - IRQPre) ==
                        // 238) IRQBegin; }
                        if rd(self.c5, 0) != 0 {
                            let c = rd(self.c3, 0).wrapping_add(1);
                            wr(self.c3, 0, c);
                            if (c as i32) - (rd(self.c4, 0) as i32) == 238 {
                                emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                            }
                        }
                    }
                    Kind::UnlTF1201 => {
                        // if (IRQa) { IRQCount++; if (IRQCount == 237)
                        // IRQBegin; }
                        if rd(self.c7, 0) != 0 {
                            let c = rd(self.c5, 0).wrapping_add(1);
                            wr(self.c5, 0, c);
                            if c == 237 {
                                emit(plan, OpKind::IrqBegin, IRQ_EXT, 0, 0)?;
                            }
                        }
                    }
                }
                Ok(())
            }
            _ => Err(MapperError::BadSpec),
        }
    }

    /// None of the three legacy boards installs a Reset callback.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy StateRestore().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::M117 => self.sync_117(plan),
            Kind::M183 => {
                self.sync_prg_183(plan)?;
                self.sync_chr_183(plan)?;
                self.sync_mirr_183(plan)
            }
            Kind::UnlTF1201 => {
                // Legacy load order: the PRG1 chunk is bound to prg0, so it
                // overwrites the PRG0 chunk; replay that order.
                let last = rd(self.c1, 0);
                self.set_prg0(last);
                self.sync_prg_608(plan)?;
                self.sync_chr_608(plan)
            }
        }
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
            prg_kb: 2048,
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

    fn power(b: &mut F14) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F14, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn write_bus(b: &mut F14, addr: u32, val: u8, bus: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, bus, &mut plan).unwrap();
        ops(&plan)
    }

    fn reset(b: &mut F14) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F14) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn hblank(b: &F14) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.event_into(EVENT_HBLANK, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_the_origf14_boards() {
        for board in [117u32, 183, 608] {
            assert!(owns_board(board), "F14 must own board {board}");
        }
        for board in [0u32, 2, 28, 31, 132, 222, 235, 471, 605, 606, 607] {
            assert!(!owns_board(board), "board {board} must not be owned by F14");
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        for board in [0u32, 2, 28, 31, 222, 235, 471, 605] {
            assert_eq!(F14::new(spec(board)).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn kinds_match_the_board_codes() {
        assert_eq!(F14::new(spec(117)).unwrap().kind(), Kind::M117);
        assert_eq!(F14::new(spec(183)).unwrap().kind(), Kind::M183);
        assert_eq!(F14::new(spec(608)).unwrap().kind(), Kind::UnlTF1201);
    }

    #[test]
    fn cells_match_the_legacy_state_regs_order() {
        let cases: &[(u32, &[(&[u8], usize)])] = &[
            (
                117,
                &[
                    (b"IRQA\0", 1),
                    (b"IRQC\0", 1),
                    (b"IRQL\0", 1),
                    (b"PREG\0", 4),
                    (b"CREG\0", 8),
                    (b"MREG\0", 1),
                ],
            ),
            (
                183,
                &[
                    (b"PRG\0", 4),
                    (b"CHR\0", 8),
                    (b"MIRR\0", 1),
                    (b"IRQC\0", 1),
                    (b"IRQP\0", 1),
                    (b"IRQA\0", 1),
                ],
            ),
            (
                608,
                &[
                    (b"PRG0\0", 1),
                    (b"PRG1\0", 1),
                    (b"MIRR\0", 1),
                    (b"SWAP\0", 1),
                    (b"CHR\0", 8),
                    (b"IRQC\0", 1),
                    (b"IRQP\0", 1),
                    (b"IRQA\0", 1),
                ],
            ),
        ];
        for (board, want) in cases {
            let b = F14::new(spec(*board)).unwrap();
            assert_eq!(b.cells.len(), want.len(), "board {board} cell count");
            for (i, (tag, len)) in want.iter().enumerate() {
                assert_eq!(b.cells.tag_at(i), Some(*tag), "board {board} tag {i}");
                assert_eq!(b.cells.len_at(i), Some(*len as u32), "board {board} len {i}");
            }
        }
    }

    #[test]
    fn m117_power_sets_the_preg_table_and_installs_after_sync() {
        let mut b = F14::new(spec(117)).unwrap();
        let pw = power(&mut b);
        let mut want = Vec::new();
        for (i, bank) in [0xFCu32, 0xFD, 0xFE, 0xFF].iter().enumerate() {
            want.push((OpKind::SetPrg8 as u8, 0, 0x8000 + 0x2000 * i as u32, *bank));
        }
        for i in 0..8u32 {
            want.push((OpKind::SetChr1 as u8, 0, i << 10, 0));
        }
        want.push((OpKind::SetMirror as u8, 0, 1, 0));
        want.push((OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF));
        want.push((OpKind::InstallWrite as u8, HANDLER_P3B_F14_M117_WRITE, 0x8000, 0xFFFF));
        assert_eq!(pw, want);
        assert_eq!(pw.len(), 15);
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p.add(1) }), Some(0xFD));
    }

    #[test]
    fn m117_register_writes_and_irq_cases() {
        let mut b = F14::new(spec(117)).unwrap();
        power(&mut b);
        // PRG write -> full Sync (13 ops).
        let g = write(&mut b, 0x8001, 0x12);
        assert_eq!(g.len(), 13);
        assert_eq!(g[1], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x12));
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p.add(1) }), Some(0x12));
        // CHR write -> full Sync, CREG[3] = V.
        let g = write(&mut b, 0xA003, 0x56);
        assert_eq!(g.len(), 13);
        assert_eq!(g[7], (OpKind::SetChr1 as u8, 0, 0x0C00, 0x56));
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p.add(3) }), Some(0x56));
        // Latch / count / mirror writes emit nothing.
        assert_eq!(write(&mut b, 0xC001, 0x07), Vec::new());
        assert_eq!(b.cells.ptr_at(2).map(|p| unsafe { *p }), Some(0x07));
        assert_eq!(write(&mut b, 0xC003, 0x00), Vec::new());
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x07));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(2));
        assert_eq!(write(&mut b, 0xD000, 0x01), Vec::new());
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(1));
        // Mirror change shows up on the next sync.
        let g = resync(&b);
        assert_eq!(g[12], (OpKind::SetMirror as u8, 0, 0, 0));
        // IRQ end / acknowledge cases.
        assert_eq!(
            write(&mut b, 0xC002, 0x00),
            vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(
            write(&mut b, 0xE000, 0x01),
            vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(3));
        assert_eq!(
            write(&mut b, 0xE000, 0x00),
            vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(2));
        assert_eq!(write(&mut b, 0xB000, 0x00), Vec::new());
    }

    #[test]
    fn m117_hblank_decrements_only_when_armed_with_bit0_set() {
        let mut b = F14::new(spec(117)).unwrap();
        power(&mut b);
        // IRQa = 0: HBlank is a no-op.
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0));
        write(&mut b, 0xC001, 0x02); // IRQL = 2
        write(&mut b, 0xC003, 0x00); // IRQC = 2, IRQA = 2
        // IRQa != 3 (bit0 clear): HBlank still does nothing.
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(2));
        write(&mut b, 0xE000, 0x01); // IRQA = 3
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(1));
        assert_eq!(
            hblank(&b),
            vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0));
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(1));
        // Disarmed now.
        assert_eq!(hblank(&b), Vec::new());
    }

    #[test]
    fn m183_power_installs_and_syncs_prg_and_chr_only() {
        let mut b = F14::new(spec(183)).unwrap();
        let pw = power(&mut b);
        let mut want = vec![
            (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
            (OpKind::InstallWrite as u8, HANDLER_P3B_F14_M183_WRITE, 0x6000, 0xFFFF),
            (OpKind::SetPrg8 as u8, 0, 0x6000, 0),
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0),
            (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
        ];
        for i in 0..8u32 {
            want.push((OpKind::SetChr1 as u8, 0, i << 10, 0));
        }
        assert_eq!(pw, want);
        assert_eq!(pw.len(), 15);
        // Legacy M183Power has no SyncMirr.
    }

    #[test]
    fn m183_prg_mirror_writes_and_resync_order() {
        let mut b = F14::new(spec(183)).unwrap();
        power(&mut b);
        let g = write(&mut b, 0x6805, 0x99);
        assert_eq!(
            g,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x6000, 5),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
            ]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p.add(3) }), Some(5));
        let g = write(&mut b, 0x8800, 0x11);
        assert_eq!(g[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11));
        let g = write(&mut b, 0xA800, 0x22);
        assert_eq!(g[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22));
        let g = write(&mut b, 0xA000, 0x33);
        assert_eq!(g[3], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33));
        // Mirror table: 0 -> MI_V(1), 1 -> MI_H(0), 2 -> MI_0(2), 3 -> MI_1(3).
        for (v, want) in [(0u8, 1u32), (1, 0), (2, 2), (3, 3)] {
            let g = write(&mut b, 0x9800, v);
            assert_eq!(g, vec![(OpKind::SetMirror as u8, 0, want, 0)]);
        }
        // Resync: SyncPrg + SyncChr + SyncMirr (14 ops).
        let g = resync(&b);
        assert_eq!(g.len(), 14);
        assert_eq!(g[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 5));
        assert_eq!(g[1], (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11));
        assert_eq!(g[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22));
        assert_eq!(g[3], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x33));
        assert_eq!(g[4], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        assert_eq!(g[13], (OpKind::SetMirror as u8, 0, 3, 0));
    }

    #[test]
    fn m183_chr_nibble_writes_and_preservation() {
        let mut b = F14::new(spec(183)).unwrap();
        power(&mut b);
        // A = 0xB000 -> index 0, low nibble.
        let g = write(&mut b, 0xB000, 0x12);
        assert_eq!(g.len(), 8);
        assert_eq!(g[0], (OpKind::SetChr1 as u8, 0, 0, 0x02));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x02));
        // A = 0xB004 -> index 0, high nibble; low nibble stays 0x02.
        let g = write(&mut b, 0xB004, 0x34);
        assert_eq!(g[0], (OpKind::SetChr1 as u8, 0, 0, 0x42));
        // A = 0xB008 -> index 1, low nibble.
        let g = write(&mut b, 0xB008, 0x0A);
        assert_eq!(g[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x0A));
        // A = 0xB00C -> index 1, high nibble.
        let g = write(&mut b, 0xB00C, 0x05);
        assert_eq!(g[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x5A));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p.add(1) }), Some(0x5A));
    }

    #[test]
    fn m183_irq_counter_and_hblank_threshold() {
        let mut b = F14::new(spec(183)).unwrap();
        power(&mut b);
        // IRQa = 0: no counting.
        assert_eq!(write(&mut b, 0xF000, 0x05), Vec::new());
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0x05));
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0x05));
        // $F004 sets the high nibble without disturbing the low one.
        assert_eq!(write(&mut b, 0xF004, 0x0A), Vec::new());
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0xA5));
        assert_eq!(write(&mut b, 0xF000, 0x03), Vec::new());
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0xA3));
        // $F00C sets IRQPre = 16.
        assert_eq!(write(&mut b, 0xF00C, 0x00), Vec::new());
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p }), Some(16));
        // $F008 latches IRQa and emits IRQEnd; V != 0 keeps IRQPre.
        assert_eq!(
            write(&mut b, 0xF008, 0x01),
            vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(1));
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p }), Some(16));
        // count - 16 == 238 at count = 254: set 0xFD then one HBlank.
        write(&mut b, 0xF000, 0x0D);
        write(&mut b, 0xF004, 0x0F);
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(0xFD));
        assert_eq!(
            hblank(&b),
            vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(254));
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(1));
        // Negative difference (count < IRQPre) does not trigger.
        write(&mut b, 0xF000, 0x01);
        write(&mut b, 0xF004, 0x00);
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(1));
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(2));
        // $F008 with V=0 clears IRQa and IRQPre.
        assert_eq!(
            write(&mut b, 0xF008, 0x00),
            vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0));
        assert_eq!(b.cells.ptr_at(4).map(|p| unsafe { *p }), Some(0));
    }

    #[test]
    fn m608_power_installs_and_syncs_prg_and_chr() {
        let mut b = F14::new(spec(608)).unwrap();
        let pw = power(&mut b);
        let mut want = vec![
            (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
            (OpKind::InstallWrite as u8, HANDLER_P3B_F14_UNLTF1201_WRITE, 0x8000, 0xFFFF),
            (OpKind::SetPrg8 as u8, 0, 0x8000, 0),
            (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE),
            (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
            (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
        ];
        for i in 0..8u32 {
            want.push((OpKind::SetChr1 as u8, 0, i << 10, 0));
        }
        want.push((OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(pw, want);
        assert_eq!(pw.len(), 15);
    }

    #[test]
    fn m608_prg_writes_mirror_both_cells_and_swap_branch() {
        let mut b = F14::new(spec(608)).unwrap();
        power(&mut b);
        // $8000 -> prg0 and both PRG0/PRG1 cells.
        let g = write(&mut b, 0x8000, 0x10);
        assert_eq!(
            g,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x10),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
            ]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(0x10));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x10));
        // $A000 -> the unsaved prg1; only the $A000 window changes.
        let g = write(&mut b, 0xA000, 0x22);
        assert_eq!(
            g,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x10),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0xFFFF_FFFE),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
            ]
        );
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(0x10));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x10));
        // $9001 swap != 0 puts the fixed bank at $8000 and prg0 at $C000.
        let g = write(&mut b, 0x9001, 0x01);
        assert_eq!(
            g,
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xFFFF_FFFE),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0x10),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF),
            ]
        );
        assert_eq!(b.cells.ptr_at(3).map(|p| unsafe { *p }), Some(1));
        // $9000 mirror -> SyncChr carries setmirror(mirr ^ 1).
        let g = write(&mut b, 0x9000, 0x01);
        assert_eq!(g.len(), 9);
        assert_eq!(g[8], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(b.cells.ptr_at(2).map(|p| unsafe { *p }), Some(1));
    }

    #[test]
    fn m608_chr_nibbles_scanline_irq_write_and_hblank() {
        let mut b = F14::new(spec(608)).unwrap();
        power(&mut b);
        // A = 0xB000 -> transform leaves 0xB000; ind 0; sar 0.
        let g = write(&mut b, 0xB000, 0x12);
        assert_eq!(g.len(), 9);
        assert_eq!(g[0], (OpKind::SetChr1 as u8, 0, 0, 0x02));
        // A = 0xB002 -> ind 0, sar 4: high nibble, low nibble kept.
        let g = write(&mut b, 0xB002, 0x34);
        assert_eq!(g[0], (OpKind::SetChr1 as u8, 0, 0, 0x42));
        // A = 0xB001 -> ind 1, sar 0.
        let g = write(&mut b, 0xB001, 0x0A);
        assert_eq!(g[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x0A));
        // A = 0xB003 -> ind 1, sar 4.
        let g = write(&mut b, 0xB003, 0x05);
        assert_eq!(g[1], (OpKind::SetChr1 as u8, 0, 0x0400, 0x5A));

        // $F000 / $F002 nibble writes, no ops.
        assert_eq!(write(&mut b, 0xF000, 0x05), Vec::new());
        assert_eq!(write(&mut b, 0xF002, 0x0A), Vec::new());
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xA5));

        // $F001/$F003: IRQa = V & 2; IRQEnd; scanline < 240 subtracts 8.
        let g = write_bus(&mut b, 0xF001, 0x02, 1);
        assert_eq!(g, vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.cells.ptr_at(7).map(|p| unsafe { *p }), Some(0x02));
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0x9D));
        // Scanline >= 240 (bus_value 0): no subtraction.
        let g = write_bus(&mut b, 0xF003, 0x00, 0);
        assert_eq!(g, vec![(OpKind::IrqEnd as u8, IRQ_EXT, 0, 0)]);
        assert_eq!(b.cells.ptr_at(7).map(|p| unsafe { *p }), Some(0x00));
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0x9D));
        // Wrapping subtraction: 0x04 - 8 = 0xFC.
        write(&mut b, 0xF000, 0x04);
        write(&mut b, 0xF002, 0x00);
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0x04));
        write_bus(&mut b, 0xF001, 0x02, 1);
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xFC));
        assert_eq!(b.cells.ptr_at(7).map(|p| unsafe { *p }), Some(0x02));

        // HBlank: IRQa = 2, count 0xEB -> 0xEC (silent) -> 0xED (237) fires.
        write(&mut b, 0xF000, 0x0B);
        write(&mut b, 0xF002, 0x0E);
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xEB));
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xEC));
        assert_eq!(
            hblank(&b),
            vec![(OpKind::IrqBegin as u8, IRQ_EXT, 0, 0)]
        );
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xED));
        assert_eq!(b.cells.ptr_at(7).map(|p| unsafe { *p }), Some(0x02));
        // 238 does not retrigger (legacy is `== 237`, not >=).
        assert_eq!(hblank(&b), Vec::new());
        assert_eq!(b.cells.ptr_at(5).map(|p| unsafe { *p }), Some(0xEE));
    }

    #[test]
    fn m608_resync_syncs_prg_then_chr_with_prg1_chunk_replay() {
        let mut b = F14::new(spec(608)).unwrap();
        power(&mut b);
        write(&mut b, 0x8000, 0x10);
        write(&mut b, 0xA000, 0x22);
        write(&mut b, 0x9001, 0x02);
        write(&mut b, 0x9000, 0x01);
        // Legacy cell quirk: both PRG0 and PRG1 chunks hold prg0.
        assert_eq!(b.cells.ptr_at(0).map(|p| unsafe { *p }), Some(0x10));
        assert_eq!(b.cells.ptr_at(1).map(|p| unsafe { *p }), Some(0x10));
        let g = resync(&b);
        assert_eq!(g.len(), 13);
        assert_eq!(g[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 0xFFFF_FFFE));
        assert_eq!(g[1], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x10));
        assert_eq!(g[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22));
        assert_eq!(g[3], (OpKind::SetPrg8 as u8, 0, 0xE000, 0xFFFF_FFFF));
        assert_eq!(g[12], (OpKind::SetMirror as u8, 0, 0, 0));
    }

    #[test]
    fn reset_is_empty_for_all_three_boards() {
        for board in [117u32, 183, 608] {
            let mut b = F14::new(spec(board)).unwrap();
            power(&mut b);
            assert_eq!(reset(&mut b), Vec::new(), "board {board} has no legacy Reset");
        }
    }

    #[test]
    fn unknown_event_kind_is_a_bad_spec() {
        for board in [117u32, 183, 608] {
            let b = F14::new(spec(board)).unwrap();
            let mut plan = Plan::new();
            assert_eq!(b.event_into(99, &mut plan).err(), Some(MapperError::BadSpec));
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(117);
        s.mapper_number = 117;
        s.mirror = 2;
        s.wram_size_hdr = 0;
        s.bat_wram_hdr = 8192;
        let b = F14::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut dst).unwrap(), 16);
        assert_eq!(&dst[0..4], &117u32.to_le_bytes());
        assert_eq!(&dst[4..8], &2u32.to_le_bytes());
        assert_eq!(&dst[8..12], &0u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());
        let mut short = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
    }
}
