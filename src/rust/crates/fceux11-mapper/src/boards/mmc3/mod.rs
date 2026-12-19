//! MMC3 family state machine — P2 pilot boards (4 / 165 / 134).
//!
//! MMC3 framework expansion plan §四 P2: board 4 (17-byte register body,
//! CRC32 hook variant, Low-G-Man ws=0), board 165 (PPU_chr_read event hook and
//! CHR-RAM) and one previously-unregistered number — 134 — whose 16-byte
//! MapperStrategyA body and registration prove the single-topology path.
//!
//! Everything that decides mapping state lives here: the register file, the
//! wrap functions (pwrap / cwrap / mwrap), the IRQ counter, the power/reset
//! bodies and the PPU hook logic. The C++ bridge (src/mapper_mmc3_rust.cpp)
//! only forwards writes/events and applies the returned plan ops.
//!
//! State storage (P1-b cells):
//!   KTEX (1) · REGS (8) · CMD (1) · A000 (1) · A001 (1) · IRQR (1) ·
//!   IRQC (1) · IRQL (1) · IRQA (1) · [165: CHRR (4096), EXPR (4)] ·
//!   [134: EXPR (4)]
//! Each cell owns its heap buffer; the raw pointers kept here stay valid for
//! the life of the context (StateCells keeps the Box<[u8]> allocations alive
//! and moving StateCells moves only its Vec descriptor).
//!
//! Process-level leakage (Q5 = a): `mmc3opts` (1 byte, bit0 = WRAM, bit1 =
//! battery) and `isRevB` (int, default 1) live in the process-global cells
//! from state_cells.rs. They are OR-ed at init and never cleared, exactly
//! like the legacy statics; legacy C++ aliases the same addresses.

use crate::core::{MapperError, MapperSpec};
use crate::events::{
    EVENT_HBLANK, EVENT_PPU_CHR_READ, HOOK_HB_KICKMASTER, HOOK_HB_NORMAL, HOOK_HB_PALSTARWARS,
};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW, HANDLER_MMC3_CMD_WRITE,
    HANDLER_MMC3_IRQ_WRITE, HANDLER_MMC3_KT008_WRITE, HANDLER_MMC3_M134_WRITE,
};
use crate::state::encode_snapshot;
use crate::state_cells::{isrevb_ptr, mmc3opts_ptr, StateCells};

/// The pilot board identity.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Board {
    M4,
    M165,
    M134,
}

impl Board {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            4 => Some(Board::M4),
            165 => Some(Board::M165),
            134 => Some(Board::M134),
            _ => None,
        }
    }

    pub const fn code(self) -> u32 {
        match self {
            Board::M4 => 4,
            Board::M165 => 165,
            Board::M134 => 134,
        }
    }

    const fn state_len(self) -> usize {
        match self {
            Board::M4 => 17,
            _ => 16,
        }
    }
}

/// Whether the ABI spec's board is one of this module's boards.
pub fn owns_board(board: u32) -> bool {
    Board::from_code(board).is_some()
}

/// Family view of the ABI spec.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Mmc3Spec {
    pub board: u32,
    pub mapper_number: u32,
    pub mirror: u32,
    pub battery: u8,
    pub crc32: u32,
    pub wram_size_hdr: i32,
    pub bat_wram_hdr: i32,
    pub wram_kb: u32,
    pub unif_chrram: u8,
}

/// CRC32 -> GameHBIRQHook variant (legacy GenMMC3_Init:394-401).
pub const fn hook_variant_for_crc(crc: u32) -> u8 {
    match crc {
        0x5104833e | 0x5a6860f1 | 0xae280e20 => HOOK_HB_KICKMASTER,
        0xfcd772eb => HOOK_HB_PALSTARWARS,
        _ => HOOK_HB_NORMAL,
    }
}

const LOW_G_MAN_CRC_A: u32 = 0x93991433;
const LOW_G_MAN_CRC_B: u32 = 0xaf65aa84;

const HBLANK_EXTRA_SCANLINE_KICKMASTER: u32 = 238;
const HBLANK_EXTRA_SCANLINE_PALSTARWARS: u32 = 240;

/// MMC3 state machine for the P2 pilot boards.
pub struct Mmc3 {
    board: Board,
    spec: Mmc3Spec,
    cells: StateCells,
    // Pointers into the StateCells buffers (stable for the context lifetime).
    ktex: *mut u8,
    regs: *mut u8,
    cmd: *mut u8,
    a000: *mut u8,
    a001: *mut u8,
    irqr: *mut u8,
    irqc: *mut u8,
    irql: *mut u8,
    irqa: *mut u8,
    expr: *mut u8,
    chrr: *mut u8,
    wram: Option<Box<[u8]>>,
    wram_len: u32,
    battery: bool,
    hook_variant: u8,
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer passed here came from a StateCells buffer that is
    // owned by the same Mmc3 and never freed before it.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

impl Mmc3 {
    pub fn new(spec: Mmc3Spec) -> Result<Self, MapperError> {
        let board = Board::from_code(spec.board).ok_or(MapperError::BadSpec)?;
        Self::with_profile(board, spec)
    }

    fn with_profile(board: Board, spec: Mmc3Spec) -> Result<Self, MapperError> {
        // Mapper4_Init:444-447: Low-G-Man gets ws = 0 (no WRAM), overriding
        // the nominal 8 KiB.
        let low_g_man = board == Board::M4
            && (spec.crc32 == LOW_G_MAN_CRC_A || spec.crc32 == LOW_G_MAN_CRC_B);
        let wram_kb = if low_g_man { 0 } else { spec.wram_kb };
        // GenMMC3_Init's battery argument is info->battery for boards 4/165 and
        // hardcoded 0 for board 134 (Mapper134_Init:975).
        let battery = matches!(board, Board::M4 | Board::M165) && spec.battery != 0;

        // GenMMC3_Init:374/382: the process-level flags are only ever OR-ed.
        // SAFETY: single-threaded emulator path; process cells are the Q5=a
        // shared addresses.
        unsafe {
            let opts = mmc3opts_ptr();
            if wram_kb > 0 {
                *opts |= 1;
            }
            if battery {
                *opts |= 2;
            }
        }

        let mut cells = StateCells::new();
        let ktex = add_cell(&mut cells, b"KTEX\0", 1)?;
        let regs = add_cell(&mut cells, b"REGS\0", 8)?;
        let cmd = add_cell(&mut cells, b"CMD\0", 1)?;
        let a000 = add_cell(&mut cells, b"A000\0", 1)?;
        let a001 = add_cell(&mut cells, b"A001\0", 1)?;
        let irqr = add_cell(&mut cells, b"IRQR\0", 1)?;
        let irqc = add_cell(&mut cells, b"IRQC\0", 1)?;
        let irql = add_cell(&mut cells, b"IRQL\0", 1)?;
        let irqa = add_cell(&mut cells, b"IRQA\0", 1)?;
        // Mapper165_Init:1037-1038 registers CHRR then EXPREGS.
        let chrr = if board == Board::M165 {
            add_cell(&mut cells, b"CHRR\0", 4096)?
        } else {
            std::ptr::null_mut()
        };
        let expr = if board == Board::M4 {
            std::ptr::null_mut()
        } else {
            add_cell(&mut cells, b"EXPR\0", 4)?
        };

        let wram_len = wram_kb * 1024;
        let wram = if wram_len > 0 {
            Some(vec![0u8; wram_len as usize].into_boxed_slice())
        } else {
            None
        };

        Ok(Self {
            board,
            spec,
            cells,
            ktex,
            regs,
            cmd,
            a000,
            a001,
            irqr,
            irqc,
            irql,
            irqa,
            expr,
            chrr,
            wram,
            wram_len,
            battery,
            hook_variant: hook_variant_for_crc(spec.crc32),
        })
    }

    // ---- state accessors (all go through the shared cell buffers) --------

    fn kt_extra(&self) -> u8 {
        rd(self.ktex)
    }
    fn set_kt_extra(&self, v: u8) {
        wr(self.ktex, v);
    }
    fn dreg(&self, i: u8) -> u8 {
        // SAFETY: i is always masked to 0..7 by the callers.
        unsafe { *self.regs.add((i & 7) as usize) }
    }
    fn set_dreg(&self, i: u8, v: u8) {
        unsafe { *self.regs.add((i & 7) as usize) = v }
    }
    fn cmd(&self) -> u8 {
        rd(self.cmd)
    }
    fn set_cmd(&self, v: u8) {
        wr(self.cmd, v);
    }
    fn a000(&self) -> u8 {
        rd(self.a000)
    }
    fn set_a000(&self, v: u8) {
        wr(self.a000, v);
    }
    fn a001(&self) -> u8 {
        rd(self.a001)
    }
    fn set_a001(&self, v: u8) {
        wr(self.a001, v);
    }
    fn irqr(&self) -> u8 {
        rd(self.irqr)
    }
    fn set_irqr(&self, v: u8) {
        wr(self.irqr, v);
    }
    fn irqc(&self) -> u8 {
        rd(self.irqc)
    }
    fn set_irqc(&self, v: u8) {
        wr(self.irqc, v);
    }
    fn irql(&self) -> u8 {
        rd(self.irql)
    }
    fn set_irql(&self, v: u8) {
        wr(self.irql, v);
    }
    fn irqa(&self) -> u8 {
        rd(self.irqa)
    }
    fn set_irqa(&self, v: u8) {
        wr(self.irqa, v);
    }
    fn expr0(&self) -> u8 {
        if self.expr.is_null() {
            0
        } else {
            rd(self.expr)
        }
    }
    fn set_expr0(&self, v: u8) {
        if !self.expr.is_null() {
            wr(self.expr, v);
        }
    }

    // ---- process-level cells (Q5 = a) -------------------------------------

    fn mmc3_options(&self) -> u8 {
        // SAFETY: process-global cell, stable for the whole process.
        unsafe { *mmc3opts_ptr() }
    }

    fn is_revb(&self) -> i32 {
        // SAFETY: process-global cell, 4-byte int, initial 1.
        unsafe { *(isrevb_ptr() as *const i32) }
    }

    // ---- public metadata for dispatch / bridge ----------------------------

    pub fn state_len(&self) -> usize {
        self.board.state_len()
    }

    pub fn wram_ptr(&mut self) -> *mut u8 {
        match self.wram.as_mut() {
            Some(b) => b.as_mut_ptr(),
            None => std::ptr::null_mut(),
        }
    }

    pub fn wram_len(&self) -> u32 {
        self.wram_len
    }

    pub fn wram_enabled(&self) -> bool {
        self.wram.is_some()
    }

    pub fn has_battery(&self) -> bool {
        self.battery
    }

    pub fn mapper_number(&self) -> u32 {
        // MapperStrategyA body / MapperInit read the Cart mapper number, which
        // for these iNES boards is the board code (loader: set_mapper_number(MapperNo)).
        self.board.code()
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn hook_variant(&self) -> u8 {
        self.hook_variant
    }

    pub fn chrr_ptr(&self) -> *mut u8 {
        self.chrr
    }

    pub fn expr_ptr(&self) -> *mut u8 {
        self.expr
    }

    pub fn board(&self) -> Board {
        self.board
    }

    // ---- wrap functions ----------------------------------------------------

    fn pwrap(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        let bank = match self.board {
            Board::M134 => {
                ((v & 0x1F) as u32) | (((self.expr0() & 2) as u32) << 4)
            }
            _ => ((v & 0x7F) as u32) | (((self.kt_extra() & 4) as u32) << 4),
        };
        emit(plan, OpKind::SetPrg8, 0, a, bank)
    }

    fn cwrap(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        match self.board {
            Board::M4 => emit(plan, OpKind::SetChr1, 0, a, v as u32),
            Board::M134 => {
                let val = ((v as u32) & 0xFF) | (((self.expr0() & 0x20) as u32) << 3);
                emit(plan, OpKind::SetChr1, 0, a, val)
            }
            Board::M165 => {
                // M165CWM: ignores A and V; re-runs the PPU-mode CHR writes
                // selected by MMC3_cmd's low 3 bits.
                let low = self.cmd() & 7;
                if low == 0 || low == 2 {
                    self.m165_ppu_fd(plan)?;
                }
                if low == 1 || low == 4 {
                    self.m165_ppu_fe(plan)?;
                }
                Ok(())
            }
        }
    }

    fn mwrap(&self, plan: &mut Plan, v: u8) -> Result<(), MapperError> {
        // All three pilot boards use GENMWRAP.
        self.set_a000(v);
        emit(plan, OpKind::SetMirror, 0, ((v & 1) ^ 1) as u32, 0)
    }

    fn fix_prg(&self, plan: &mut Plan, v: i32) -> Result<(), MapperError> {
        if (v & 0x40) != 0 {
            self.pwrap(plan, 0xC000, self.dreg(6))?;
            self.pwrap(plan, 0x8000, (!1i32) as u8)?;
        } else {
            self.pwrap(plan, 0x8000, self.dreg(6))?;
            self.pwrap(plan, 0xC000, (!1i32) as u8)?;
        }
        self.pwrap(plan, 0xA000, self.dreg(7))?;
        self.pwrap(plan, 0xE000, (!0i32) as u8)?;
        Ok(())
    }

    fn fix_chr(&self, plan: &mut Plan, v: i32) -> Result<(), MapperError> {
        let cbase = ((v & 0x80) as u32) << 5;
        self.cwrap(plan, cbase ^ 0x000, self.dreg(0) & !1u8)?;
        self.cwrap(plan, cbase ^ 0x400, self.dreg(0) | 1)?;
        self.cwrap(plan, cbase ^ 0x800, self.dreg(1) & !1u8)?;
        self.cwrap(plan, cbase ^ 0xC00, self.dreg(1) | 1)?;
        self.cwrap(plan, cbase ^ 0x1000, self.dreg(2))?;
        self.cwrap(plan, cbase ^ 0x1400, self.dreg(3))?;
        self.cwrap(plan, cbase ^ 0x1800, self.dreg(4))?;
        self.cwrap(plan, cbase ^ 0x1C00, self.dreg(5))?;
        let a000 = self.a000();
        self.mwrap(plan, a000)?;
        Ok(())
    }

    fn m165_cw(&self, plan: &mut Plan, a: u32, v: u8) -> Result<(), MapperError> {
        if v == 0 {
            emit(plan, OpKind::SetChr4r, 0x10, a, 0)
        } else {
            emit(plan, OpKind::SetChr4, 0, a, (v >> 2) as u32)
        }
    }

    fn m165_ppu_fd(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr0() == 0xFD {
            self.m165_cw(plan, 0x0000, self.dreg(0))?;
            self.m165_cw(plan, 0x1000, self.dreg(2))?;
        }
        Ok(())
    }

    fn m165_ppu_fe(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.expr0() == 0xFE {
            self.m165_cw(plan, 0x0000, self.dreg(1))?;
            self.m165_cw(plan, 0x1000, self.dreg(4))?;
        }
        Ok(())
    }

    // ---- power / reset / resync -------------------------------------------

    fn mmc3_reg_reset(&self, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_irqc(0);
        self.set_irql(0);
        self.set_irqa(0);
        self.set_cmd(0);
        for (i, v) in [0u8, 2, 4, 5, 6, 7, 0, 1].iter().enumerate() {
            self.set_dreg(i as u8, *v);
        }
        self.set_kt_extra(0);
        self.fix_prg(plan, 0)?;
        self.fix_chr(plan, 0)?;
        Ok(())
    }

    fn gen_power(&self, plan: &mut Plan) -> Result<(), MapperError> {
        if self.spec.unif_chrram != 0 {
            emit(plan, OpKind::SetChr8, 0, 0, 0)?;
        }
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_CMD_WRITE,
            0x8000,
            0xBFFF,
        )?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_IRQ_WRITE,
            0xC000,
            0xFFFF,
        )?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(
            plan,
            OpKind::InstallWrite,
            HANDLER_MMC3_KT008_WRITE,
            0x5000,
            0x5FFF,
        )?;
        self.set_a001(0);
        self.set_a000(0);
        emit(plan, OpKind::SetMirror, 0, 1, 0)?;

        if (self.mmc3_options() & 1) != 0 {
            let wram_size = self.wram_len;
            if wram_size == 1024 {
                // The 1 KiB WRAM window (MAWRAMMMC6/MBWRAMMMC6) is the P3
                // HKROM/TKROM-era branch; none of the P2 pilot boards allocate
                // 1 KiB and legacy's handlers read the legacy WRAM global.
                return Err(MapperError::BadSpec);
            }
            if wram_size > 0 {
                emit(plan, OpKind::CheatRam, 0, wram_size >> 10, 0x6000)?;
            }
            let end = 0x6000u32.wrapping_add(wram_size.wrapping_sub(1) & 0x1fff);
            emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, end)?;
            emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, end)?;
            emit(plan, OpKind::SetPrg8r, 0x10, 0x6000, 0)?;
        }
        self.mmc3_reg_reset(plan)?;
        Ok(())
    }

    /// Power phase (M4Power / M165Power / M134Power).
    pub fn power_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        match self.board {
            Board::M4 => {
                self.gen_power(plan)?;
                // M4Power:413-417: Karnov/Kick Master mirror hack.
                let hack_m4 = self.spec.mirror as i32;
                self.set_a000(((hack_m4 ^ 1) & 1) as u8);
                emit(plan, OpKind::SetMirror, 0, self.spec.mirror, 0)?;
            }
            Board::M165 => {
                // M165Power:1023-1026: seed before GenMMC3Power so the reset's
                // FixMMC3CHR sees the FD mode.
                self.set_expr0(0xFD);
                self.gen_power(plan)?;
            }
            Board::M134 => {
                self.set_expr0(0);
                self.gen_power(plan)?;
                // M134Power:966 installs the $6001 handler after GenMMC3Power.
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_MMC3_M134_WRITE,
                    0x6001,
                    0x6001,
                )?;
            }
        }
        Ok(())
    }

    /// Reset phase (MMC3RegReset / M134Reset).
    pub fn reset_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        if self.board == Board::M134 {
            self.set_expr0(0);
        }
        self.mmc3_reg_reset(plan)
    }

    /// GameStateRestore phase (GenMMC3Restore): FixPRG(cmd); FixCHR(cmd).
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.len = 0;
        let cmd = self.cmd() as i32;
        self.fix_prg(plan, cmd)?;
        self.fix_chr(plan, cmd)?;
        Ok(())
    }

    // ---- write handlers ----------------------------------------------------

    fn cmd_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0x8000 => {
                let old = self.cmd();
                if (val & 0x40) != (old & 0x40) {
                    self.fix_prg(plan, val as i32)?;
                }
                if (val & 0x80) != (old & 0x80) {
                    self.fix_chr(plan, val as i32)?;
                }
                self.set_cmd(val);
            }
            0x8001 => {
                let cmd = self.cmd();
                let cbase = ((cmd & 0x80) as u32) << 5;
                self.set_dreg(cmd & 7, val);
                match cmd & 7 {
                    0 => {
                        self.cwrap(plan, cbase ^ 0x000, val & !1u8)?;
                        self.cwrap(plan, cbase ^ 0x400, val | 1)?;
                    }
                    1 => {
                        self.cwrap(plan, cbase ^ 0x800, val & !1u8)?;
                        self.cwrap(plan, cbase ^ 0xC00, val | 1)?;
                    }
                    2 => self.cwrap(plan, cbase ^ 0x1000, val)?,
                    3 => self.cwrap(plan, cbase ^ 0x1400, val)?,
                    4 => self.cwrap(plan, cbase ^ 0x1800, val)?,
                    5 => self.cwrap(plan, cbase ^ 0x1C00, val)?,
                    6 => {
                        if (cmd & 0x40) != 0 {
                            self.pwrap(plan, 0xC000, val)?;
                        } else {
                            self.pwrap(plan, 0x8000, val)?;
                        }
                    }
                    7 => self.pwrap(plan, 0xA000, val)?,
                    _ => {}
                }
            }
            0xA000 => self.mwrap(plan, val)?,
            0xA001 => self.set_a001(val),
            _ => {}
        }
        Ok(())
    }

    fn irq_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        match addr & 0xE001 {
            0xC000 => self.set_irql(val),
            0xC001 => self.set_irqr(1),
            0xE000 => {
                emit(plan, OpKind::IrqEnd, 1, 0, 0)?;
                self.set_irqa(0);
            }
            0xE001 => self.set_irqa(1),
            _ => {}
        }
        Ok(())
    }

    fn kt008_write(&self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        if (addr & 3) == 0 {
            self.set_kt_extra(if val == 0x27 { 0 } else { val });
            self.fix_prg(plan, self.cmd() as i32)?;
        }
        Ok(())
    }

    fn m134_write(&self, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.set_expr0(val);
        self.fix_chr(plan, self.cmd() as i32)?;
        self.fix_prg(plan, self.cmd() as i32)?;
        Ok(())
    }

    /// Write entry: dispatches by the address window of the handler the
    /// engine invoked (same address masks the legacy handlers use).
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        // Hot path (per CPU write): only the length matters; stale ops beyond
        // len are never read by the executor or as_slice().
        plan.len = 0;
        if (0x5000..=0x5FFF).contains(&addr) {
            self.kt008_write(addr, val, plan)?;
        } else if (0x8000..=0xBFFF).contains(&addr) {
            self.cmd_write(addr, val, plan)?;
        } else if (0xC000..=0xFFFF).contains(&addr) {
            self.irq_write(addr, val, plan)?;
        } else if self.board == Board::M134 && addr == 0x6001 {
            self.m134_write(val, plan)?;
        }
        Ok(())
    }

    // ---- event handlers ----------------------------------------------------

    fn clock_irq(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let count = self.irqc() as i32;
        if count == 0 || self.irqr() != 0 {
            let latch = self.irql();
            self.set_irqc(latch);
            self.set_irqr(0);
        } else {
            self.set_irqc((count - 1) as u8);
        }
        if ((count | self.is_revb()) != 0) && self.irqc() == 0 && self.irqa() != 0 {
            emit(plan, OpKind::IrqBegin, 1, 0, 0)?;
        }
        Ok(())
    }

    /// Timer / PPU event entry.
    pub fn event_into(
        &mut self,
        kind: u32,
        a: u32,
        b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        // Per-scanline hot path (262 calls/frame): avoid zeroing 32 ops.
        plan.len = 0;
        match kind {
            EVENT_HBLANK => match self.hook_variant {
                HOOK_HB_KICKMASTER => {
                    if b == HBLANK_EXTRA_SCANLINE_KICKMASTER {
                        self.clock_irq(plan)?;
                    }
                    self.clock_irq(plan)?;
                }
                HOOK_HB_PALSTARWARS => {
                    if b == HBLANK_EXTRA_SCANLINE_PALSTARWARS {
                        self.clock_irq(plan)?;
                    }
                    self.clock_irq(plan)?;
                }
                _ => self.clock_irq(plan)?,
            },
            EVENT_PPU_CHR_READ => {
                if self.board == Board::M165 {
                    let addr = a & 0x1FFF;
                    if (addr & 0x1FF0) == 0x1FD0 {
                        self.set_expr0(0xFD);
                        self.m165_ppu_fd(plan)?;
                    } else if (addr & 0x1FF0) == 0x1FE0 {
                        self.set_expr0(0xFE);
                        self.m165_ppu_fe(plan)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ---- snapshot ----------------------------------------------------------

    pub fn snapshot_into(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        let len = self.board.state_len();
        if dst.len() < len {
            return Err(MapperError::BadState);
        }
        if self.board == Board::M4 {
            for i in 0..8u8 {
                dst[i as usize] = self.dreg(i);
            }
            dst[8] = self.cmd();
            dst[9] = self.a000();
            dst[10] = self.a001();
            dst[11] = self.irqr();
            dst[12] = self.irqc();
            dst[13] = self.irql();
            dst[14] = self.irqa();
            dst[15] = self.mmc3_options();
            dst[16] = self.kt_extra();
            Ok(17)
        } else {
            Ok(encode_snapshot(
                self.board.code(),
                self.spec.mirror,
                self.spec.wram_size_hdr,
                self.spec.bat_wram_hdr,
                dst,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(board: u32, crc: u32) -> Mmc3Spec {
        Mmc3Spec {
            board,
            mapper_number: board,
            mirror: 0,
            battery: 0,
            crc32: crc,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            wram_kb: match board {
                4 | 165 => 8,
                134 => 0,
                _ => 0,
            },
            unif_chrram: 0,
        }
    }

    struct ProcGuard {
        opts: u8,
        rev: i32,
    }
    impl ProcGuard {
        /// Save the process cells and start the test from the documented
        /// initial values (0 / 1). Tests hold PROCESS_TEST_LOCK themselves.
        fn new() -> Self {
            let old_opts = unsafe { *mmc3opts_ptr() };
            let old_rev = unsafe { *(isrevb_ptr() as *const i32) };
            unsafe {
                *mmc3opts_ptr() = 0;
                *(isrevb_ptr() as *mut i32) = 1;
            }
            Self {
                opts: old_opts,
                rev: old_rev,
            }
        }
    }
    impl Drop for ProcGuard {
        fn drop(&mut self) {
            unsafe {
                *mmc3opts_ptr() = self.opts;
                *(isrevb_ptr() as *mut i32) = self.rev;
            }
        }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        crate::state_cells::PROCESS_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn board_cells_order_and_lengths() {
        let _l = lock();
        let _g = ProcGuard::new();
        let m4 = Mmc3::new(spec(4, 0)).unwrap();
        assert_eq!(m4.state_len(), 17);
        assert_eq!(m4.cells.len(), 9);
        assert_eq!(m4.cells.tag_at(0), Some(&b"KTEX\0"[..]));
        assert_eq!(m4.cells.tag_at(1), Some(&b"REGS\0"[..]));
        assert_eq!(m4.cells.tag_at(2), Some(&b"CMD\0"[..]));
        assert_eq!(m4.cells.tag_at(8), Some(&b"IRQA\0"[..]));
        assert_eq!(m4.cells.len_at(1), Some(8));
        assert_eq!(m4.wram_len(), 8192);
        assert!(m4.wram_enabled());

        let m165 = Mmc3::new(spec(165, 0)).unwrap();
        assert_eq!(m165.state_len(), 16);
        assert_eq!(m165.cells.len(), 11);
        assert_eq!(m165.cells.tag_at(9), Some(&b"CHRR\0"[..]));
        assert_eq!(m165.cells.tag_at(10), Some(&b"EXPR\0"[..]));
        assert_eq!(m165.cells.len_at(9), Some(4096));
        assert_eq!(m165.cells.len_at(10), Some(4));
        assert!(!m165.chrr_ptr().is_null());
        assert!(!m165.expr_ptr().is_null());

        let m134 = Mmc3::new(spec(134, 0)).unwrap();
        assert_eq!(m134.state_len(), 16);
        assert_eq!(m134.cells.len(), 10);
        assert_eq!(m134.cells.tag_at(9), Some(&b"EXPR\0"[..]));
        assert_eq!(m134.cells.len_at(9), Some(4));
        assert!(!m134.wram_enabled());
        assert_eq!(m134.wram_len(), 0);
        assert!(m134.chrr_ptr().is_null());
        // Exact cell tag sequence per board.
        let tags: Vec<&[u8]> = (0..m165.cells.len())
            .map(|i| m165.cells.tag_at(i).unwrap())
            .collect();
        assert_eq!(
            tags,
            vec![
                &b"KTEX\0"[..],
                &b"REGS\0"[..],
                &b"CMD\0"[..],
                &b"A000\0"[..],
                &b"A001\0"[..],
                &b"IRQR\0"[..],
                &b"IRQC\0"[..],
                &b"IRQL\0"[..],
                &b"IRQA\0"[..],
                &b"CHRR\0"[..],
                &b"EXPR\0"[..],
            ]
        );
    }

    #[test]
    fn hook_variant_selection_is_frozen() {
        assert_eq!(hook_variant_for_crc(0x5104833e), HOOK_HB_KICKMASTER);
        assert_eq!(hook_variant_for_crc(0x5a6860f1), HOOK_HB_KICKMASTER);
        assert_eq!(hook_variant_for_crc(0xae280e20), HOOK_HB_KICKMASTER);
        assert_eq!(hook_variant_for_crc(0xfcd772eb), HOOK_HB_PALSTARWARS);
        assert_eq!(hook_variant_for_crc(0x12345678), HOOK_HB_NORMAL);
    }

    #[test]
    fn mapper4_power_matches_the_hand_copied_legacy_sequence() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(4, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        assert_eq!(plan.len as usize, 23);
        // engine handlers
        assert_eq!(plan.ops[0].kind, OpKind::InstallWrite as u8);
        assert_eq!(plan.ops[0].aux, HANDLER_MMC3_CMD_WRITE);
        assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0xBFFF));
        assert_eq!(plan.ops[1].aux, HANDLER_MMC3_IRQ_WRITE);
        assert_eq!(plan.ops[1].kind, OpKind::InstallWrite as u8);
        assert_eq!(plan.ops[2].kind, OpKind::InstallRead as u8);
        assert_eq!(plan.ops[3].aux, HANDLER_MMC3_KT008_WRITE);
        assert_eq!(plan.ops[4].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[4].a, 1);
        // WRAM window
        assert_eq!(plan.ops[5].kind, OpKind::CheatRam as u8);
        assert_eq!((plan.ops[5].a, plan.ops[5].b), (8, 0x6000));
        assert_eq!(plan.ops[6].kind, OpKind::InstallWrite as u8);
        assert_eq!((plan.ops[6].a, plan.ops[6].b), (0x6000, 0x7FFF));
        assert_eq!(plan.ops[7].kind, OpKind::InstallRead as u8);
        assert_eq!(plan.ops[8].kind, OpKind::SetPrg8r as u8);
        assert_eq!((plan.ops[8].aux, plan.ops[8].a, plan.ops[8].b), (0x10, 0x6000, 0));
        // FixMMC3PRG(0)
        assert_eq!(plan.ops[9].kind, OpKind::SetPrg8 as u8);
        assert_eq!((plan.ops[9].a, plan.ops[9].b), (0x8000, 0));
        assert_eq!((plan.ops[10].a, plan.ops[10].b), (0xC000, 0x7E));
        assert_eq!((plan.ops[11].a, plan.ops[11].b), (0xA000, 1));
        assert_eq!((plan.ops[12].a, plan.ops[12].b), (0xE000, 0x7F));
        // FixMMC3CHR(0): 8 SetChr1 + mwrap SetMirror(1)
        let chr_expected = [
            (0x0000, 0), (0x0400, 1), (0x0800, 2), (0x0C00, 3),
            (0x1000, 4), (0x1400, 5), (0x1800, 6), (0x1C00, 7),
        ];
        for (i, (a, b)) in chr_expected.iter().enumerate() {
            let op = &plan.ops[13 + i];
            assert_eq!(op.kind, OpKind::SetChr1 as u8);
            assert_eq!((op.a, op.b), (*a, *b));
        }
        assert_eq!(plan.ops[21].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[21].a, 1);
        // M4Power final mirror hack (hack_m4 = mirror = 0)
        assert_eq!(plan.ops[22].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[22].a, 0);
        assert_eq!(m.a000(), 1);
        // State after power + golden body check.
        let mut body = [0u8; 17];
        assert_eq!(m.snapshot_into(&mut body).unwrap(), 17);
        assert_eq!(
            body,
            [
                0x00, 0x02, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x00, 0x01, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x01, 0x00
            ]
        );
    }

    #[test]
    fn mapper4_low_g_man_disables_wram() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(4, 0x93991433)).unwrap();
        assert!(!m.wram_enabled());
        assert_eq!(m.wram_len(), 0);
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        assert!(!plan.ops[..plan.len as usize]
            .iter()
            .any(|op| op.kind == OpKind::CheatRam as u8));
        // 5 base + 4 FixPRG + 8 SetChr1 + 1 mwrap + 1 M4Power mirror
        assert_eq!(plan.len as usize, 19);
        assert_eq!(unsafe { *mmc3opts_ptr() } & 1, 0, "no WRAM bit for Low-G-Man");
    }

    #[test]
    fn mapper165_power_plan_is_thirty_ops_and_matches_golden_body() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(165, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        assert_eq!(plan.len as usize, 30);
        assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);
        // 5 base + 4 WRAM + 4 FixPRG = 13, then 8 cwrap calls * 2 ops each.
        for call in 0..8 {
            let fd = &plan.ops[13 + call * 2];
            assert_eq!(fd.kind, OpKind::SetChr4r as u8);
            assert_eq!((fd.aux, fd.a, fd.b), (0x10, 0x0000, 0));
            let rom = &plan.ops[14 + call * 2];
            assert_eq!(rom.kind, OpKind::SetChr4 as u8);
            assert_eq!((rom.a, rom.b), (0x1000, 1));
        }
        assert_eq!(plan.ops[29].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[29].a, 1);
        assert_eq!(m.expr0(), 0xFD);
        let mut body = [0u8; 16];
        assert_eq!(m.snapshot_into(&mut body).unwrap(), 16);
        assert_eq!(
            body,
            [
                0xA5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn mapper134_power_uses_its_wraps_and_installs_the_6001_handler() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(134, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        assert_eq!(plan.len as usize, 19);
        // generic 5, then FixPRG with M134PW (EXPREGS[0]=0): &0x1F
        assert_eq!(plan.ops[5].kind, OpKind::SetPrg8 as u8);
        assert_eq!((plan.ops[5].a, plan.ops[5].b), (0x8000, 0));
        assert_eq!((plan.ops[6].a, plan.ops[6].b), (0xC000, 0x1E));
        assert_eq!((plan.ops[7].a, plan.ops[7].b), (0xA000, 1));
        assert_eq!((plan.ops[8].a, plan.ops[8].b), (0xE000, 0x1F));
        // FixCHR with M134CW (EXPREGS[0]=0) → 8 SetChr1
        for i in 0..8 {
            let op = &plan.ops[9 + i];
            assert_eq!(op.kind, OpKind::SetChr1 as u8);
        }
        assert_eq!(plan.ops[17].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[17].a, 1);
        assert_eq!(plan.ops[18].kind, OpKind::InstallWrite as u8);
        assert_eq!(plan.ops[18].aux, HANDLER_MMC3_M134_WRITE);
        assert_eq!((plan.ops[18].a, plan.ops[18].b), (0x6001, 0x6001));
        // 16-byte MapperStrategyA body
        let mut body = [0u8; 16];
        assert_eq!(m.snapshot_into(&mut body).unwrap(), 16);
        assert_eq!(&body[0..4], &134u32.to_le_bytes());
        assert_eq!(&body[4..16], &[0u8; 12]);
    }

    #[test]
    fn write_dispatch_matches_legacy_handlers() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(4, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();

        // $8000: bit7 changes → FixCHR(cbase=0x1000); cmd becomes 0x80
        m.write_into(0x8000, 0x80, 0, &mut plan).unwrap();
        assert_eq!(plan.len as usize, 9);
        assert_eq!(m.cmd(), 0x80);
        // ops 0..8 are SetChr1 at cbase=0x1000; op 8 mwrap SetMirror(1)
        assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 0));
        assert_eq!((plan.ops[7].a, plan.ops[7].b), (0x0C00, 7));
        assert_eq!(plan.ops[8].kind, OpKind::SetMirror as u8);

        // $8001 with cmd&7==0: DRegBuf[0]=5 → two cwrap ops
        m.write_into(0x8001, 5, 0, &mut plan).unwrap();
        assert_eq!(plan.len as usize, 2);
        assert_eq!(m.dreg(0), 5);
        assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 4));
        assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1400, 5));

        // $A000: mwrap → A000B=1, SetMirror((1&1)^1)=0
        m.write_into(0xA000, 1, 0, &mut plan).unwrap();
        assert_eq!(m.a000(), 1);
        assert_eq!(plan.len, 1);
        assert_eq!(plan.ops[0].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[0].a, 0);

        // $A001: state only
        m.write_into(0xA001, 0x5A, 0, &mut plan).unwrap();
        assert_eq!(m.a001(), 0x5A);
        assert_eq!(plan.len, 0);

        // $8000 with bit6 change triggers FixPRG (4 ops, no mwrap)
        m.write_into(0x8000, 0xC0, 0, &mut plan).unwrap();
        assert_eq!(plan.len as usize, 4);
        assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
        assert_eq!(m.cmd(), 0xC0);

        // KT008 hack write: A&3==0 → fix_prg (4 ops)
        m.write_into(0x5000, 0x04, 0, &mut plan).unwrap();
        assert_eq!(m.kt_extra(), 4);
        assert_eq!(plan.len as usize, 4);
        m.write_into(0x5001, 0x08, 0, &mut plan).unwrap();
        assert_eq!(m.kt_extra(), 4);
        assert_eq!(plan.len, 0);

        // IRQ writes
        m.write_into(0xC000, 0x33, 0, &mut plan).unwrap();
        assert_eq!(m.irql(), 0x33);
        m.write_into(0xC001, 1, 0, &mut plan).unwrap();
        assert_eq!(m.irqr(), 1);
        m.write_into(0xE001, 1, 0, &mut plan).unwrap();
        assert_eq!(m.irqa(), 1);
        // status helper $A001 shouldn't be reached on 134-only address 0x6001
        m.write_into(0x6001, 0x77, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
        m.write_into(0xE000, 0, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 1);
        assert_eq!(plan.ops[0].kind, OpKind::IrqEnd as u8);
        assert_eq!(plan.ops[0].aux, 1);
        assert_eq!(m.irqa(), 0);
    }

    #[test]
    fn board134_6001_write_uses_expr_bits_in_chr_then_prg_order() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(134, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        m.write_into(0x6001, 0x22, 0, &mut plan).unwrap();
        assert_eq!(m.expr0(), 0x22);
        // CHR first: 8 SetChr1 with (V|((0x22&0x20)<<3)=0x100) applied to even/odd masks
        // Registers default: 0,2,4,5,6,7,0,1 → values masked with 0x100 => 0x100..0x107
        assert_eq!(plan.ops[0].kind, OpKind::SetChr1 as u8);
        assert_eq!(plan.ops[0].b, 0x100);
        assert_eq!(plan.ops[1].b, 0x101);
        assert_eq!(plan.ops[7].b, 0x107);
        // FixCHR ends with mwrap SetMirror (op 8), then 4 FixPRG ops.
        assert_eq!(plan.ops[8].kind, OpKind::SetMirror as u8);
        assert_eq!(plan.ops[9].kind, OpKind::SetPrg8 as u8);
        assert_eq!(plan.ops[9].b, 0x20);
        assert_eq!(plan.ops[10].b, 0x3E);
        assert_eq!(plan.ops[11].b, 0x21);
        assert_eq!(plan.ops[12].b, 0x3F);
        assert_eq!(plan.len as usize, 13);
    }

    #[test]
    fn hblank_clock_and_hook_variants() {
        let _l = lock();
        let _g = ProcGuard::new();
        // Normal: one clock per event.
        let mut m = Mmc3::new(spec(4, 0)).unwrap();
        let mut plan = Plan::new();
        m.set_irql(2);
        m.set_irqc(0);
        m.set_irqr(1);
        m.set_irqa(1);
        m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
        assert_eq!(m.irqc(), 2);
        assert_eq!(plan.len, 0);
        m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
        assert_eq!(m.irqc(), 1);
        assert_eq!(plan.len, 0);
        m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
        assert_eq!(m.irqc(), 0);
        assert_eq!(plan.len, 1);
        assert_eq!(plan.ops[0].kind, OpKind::IrqBegin as u8);
        assert_eq!(plan.ops[0].aux, 1);

        // KickMaster: two clocks on scanline_ref==238
        let mut kick = Mmc3::new(spec(4, 0x5104833e)).unwrap();
        assert_eq!(kick.hook_variant(), HOOK_HB_KICKMASTER);
        kick.set_irqc(5);
        kick.event_into(EVENT_HBLANK, 238, 238, &mut plan).unwrap();
        assert_eq!(kick.irqc(), 3, "two clocks on line 238");
        kick.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
        assert_eq!(kick.irqc(), 2, "one clock elsewhere");

        // PAL Star Wars: two clocks on scanline_ref==240
        let mut pal = Mmc3::new(spec(165, 0xfcd772eb)).unwrap();
        assert_eq!(pal.hook_variant(), HOOK_HB_PALSTARWARS);
        pal.set_irqc(5);
        pal.event_into(EVENT_HBLANK, 240, 240, &mut plan).unwrap();
        assert_eq!(pal.irqc(), 3);
        pal.event_into(EVENT_HBLANK, 238, 238, &mut plan).unwrap();
        assert_eq!(pal.irqc(), 2);
    }

    #[test]
    fn ppu_chr_read_hook_drives_board165_only() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(165, 0)).unwrap();
        let mut plan = Plan::new();
        // Power leaves (0,4) in DRegBuf[0], DRegBuf[2] and EXPREGS[0]=0xFD.
        m.power_into(&mut plan).unwrap();
        // FD event: DRegBuf[0]=0 → SetChr4r(0x10,0,0); DRegBuf[2]=4 → SetChr4(0x1000,1)
        m.event_into(EVENT_PPU_CHR_READ, 0x1FD0, 0, &mut plan).unwrap();
        assert_eq!(plan.len as usize, 2);
        assert_eq!(plan.ops[0].kind, OpKind::SetChr4r as u8);
        assert_eq!((plan.ops[0].aux, plan.ops[0].a, plan.ops[0].b), (0x10, 0, 0));
        assert_eq!(plan.ops[1].kind, OpKind::SetChr4 as u8);
        assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1000, 1));

        // FE event uses DRegBuf[1]=2 -> 2>>2=0 -> SetChr4r? M165CW(0,2): V!=0 -> SetChr4(0,0)
        m.event_into(EVENT_PPU_CHR_READ, 0x1FE0, 0, &mut plan).unwrap();
        assert_eq!(m.expr0(), 0xFE);
        assert_eq!(plan.len as usize, 2);
        assert_eq!(plan.ops[0].kind, OpKind::SetChr4 as u8);
        assert_eq!((plan.ops[0].a, plan.ops[0].b), (0, 0));
        // DRegBuf[4]=6 -> 6>>2=1
        assert_eq!(plan.ops[1].kind, OpKind::SetChr4 as u8);
        assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1000, 1));

        // Non-matching address: empty.
        m.event_into(EVENT_PPU_CHR_READ, 0x1FC0, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);

        // Board 4 ignores PpuChrRead.
        let mut m4 = Mmc3::new(spec(4, 0)).unwrap();
        m4.event_into(EVENT_PPU_CHR_READ, 0x1FD0, 0, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn reset_and_resync_plans() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(134, 0)).unwrap();
        let mut plan = Plan::new();
        m.power_into(&mut plan).unwrap();
        // dirty state
        m.set_expr0(0x5A);
        m.set_dreg(3, 0x77);
        m.set_cmd(0x40);
        m.reset_into(&mut plan).unwrap();
        assert_eq!(m.expr0(), 0);
        assert_eq!(m.cmd(), 0);
        assert_eq!(m.dreg(3), 5);
        assert_eq!(plan.len as usize, 13); // FixPRG 4 + FixCHR 8 + mwrap 1

        // Resync uses current cmd: set cmd=0x40 → FixPRG(0x40) branches bit0x40
        m.set_cmd(0x40);
        m.resync_into(&mut plan).unwrap();
        assert_eq!(plan.len as usize, 13);
        assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
        assert_eq!((plan.ops[0].a, plan.ops[0].b), (0xC000, 0)); // dreg[6] with 0x40 branch
        assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x8000, 0x1E));
    }

    #[test]
    fn snapshot_refuses_short_buffers() {
        let _l = lock();
        let _g = ProcGuard::new();
        let mut m = Mmc3::new(spec(4, 0)).unwrap();
        let mut dst = [0xAAu8; 16];
        assert_eq!(m.snapshot_into(&mut dst), Err(MapperError::BadState));
        assert_eq!(dst, [0xAAu8; 16]);
        assert_eq!(m.snapshot_into(&mut dst[..]), Err(MapperError::BadState));
    }
}
