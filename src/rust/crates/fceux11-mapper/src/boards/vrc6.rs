//! vrc6 — the Konami VRC6 (mapper 24) as a pure state machine (P2-2 pilot).
//!
//! Legacy source: `src/boards/vrc6.cpp` (mapper 24 branch of the shared
//! 24 / 26 file; mapper 26 stays on the legacy path).  Everything the mapper
//! and the chip do lives here:
//!
//! * `Sync` — the bank / mirror sync (op 3 / 1 / 5 / 8);
//! * `VRC6Write` + `VRC6SW` — the write handler (id 112);
//! * `VRC6IRQHook` — the per-instruction CPU tick;
//! * `Vrc6Audio` — the six-channel synthesis (two pulse + saw) in both the
//!   LQ (`Wave[v >> 4]`) and the HQ (`WaveHi[v]`) domains;
//! * the 11 ex-state chunks and the 28-byte mapper-state body.
//!
//! # Parity notes (read before changing anything)
//!
//! * **Cells are the live state, not a mirror.**  Every register lives in a
//!   [`StateCells`] cell (the savestate loader writes straight through the
//!   cell pointer), so the board reads / writes the cells directly, exactly
//!   the way legacy addresses its file-scope globals.  The chunk ORDER is
//!   legacy's: `VRC6_ESI` runs before `AddExState(&StateRegs)`, so the
//!   audio chunks `PSG1`, `PSG2` come first, then the nine mapper chunks
//!   `PRG`, `CHR`, `MIRR`, `IRQA`, `IRQD`, `IRQL`, `IRQC`, `CYCC`,
//!   `IRQM`.  `IRQCount` / `CycleCount` are `int32` little-endian in the
//!   4-byte cells (host byte order on the shipped x86_64 builds; the golden
//!   bodies pin the byte order).
//! * **No `CheatRam` op.**  Mapper 24 has `WRAMSIZE = 0` / `WRAM = null`,
//!   so legacy `FCEU_CheatAddRAM(0, 0x6000, nullptr)` is a no-op (`s <= 0`
//!   early return).  Emitting op 13 with a null WRAM would be a hard error
//!   in the executor, so the mapper emits nothing.
//! * **The audio clock arrives through rev 7.**  `soundtsinc` and
//!   `nesincsize` are stored by [`Vrc6::audio_set_clock`], which the C++
//!   adapter calls before every `fill` / `hi_fill`.
//! * **LQ end vs residuals.**  The LQ entry's slice length is the frame's
//!   sample-end `end = (SOUNDTS << 16) / soundtsinc`.  Legacy
//!   `Vrc6Audio::fill(count)` sets `cvbc_[x] = count` (= `end & 0xF`) after
//!   filling, while a mid-frame `VRC6SW` refresh (`run_sfun`) calls
//!   `do_sqv` / `do_sawv` directly, leaving `cvbc_[x] = end` (the full
//!   16.16 position).  The board reproduces both: [`Vrc6::write`] records
//!   that an audio register was written (`midframe_flush`), and the next
//!   [`Vrc6::audio_fill`] — the bridge's post-write refresh — keeps the
//!   cursor at `end`; the frame-end call leaves the `end & 0xF` residual.
//!   The post-write refresh flushes all three voices; because a voice whose
//!   register did not change advances deterministically, splitting its fill
//!   at `end` is sample-identical to legacy's one-shot frame fill.
//! * **HQ domain is cycles.**  `audio_hi_fill`'s slice length is
//!   `SOUNDTS` (not the 16.16 `end`); `audio_hi_sync(ts)` hands the
//!   filter carry `left` straight into the three cursors.
//! * **The 28-byte mapper-state body** mirrors legacy
//!   `Vrc6Cart::save_mapper_state`: `prg[2], chr[8], mirr, IRQA, IRQD,
//!   IRQL, IRQCount(i32 LE), CycleCount(i32 LE), IRQMode, is26(=0),
//!   WRAMSIZE(u32 LE = 0)`.

use crate::core::MapperError;
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW, HANDLER_VRC6_WRITE,
};
use crate::state_cells::StateCells;

/// Length of the mapper-state body (legacy `Vrc6Cart::save_mapper_state`).
pub const STATE_LEN: usize = 28;
/// Number of ex-state chunks (legacy PSG1, PSG2 + the nine StateRegs).
pub const CELL_COUNT: usize = 11;

/// `FCEU_IQEXT` (x6502.h) — the IRQ source mask `X6502_IRQEnd` takes.
const IQ_EXT: u8 = 1;

/// `MI_V` = `MirrorMode::Vertical` = 1 (cart_class.h:90).
const MI_V: u32 = 1;
/// `MI_H` = `MirrorMode::Horizontal` = 0 (cart_class.h:89).
const MI_H: u32 = 0;
/// `MI_0` = `MirrorMode::Mode0` = 2.
const MI_0: u32 = 2;
/// `MI_1` = `MirrorMode::Mode1` = 3.
const MI_1: u32 = 3;

/// Legacy `Sync()` mirror switch: `mirr & 3` -> `setmirror` argument.
const MIRROR_MODES: [u32; 4] = [MI_V, MI_H, MI_0, MI_1];

/// Number of ops `power()` emits: 12 sync ops + 3 handler install ops.
pub const POWER_OP_COUNT: usize = 15;

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer passed here came from a StateCells buffer owned
    // by the same Vrc6 and never freed before it; cell buffers never move.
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

/// The Konami VRC6 (mapper 24) state machine.
pub struct Vrc6 {
    cells: StateCells,
    // Pointers into the StateCells buffers (stable for the context lifetime),
    // in legacy ex-state registration order.
    psg1: *mut u8,
    psg2: *mut u8,
    prg: *mut u8,
    chr: *mut u8,
    mirr: *mut u8,
    irqa: *mut u8,
    irqd: *mut u8,
    irql: *mut u8,
    irqc: *mut u8,
    cycc: *mut u8,
    irqm: *mut u8,

    // ---- audio runtime state (never part of a savestate) ----
    cvbc: [i32; 3],
    vcount: [i32; 3],
    dcount: [i32; 2],
    /// LQ saw-channel persistent state (`lq_saw*_`, legacy file statics).
    lq_saw1phaseacc: i32,
    lq_saw_b3: u8,
    lq_saw_phaseacc: i32,
    lq_saw_duff: u32,
    /// HQ saw-channel persistent state (`hq_saw*_`).
    hq_saw_b3: u8,
    hq_saw_phaseacc: i32,
    /// Rev-7 clock fields, written by `audio_set_clock`.
    soundtsinc: u32,
    nesincsize: i32,
    /// Set by an audio-register write; tells the next `audio_fill` that it
    /// is legacy `VRC6SW -> run_sfun` (cursor stays at `end`) rather than
    /// the frame-end `fill(count)` (cursor becomes `end & 0xF`).
    midframe_flush: bool,
}

impl Vrc6 {
    /// Create the mapper-24 cartridge: 11 zero-initialised cells in legacy
    /// registration order plus the zeroed audio runtime state.
    pub fn new() -> Self {
        Self::try_new().expect("vrc6: 11 cells always fit in MAX_CELLS (24)")
    }

    fn try_new() -> Result<Self, MapperError> {
        let mut cells = StateCells::new();
        // VRC6_ESI() -> Vrc6Audio::region_changed() runs BEFORE
        // AddExState(&StateRegs), so the two audio chunks come first.
        let psg1 = add_cell(&mut cells, b"PSG1\0", 8)?;
        let psg2 = add_cell(&mut cells, b"PSG2\0", 4)?;
        let prg = add_cell(&mut cells, b"PRG\0", 2)?;
        let chr = add_cell(&mut cells, b"CHR\0", 8)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        let irqd = add_cell(&mut cells, b"IRQD\0", 1)?;
        let irql = add_cell(&mut cells, b"IRQL\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 4)?;
        let cycc = add_cell(&mut cells, b"CYCC\0", 4)?;
        let irqm = add_cell(&mut cells, b"IRQM\0", 1)?;
        let mut v = Self {
            cells,
            psg1,
            psg2,
            prg,
            chr,
            mirr,
            irqa,
            irqd,
            irql,
            irqc,
            cycc,
            irqm,
            cvbc: [0; 3],
            vcount: [0; 3],
            dcount: [0; 2],
            lq_saw1phaseacc: 0,
            lq_saw_b3: 0,
            lq_saw_phaseacc: 0,
            lq_saw_duff: 0,
            hq_saw_b3: 0,
            hq_saw_phaseacc: 0,
            soundtsinc: 0,
            nesincsize: 0,
            midframe_flush: false,
        };
        // Legacy constructor also runs full_reset() (all zero already).
        v.full_reset();
        Ok(v)
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Legacy `full_reset()`: zero the PSG registers and every runtime
    /// counter / accumulator.  The rev-7 clock fields are engine numbers and
    /// are deliberately left alone (legacy reads the globals, not chip state).
    fn full_reset(&mut self) {
        for i in 0..8 {
            wr(self.psg1.wrapping_add(i), 0);
        }
        for i in 0..4 {
            wr(self.psg2.wrapping_add(i), 0);
        }
        self.cvbc = [0; 3];
        self.vcount = [0; 3];
        self.dcount = [0; 2];
        self.lq_saw1phaseacc = 0;
        self.lq_saw_b3 = 0;
        self.lq_saw_phaseacc = 0;
        self.lq_saw_duff = 0;
        self.hq_saw_b3 = 0;
        self.hq_saw_phaseacc = 0;
        self.midframe_flush = false;
    }

    // ---- cell accessors ---------------------------------------------------

    fn prg(&self, i: usize) -> u8 {
        rd(self.prg.wrapping_add(i))
    }
    fn set_prg(&mut self, i: usize, v: u8) {
        wr(self.prg.wrapping_add(i), v);
    }
    fn chr(&self, i: usize) -> u8 {
        rd(self.chr.wrapping_add(i))
    }
    fn set_chr(&mut self, i: usize, v: u8) {
        wr(self.chr.wrapping_add(i), v);
    }
    fn mirr(&self) -> u8 {
        rd(self.mirr)
    }
    fn set_mirr(&mut self, v: u8) {
        wr(self.mirr, v);
    }
    fn irqa(&self) -> u8 {
        rd(self.irqa)
    }
    fn set_irqa(&mut self, v: u8) {
        wr(self.irqa, v);
    }
    fn irqd(&self) -> u8 {
        rd(self.irqd)
    }
    fn set_irqd(&mut self, v: u8) {
        wr(self.irqd, v);
    }
    fn irlatch(&self) -> u8 {
        rd(self.irql)
    }
    fn set_irlatch(&mut self, v: u8) {
        wr(self.irql, v);
    }
    fn irmode(&self) -> u8 {
        rd(self.irqm)
    }
    fn set_irmode(&mut self, v: u8) {
        wr(self.irqm, v);
    }
    fn irq_count(&self) -> i32 {
        let mut b = [0u8; 4];
        for (i, slot) in b.iter_mut().enumerate() {
            *slot = rd(self.irqc.wrapping_add(i));
        }
        i32::from_le_bytes(b)
    }
    fn set_irq_count(&mut self, v: i32) {
        let b = v.to_le_bytes();
        for (i, byte) in b.iter().enumerate() {
            wr(self.irqc.wrapping_add(i), *byte);
        }
    }
    fn cycle_count(&self) -> i32 {
        let mut b = [0u8; 4];
        for (i, slot) in b.iter_mut().enumerate() {
            *slot = rd(self.cycc.wrapping_add(i));
        }
        i32::from_le_bytes(b)
    }
    fn set_cycle_count(&mut self, v: i32) {
        let b = v.to_le_bytes();
        for (i, byte) in b.iter().enumerate() {
            wr(self.cycc.wrapping_add(i), *byte);
        }
    }
    fn psg1(&self, i: usize) -> u8 {
        rd(self.psg1.wrapping_add(i))
    }
    fn set_psg1(&mut self, i: usize, v: u8) {
        wr(self.psg1.wrapping_add(i), v);
    }
    fn psg2(&self, i: usize) -> u8 {
        rd(self.psg2.wrapping_add(i))
    }
    fn set_psg2(&mut self, i: usize, v: u8) {
        wr(self.psg2.wrapping_add(i), v);
    }

    // ---- mapper effects ---------------------------------------------------

    /// Legacy `Sync()` for mapper 24 (`is26 = 0`: no `setprg8r`).
    fn emit_sync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, self.prg(0) as u32))?;
        plan.push(PlanOp::new(OpKind::SetPrg8, 0, 0xC000, self.prg(1) as u32))?;
        // setprg8(0xe000, ~0): the "last bank" sentinel, masked by C++.
        plan.push(PlanOp::new(OpKind::SetPrg8, 0, 0xE000, !0u32))?;
        for i in 0..8u32 {
            plan.push(PlanOp::new(
                OpKind::SetChr1,
                0,
                i << 10,
                self.chr(i as usize) as u32,
            ))?;
        }
        let mode = MIRROR_MODES[(self.mirr() & 3) as usize];
        plan.push(PlanOp::new(OpKind::SetMirror, 0, mode, 0))?;
        Ok(())
    }

    /// Legacy `VRC6Power()`: Sync, then the three handler windows.  The
    /// trailing `FCEU_CheatAddRAM(0, ...)` is a legacy no-op (WRAMSIZE = 0).
    pub fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.emit_sync(plan)?;
        plan.push(PlanOp::new(OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF))?;
        plan.push(PlanOp::new(OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF))?;
        plan.push(PlanOp::new(
            OpKind::InstallWrite,
            HANDLER_VRC6_WRITE,
            0x8000,
            0xFFFF,
        ))?;
        Ok(())
    }

    /// Legacy `VRC6Write` + `VRC6SW` for mapper 24.
    ///
    /// The audio-register window is tested on the raw address BEFORE masking,
    /// exactly like legacy; once inside it the masked address selects the
    /// register.  A write that selects a register sets `midframe_flush`, so
    /// the bridge's post-write refresh behaves like legacy `run_sfun`.
    pub fn write(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        let a = addr;
        if (0x9000..=0xB002).contains(&a) {
            // VRC6SW: A &= 0xF003; then the three register windows.
            let m = a & 0xF003;
            if (0x9000..=0x9002).contains(&m) {
                self.set_psg1((m & 3) as usize, val);
                self.midframe_flush = true;
            } else if (0xA000..=0xA002).contains(&m) {
                self.set_psg1(4 | (m & 3) as usize, val);
                self.midframe_flush = true;
            } else if (0xB000..=0xB002).contains(&m) {
                self.set_psg2((m & 3) as usize, val);
                self.midframe_flush = true;
            }
            return Ok(());
        }
        let m = a & 0xF003;
        match m {
            0x8000 => {
                self.set_prg(0, val);
                self.emit_sync(plan)?;
            }
            0xB003 => {
                self.set_mirr((val >> 2) & 3);
                self.emit_sync(plan)?;
            }
            0xC000 => {
                self.set_prg(1, val);
                self.emit_sync(plan)?;
            }
            0xD000..=0xD003 => {
                self.set_chr((m & 3) as usize, val);
                self.emit_sync(plan)?;
            }
            0xE000..=0xE003 => {
                self.set_chr(4 + (m & 3) as usize, val);
                self.emit_sync(plan)?;
            }
            0xF000 => {
                self.set_irlatch(val);
                plan.push(PlanOp::new(OpKind::IrqEnd, IQ_EXT, 0, 0))?;
            }
            0xF001 => {
                self.set_irmode(val & 4);
                self.set_irqa(val & 2);
                self.set_irqd(val & 1);
                if (val & 2) != 0 {
                    let latch = self.irlatch();
                    self.set_irq_count(latch as i32);
                }
                self.set_cycle_count(0);
                plan.push(PlanOp::new(OpKind::IrqEnd, IQ_EXT, 0, 0))?;
            }
            0xF002 => {
                let d = self.irqd();
                self.set_irqa(d);
                plan.push(PlanOp::new(OpKind::IrqEnd, IQ_EXT, 0, 0))?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy `StateRestore`: re-apply the mapping for the restored registers.
    pub fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.emit_sync(plan)
    }

    /// Legacy `VRC6IRQHook(int a)`.  Returns true when the IRQ line must be
    /// asserted (at least one `X6502_IRQBegin(FCEU_IQEXT)` corner was hit).
    /// Pure by construction (guard G13: counting + IRQ decision only).
    pub fn tick(&mut self, cycles: u32) -> bool {
        if self.irqa() == 0 {
            return false;
        }
        let a = cycles as i32;
        let mut began = false;
        let mut cycle_count = self.cycle_count();
        let mut irq_count = self.irq_count();
        if self.irmode() != 0 {
            cycle_count = cycle_count.wrapping_add(a);
            while cycle_count > 0 {
                cycle_count -= 1;
                irq_count = irq_count.wrapping_add(1);
                if (irq_count & 0x100) != 0 {
                    began = true;
                    irq_count = self.irlatch() as i32;
                }
            }
        } else {
            cycle_count = cycle_count.wrapping_add(a.wrapping_mul(3));
            while cycle_count >= 341 {
                cycle_count -= 341;
                irq_count = irq_count.wrapping_add(1);
                if irq_count == 0x100 {
                    irq_count = self.irlatch() as i32;
                    began = true;
                }
            }
        }
        self.set_cycle_count(cycle_count);
        self.set_irq_count(irq_count);
        began
    }

    /// Legacy `Vrc6Cart::save_mapper_state()` (28 bytes).
    pub fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        if dst.len() < STATE_LEN {
            return Err(MapperError::BadState);
        }
        let mut o = 0usize;
        for i in 0..2 {
            dst[o] = self.prg(i);
            o += 1;
        }
        for i in 0..8 {
            dst[o] = self.chr(i);
            o += 1;
        }
        dst[o] = self.mirr();
        o += 1;
        dst[o] = self.irqa();
        o += 1;
        dst[o] = self.irqd();
        o += 1;
        dst[o] = self.irlatch();
        o += 1;
        dst[o..o + 4].copy_from_slice(&self.irq_count().to_le_bytes());
        o += 4;
        dst[o..o + 4].copy_from_slice(&self.cycle_count().to_le_bytes());
        o += 4;
        dst[o] = self.irmode();
        o += 1;
        // is26 = 0 (mapper 24)
        dst[o] = 0;
        o += 1;
        // WRAMSIZE = 0 (u32 LE)
        dst[o..o + 4].copy_from_slice(&0u32.to_le_bytes());
        o += 4;
        debug_assert_eq!(o, STATE_LEN);
        Ok(STATE_LEN)
    }

    // ---- expansion audio (rev 6 entries + rev 7 clock) --------------------

    /// Rev 7: store the engine's two audio time bases.
    pub fn audio_set_clock(&mut self, soundtsinc: u32, nesincsize: i32) {
        self.soundtsinc = soundtsinc;
        self.nesincsize = nesincsize;
    }

    /// Legacy `Vrc6Audio::fill(count)` in the LQ domain.
    ///
    /// The slice length is the frame's `end = (SOUNDTS << 16) / soundtsinc`.
    /// After the three voices advance, the cursor becomes `end & 0xF` (the
    /// legacy `count` residual) — unless the previous write was an audio
    /// register write, in which case this is the legacy `run_sfun` refresh
    /// and the cursor stays at `end` (set inside `do_sqv` / `do_sawv`).
    pub fn audio_fill(&mut self, out: &mut [i32], end_v: i32) {
        // `end_v` is the frame's sample end in the v domain (the legacy
        // (SOUNDTS << 16) / soundtsinc value).  The slice holds output
        // *slots*, so the caller passes ceil(end_v / 16) of them.  The clamp
        // is a safety net for a caller that under-sized the buffer; it can
        // never fire on the engine path, where the FFI builds the slice.
        let end = end_v.min((out.len() as i32).saturating_mul(16));
        self.do_sqv(0, out, end);
        self.do_sqv(1, out, end);
        self.do_sawv(out, end);
        if self.midframe_flush {
            self.midframe_flush = false;
        } else {
            let residual = end & 0xF;
            for x in 0..3 {
                self.cvbc[x] = residual;
            }
        }
    }

    /// Legacy `Vrc6Audio::hi_fill()` in the HQ domain (slice length = SOUNDTS).
    pub fn audio_hi_fill(&mut self, out: &mut [i32]) {
        self.midframe_flush = false;
        self.do_sqv_hq(0, out);
        self.do_sqv_hq(1, out);
        self.do_sawv_hq(out);
    }

    /// Legacy `Vrc6Audio::hi_sync(ts)`.
    pub fn audio_hi_sync(&mut self, ts: i32) {
        for x in 0..3 {
            self.cvbc[x] = ts;
        }
    }

    /// Legacy `Vrc6Audio::region_changed()`: keep the registers, reset the
    /// counters.  (Legacy also rebinds `sfun_`; the C++ adapter picks the
    /// entry by `FSettings.soundq` instead.)
    pub fn audio_region_changed(&mut self) {
        self.cvbc = [0; 3];
        self.vcount = [0; 3];
        self.dcount = [0; 2];
        self.midframe_flush = false;
    }

    /// Legacy `Vrc6Audio::kill()`: full reset of the chip state.
    pub fn audio_kill(&mut self) {
        self.full_reset();
    }

    /// Legacy `Vrc6Audio::do_sqv(x)` — LQ pulse voice.
    fn do_sqv(&mut self, x: usize, out: &mut [i32], end: i32) {
        let start = self.cvbc[x];
        if end <= start {
            return;
        }
        self.cvbc[x] = end;
        let b0 = self.psg1(x << 2);
        let b1 = self.psg1((x << 2) | 1);
        let b2 = self.psg1((x << 2) | 2);
        let amp = ((((b0 & 15) as i32) << 8) * 6 / 8) >> 4;
        if (b2 & 0x80) == 0 {
            return;
        }
        if (b0 & 0x80) != 0 {
            for v in start..end {
                let idx = (v >> 4) as usize;
                out[idx] = out[idx].wrapping_add(amp);
            }
        } else {
            let thresh = ((b0 >> 4) & 7) as i32;
            let freq = (((b1 as i32) | (((b2 & 15) as i32) << 8)) + 1) << 17;
            for v in start..end {
                if self.dcount[x] > thresh {
                    let idx = (v >> 4) as usize;
                    out[idx] = out[idx].wrapping_add(amp);
                }
                self.vcount[x] = self.vcount[x].wrapping_sub(self.nesincsize);
                while self.vcount[x] <= 0 {
                    self.vcount[x] = self.vcount[x].wrapping_add(freq);
                    self.dcount[x] = (self.dcount[x] + 1) & 15;
                }
            }
        }
    }

    /// Legacy `Vrc6Audio::do_sqv_hq(x)` — HQ pulse voice.
    fn do_sqv_hq(&mut self, x: usize, out: &mut [i32]) {
        let end = out.len() as i32;
        let start = self.cvbc[x];
        let b0 = self.psg1(x << 2);
        let b1 = self.psg1((x << 2) | 1);
        let b2 = self.psg1((x << 2) | 2);
        let amp = (((b0 & 15) as i32) << 8) * 6 / 8;
        if start < end && (b2 & 0x80) != 0 {
            if (b0 & 0x80) != 0 {
                for v in start..end {
                    let idx = v as usize;
                    out[idx] = out[idx].wrapping_add(amp);
                }
            } else {
                let thresh = ((b0 >> 4) & 7) as i32;
                for v in start..end {
                    if self.dcount[x] > thresh {
                        let idx = v as usize;
                        out[idx] = out[idx].wrapping_add(amp);
                    }
                    self.vcount[x] -= 1;
                    if self.vcount[x] <= 0 {
                        self.vcount[x] =
                            ((b1 as i32) | (((b2 & 15) as i32) << 8)) + 1;
                        self.dcount[x] = (self.dcount[x] + 1) & 15;
                    }
                }
            }
        }
        self.cvbc[x] = end;
    }

    /// Legacy `Vrc6Audio::do_sawv()` — LQ saw voice.
    fn do_sawv(&mut self, out: &mut [i32], end: i32) {
        let start = self.cvbc[2];
        if end <= start {
            return;
        }
        self.cvbc[2] = end;
        let b0 = self.psg2(0);
        let b1 = self.psg2(1);
        let b2 = self.psg2(2);
        if (b2 & 0x80) == 0 {
            return;
        }
        let freq3: u32 = (b1 as u32) + (((b2 & 15) as u32) << 8) + 1;
        for v in start..end {
            self.lq_saw1phaseacc = self.lq_saw1phaseacc.wrapping_sub(self.nesincsize);
            if self.lq_saw1phaseacc <= 0 {
                loop {
                    let t: i32 = (freq3 as i32).wrapping_shl(18);
                    self.lq_saw1phaseacc = self.lq_saw1phaseacc.wrapping_add(t);
                    self.lq_saw_phaseacc =
                        self.lq_saw_phaseacc.wrapping_add((b0 & 0x3f) as i32);
                    self.lq_saw_b3 = self.lq_saw_b3.wrapping_add(1);
                    if self.lq_saw_b3 == 7 {
                        self.lq_saw_b3 = 0;
                        self.lq_saw_phaseacc = 0;
                    }
                    if self.lq_saw1phaseacc > 0 {
                        break;
                    }
                }
                self.lq_saw_duff =
                    ((((self.lq_saw_phaseacc >> 3) & 0x1f) << 4) * 6 / 8) as u32;
            }
            let idx = (v >> 4) as usize;
            out[idx] = out[idx].wrapping_add(self.lq_saw_duff as i32);
        }
    }

    /// Legacy `Vrc6Audio::do_sawv_hq()` — HQ saw voice.
    fn do_sawv_hq(&mut self, out: &mut [i32]) {
        let end = out.len() as i32;
        let start = self.cvbc[2];
        let b0 = self.psg2(0);
        let b1 = self.psg2(1);
        let b2 = self.psg2(2);
        if (b2 & 0x80) != 0 && start < end {
            for v in start..end {
                let val = ((((self.hq_saw_phaseacc >> 3) & 0x1f) << 8) * 6 / 8) as i32;
                let idx = v as usize;
                out[idx] = out[idx].wrapping_add(val);
                self.vcount[2] -= 1;
                if self.vcount[2] <= 0 {
                    self.vcount[2] =
                        ((b1 as i32) + (((b2 & 15) as i32) << 8) + 1) << 1;
                    self.hq_saw_phaseacc =
                        self.hq_saw_phaseacc.wrapping_add((b0 & 0x3f) as i32);
                    self.hq_saw_b3 = self.hq_saw_b3.wrapping_add(1);
                    if self.hq_saw_b3 == 7 {
                        self.hq_saw_b3 = 0;
                        self.hq_saw_phaseacc = 0;
                    }
                }
            }
        }
        self.cvbc[2] = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(op: &PlanOp) -> u8 {
        op.kind
    }

    #[test]
    fn the_eleven_cells_keep_legacy_order_tags_and_lengths() {
        let mut v = Vrc6::new();
        let cells = v.state_cells_mut();
        assert_eq!(cells.len(), CELL_COUNT);
        let want: [(&[u8], u32); 11] = [
            (b"PSG1\0", 8),
            (b"PSG2\0", 4),
            (b"PRG\0", 2),
            (b"CHR\0", 8),
            (b"MIRR\0", 1),
            (b"IRQA\0", 1),
            (b"IRQD\0", 1),
            (b"IRQL\0", 1),
            (b"IRQC\0", 4),
            (b"CYCC\0", 4),
            (b"IRQM\0", 1),
        ];
        for (i, (tag, len)) in want.iter().enumerate() {
            assert_eq!(cells.tag_at(i), Some(*tag), "cell {i} tag");
            assert_eq!(cells.len_at(i), Some(*len), "cell {i} len");
            assert!(cells.ptr_at(i).is_some(), "cell {i} has a buffer");
        }
        // 11 <= MAX_CELLS (24)
        assert!(CELL_COUNT <= crate::state_cells::MAX_CELLS);
    }

    #[test]
    fn power_emits_sync_then_the_three_handlers() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.power(&mut plan).unwrap();
        assert_eq!(plan.len as usize, POWER_OP_COUNT);
        let ops: Vec<(u8, u8, u32, u32)> = plan.ops[..plan.len as usize]
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect();
        assert_eq!(
            &ops[0..3],
            &[
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0),
                (OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
            ]
        );
        for i in 0..8u32 {
            assert_eq!(
                ops[3 + i as usize],
                (OpKind::SetChr1 as u8, 0, i << 10, 0),
                "chr1 slot {i}"
            );
        }
        // mirr = 0 -> MI_V (1)
        assert_eq!(ops[11], (OpKind::SetMirror as u8, 0, MI_V, 0));
        assert_eq!(
            ops[12],
            (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF)
        );
        assert_eq!(
            ops[13],
            (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF)
        );
        assert_eq!(
            ops[14],
            (
                OpKind::InstallWrite as u8,
                HANDLER_VRC6_WRITE,
                0x8000,
                0xFFFF
            )
        );
        // No CheatRam op (mapper 24 has no WRAM).
        assert!(ops.iter().all(|o| o.0 != OpKind::CheatRam as u8));
        assert_eq!(HANDLER_VRC6_WRITE, 112);
    }

    #[test]
    fn mapping_writes_update_registers_and_emit_a_sync() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.write(0x8000, 3, &mut plan).unwrap();
        assert_eq!(plan.len as usize, 12);
        assert_eq!(plan.ops[0].b, 3, "prg0");
        // The last op is the mirror.
        assert_eq!(kind(&plan.ops[11]), OpKind::SetMirror as u8);

        v.write(0xB003, 0b1100, &mut plan).unwrap();
        assert_eq!(v.mirr(), 3, "mirr = (V >> 2) & 3");
        assert_eq!(plan.ops[11].a, MI_1, "mirror mode for mirr=3");

        v.write(0xC000, 7, &mut plan).unwrap();
        assert_eq!(plan.ops[1].b, 7, "prg1");

        for i in 0..4u32 {
            v.write(0xD000 + i, (i + 1) as u8, &mut plan).unwrap();
            assert_eq!(v.chr(i as usize), (i + 1) as u8);
        }
        for i in 0..4u32 {
            v.write(0xE000 + i, (i + 5) as u8, &mut plan).unwrap();
            assert_eq!(v.chr(4 + i as usize), (i + 5) as u8);
        }
        // $D004 masks to $D000 (A & 0xF003) and rewrites chr[0].
        v.write(0xD004, 0x5A, &mut plan).unwrap();
        assert_eq!(v.chr(0), 0x5A);
        // mirror switch values: 0 -> MI_V, 1 -> MI_H, 2 -> MI_0, 3 -> MI_1
        for (m, want) in [(0u8, MI_V), (1, MI_H), (2, MI_0), (3, MI_1)] {
            v.write(0xB003, m << 2, &mut plan).unwrap();
            assert_eq!(plan.ops[11].a, want, "mirror {m}");
        }
    }

    #[test]
    fn audio_register_writes_store_and_flag_a_refresh() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.write(0x9000, 0x7F, &mut plan).unwrap();
        assert_eq!(v.psg1(0), 0x7F);
        assert!(v.midframe_flush);
        assert_eq!(plan.len, 0, "audio writes emit no ops");
        v.write(0x9001, 0x40, &mut plan).unwrap();
        v.write(0x9002, 0x84, &mut plan).unwrap();
        assert_eq!((v.psg1(0), v.psg1(1), v.psg1(2)), (0x7F, 0x40, 0x84));
        v.write(0xA000, 0x11, &mut plan).unwrap();
        v.write(0xA002, 0x82, &mut plan).unwrap();
        assert_eq!((v.psg1(4), v.psg1(6)), (0x11, 0x82));
        v.write(0xB000, 0x22, &mut plan).unwrap();
        v.write(0xB001, 0x33, &mut plan).unwrap();
        v.write(0xB002, 0x83, &mut plan).unwrap();
        assert_eq!((v.psg2(0), v.psg2(1), v.psg2(2)), (0x22, 0x33, 0x83));
        // $9003 (masked 0x9003) selects no register and does not flag.
        v.midframe_flush = false;
        v.write(0x9003, 0x55, &mut plan).unwrap();
        assert!(!v.midframe_flush);
        // $9004 is inside the raw audio window and masks to $9000 -> psg1[0].
        v.write(0x9004, 0x66, &mut plan).unwrap();
        assert_eq!(v.psg1(0), 0x66);
        assert!(v.midframe_flush);
        // $B004 is OUTSIDE the raw audio window (0x9000..=0xB002) and its
        // masked value $B000 selects no switch arm: it is ignored.
        v.midframe_flush = false;
        v.write(0xB004, 0x77, &mut plan).unwrap();
        assert_eq!(v.psg2(0), 0x22);
        assert!(!v.midframe_flush);
    }

    #[test]
    fn irq_register_writes_and_the_counter_tick_match_legacy() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        // IRQLatch
        v.write(0xF000, 0xFE, &mut plan).unwrap();
        assert_eq!(v.irlatch(), 0xFE);
        assert_eq!(plan.len, 1);
        assert_eq!(plan.ops[0].kind, OpKind::IrqEnd as u8);
        assert_eq!(plan.ops[0].aux, IQ_EXT);
        // IRQMode = V & 4, IRQa = V & 2, IRQd = V & 1; V & 2 reloads count.
        v.write(0xF001, 0x07, &mut plan).unwrap();
        assert_eq!((v.irmode(), v.irqa(), v.irqd()), (4, 2, 1));
        assert_eq!(v.irq_count(), 0xFE);
        assert_eq!(v.cycle_count(), 0);
        // F002: IRQa = IRQd
        v.write(0xF002, 0, &mut plan).unwrap();
        assert_eq!(v.irqa(), 1);

        // CPU-cycle mode (IRQMode != 0): count every cycle; 0x100 asserts.
        let mut v = Vrc6::new();
        v.write(0xF000, 0xFE, &mut plan).unwrap();
        v.write(0xF001, 0x06, &mut plan).unwrap(); // mode=4, a=2, d=0
        assert!(!v.tick(1), "FE -> FF: the 0x100 bit is not set yet");
        assert_eq!(v.irq_count(), 0xFF);
        assert!(v.tick(1), "FF -> 0x100: assert the IRQ and reload latch 0xFE");
        assert_eq!(v.irq_count(), 0xFE);
        assert!(!v.tick(1));
        assert!(v.tick(1));
        assert_eq!(v.irq_count(), 0xFE);

        // 341-mode (IRQMode == 0): cycle_count += a * 3; decrement by 341.
        let mut v = Vrc6::new();
        v.write(0xF000, 0xFF, &mut plan).unwrap();
        v.write(0xF001, 0x02, &mut plan).unwrap(); // mode=0, a=2
        assert_eq!(v.irq_count(), 0xFF);
        assert!(!v.tick(1), "3 cycles < 341");
        assert_eq!(v.cycle_count(), 3);
        assert!(v.tick(114), "342 cycles -> one 341 step -> 0x100");
        assert_eq!(v.irq_count(), 0xFF, "reloaded from IRQLatch");
        // 3 + 114 * 3 = 345 -> one 341 step leaves 4.
        assert_eq!(v.cycle_count(), 4);

        // IRQa gates everything
        let mut v = Vrc6::new();
        v.write(0xF001, 0x00, &mut plan).unwrap();
        assert!(!v.tick(100000));
    }

    #[test]
    fn snapshot_is_the_28_byte_legacy_body() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.write(0x8000, 1, &mut plan).unwrap();
        v.write(0xC000, 2, &mut plan).unwrap();
        v.write(0xB003, 0b0100, &mut plan).unwrap();
        for i in 0..8u32 {
            v.write(0xD000 + (i % 4) + 0x1000 * (i / 4), (0xA0 + i) as u8, &mut plan)
                .unwrap();
        }
        v.write(0xF000, 0x12, &mut plan).unwrap();
        v.write(0xF001, 0x07, &mut plan).unwrap();
        let mut dst = [0xEEu8; STATE_LEN];
        let n = v.snapshot(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..2], &[1, 2]);
        assert_eq!(&dst[2..10], &[0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7]);
        assert_eq!(dst[10], 1, "mirr");
        assert_eq!(dst[11], 2, "IRQa");
        assert_eq!(dst[12], 1, "IRQd");
        assert_eq!(dst[13], 0x12, "IRQLatch");
        assert_eq!(i32::from_le_bytes([dst[14], dst[15], dst[16], dst[17]]), 0x12);
        assert_eq!(i32::from_le_bytes([dst[18], dst[19], dst[20], dst[21]]), 0);
        assert_eq!(dst[22], 4, "IRQMode");
        assert_eq!(dst[23], 0, "is26");
        assert_eq!(u32::from_le_bytes([dst[24], dst[25], dst[26], dst[27]]), 0);
        // A too-small buffer is refused.
        let mut small = [0u8; STATE_LEN - 1];
        assert_eq!(v.snapshot(&mut small).err(), Some(MapperError::BadState));
    }

    #[test]
    fn silent_audio_and_clock_acceptance() {
        let mut v = Vrc6::new();
        assert_eq!(v.audio_set_clock(166_223, 264_000), ());
        let mut out = [7i32; 64];
        v.audio_fill(&mut out, 64);
        assert_eq!(out, [7i32; 64], "disabled voices leave the buffer alone");
        // Cursor residual after a frame-end LQ fill is end & 0xF.
        assert_eq!(v.cvbc, [64 & 0xF; 3]);
        let mut hi = [9i32; 64];
        v.audio_hi_fill(&mut hi);
        assert_eq!(hi, [9i32; 64]);
        // The HQ fill ends the cursor at SOUNDTS (the slice length).
        assert_eq!(v.cvbc, [64; 3]);
        // hi_sync writes the cursor in the HQ (cycle) domain.
        v.audio_hi_sync(5);
        assert_eq!(v.cvbc, [5; 3]);
        // region_changed clears the counters but keeps the registers.
        v.audio_set_clock(0, 0);
        v.audio_region_changed();
        assert_eq!(v.cvbc, [0; 3]);
        assert_eq!(v.vcount, [0; 3]);
        assert_eq!(v.dcount, [0; 2]);
        v.audio_kill();
        assert_eq!(v.psg1(0), 0);
    }

    #[test]
    fn lq_fill_stays_inside_the_slot_buffer() {
        // P0-b S-14: the slice holds output slots and the v-domain end
        // arrives separately, so the board must never walk past the slot
        // buffer -- the legacy code wrote Wave[V >> 4] for V < end.
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.write(0x9000, 0x0F, &mut plan).unwrap();
        v.write(0x9001, 0x40, &mut plan).unwrap();
        v.write(0x9002, 0x84, &mut plan).unwrap();
        v.audio_set_clock(166_223, 264_000);
        let end: i32 = 20_000; // v domain
        let slots = ((end + 15) / 16) as usize; // 1250 output slots
        let mut out = vec![0i32; slots];
        v.audio_fill(&mut out, end);
        assert!(out.iter().any(|&s| s != 0), "the pulse must produce samples");
        assert_eq!(v.cvbc, [end; 3], "midframe refresh leaves the cursor at end");
    }

    #[test]
    fn lq_pulse_produces_signal_and_honours_the_midframe_cursor() {
        let mut v = Vrc6::new();
        // Duty 0 (output when dcount > 0), vol 15, timer 0x441 (+1), enabled.
        let mut plan = Plan::new();
        v.write(0x9000, 0x0F, &mut plan).unwrap();
        v.write(0x9001, 0x40, &mut plan).unwrap();
        v.write(0x9002, 0x84, &mut plan).unwrap();
        assert!(v.midframe_flush);
        // Legacy clock values (NTSC, 44100 Hz): soundtsinc ~166223,
        // nesincsize ~264000 (16384 << 17 / 44,100/16).
        v.audio_set_clock(166_223, 264_000);
        // Post-write refresh at end = 20000 (cursor stays at end, not end & 0xF).
        let mut out = vec![0i32; 20_000];
        v.audio_fill(&mut out, 20_000);
        assert!(!v.midframe_flush);
        assert_eq!(v.cvbc, [20_000; 3], "midframe refresh leaves the cursor at end");
        assert!(out.iter().any(|&s| s != 0), "pulse 1 must produce samples");
        // Volume 15, LQ amp = (((15 << 8) * 6 / 8) >> 4) = 180; each 1/16
        // sample step adds amp, so a full sample carries 16 * 180 = 2880.
        assert_eq!(out[1], 16 * 180, "LQ amp formula (out[0..4] = {:?})", &out[..4]);

        // Frame-end fill continues from 20000 to 30000; the cursor becomes
        // end & 0xF (30_000 & 0xF == 0).
        let mut out2 = vec![0i32; 30_000];
        v.audio_fill(&mut out2, 30_000);
        assert_eq!(v.cvbc, [30_000 & 0xF; 3]);
        assert!(out2[..1250].iter().all(|&s| s == 0), "nothing before the old cursor");
        assert!(out2[1250..].iter().any(|&s| s == 16 * 180));
    }

    #[test]
    fn hq_pulse_and_saw_use_the_cycle_domain() {
        let mut v = Vrc6::new();
        let mut plan = Plan::new();
        v.write(0x9000, 0x0F, &mut plan).unwrap();
        v.write(0x9001, 0x40, &mut plan).unwrap();
        v.write(0x9002, 0x84, &mut plan).unwrap();
        v.write(0xB000, 0x20, &mut plan).unwrap();
        v.write(0xB001, 0x40, &mut plan).unwrap();
        v.write(0xB002, 0x84, &mut plan).unwrap();
        v.audio_set_clock(166_223, 264_000);
        // HQ: slice length = SOUNDTS (cycles); cursor starts at hi_sync(ts).
        v.audio_hi_sync(4);
        let mut hi = vec![0i32; 200];
        v.audio_hi_fill(&mut hi);
        assert_eq!(v.cvbc, [200; 3], "HQ fill ends the cursor at SOUNDTS");
        assert!(hi[4..].iter().any(|&s| s != 0), "HQ voices produce samples");
        assert!(hi[..4].iter().all(|&s| s == 0), "before hi_sync left");
    }
}
