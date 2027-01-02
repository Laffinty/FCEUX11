//! The one C ABI of the mapper core.
//!
//! Before P1 each family had its own surface: `fceux11_mapper0_*` (6 symbols,
//! `Mapper0Spec` / `Mapper0Init`) and `fceux11_mapper_latch_*` (8 symbols,
//! `LatchSpec` / `LatchInit`). Adding a family therefore cost a second ABI.
//! P1 collapses them into this one board-parameterised set: the C++ side fills
//! one [`MapperSpec`] and calls one set of symbols, and the board is resolved
//! once, in `fceux11_mapper_create`.
//!
//! Every function here is `#[unsafe(no_mangle)]` and takes raw pointers, so
//! each one null-checks its own arguments and returns an error code rather
//! than panicking: the release profile is `panic = "abort"`, and a panic
//! across this boundary would take the emulator down instead of failing the
//! ROM load.
//!
//! # Ownership rules, in one place
//!
//! * `fceux11_mapper_create` allocates the context **and** the WRAM. C++
//!   receives both; it never frees the WRAM.
//! * The WRAM address is stable for the life of the context.
//! * For the datalatch family the **latch byte** lives in its own heap cell
//!   inside the context. `create` hands out its address so C++ can register it
//!   as the one-byte ex-state `"LATC"` — exactly like legacy registers
//!   `&latche`. The byte is therefore shared between Rust and C++: Rust writes
//!   it on every latch write, and the savestate loader writes it directly when
//!   a state is loaded. `fceux11_mapper_resync` then re-applies the mapping for
//!   whatever value is in the byte. NROM has no such byte and reports null.
//! * `fceux11_mapper_close` is the only release point, and it must not be
//!   called before the engine is done with the WRAM and latch pointers.
//!
//! # The bus never crosses this boundary
//!
//! The mapper computes *what* should change; the C++ executor applies it. The
//! one value Rust cannot compute is the bus byte the CPU would read at the
//! write address — Rust has no bus. So C++ reads it (`CartBR(addr)`) and
//! passes it to `fceux11_mapper_write`, which does the masking. NROM ignores
//! it.
//!
//! # The two phases NROM does not have
//!
//! `begin` and `resync` exist because the latch family needs them (legacy
//! `Latch_Init`'s NES 2.0 branch and `StateRestore`). NROM implements both as
//! an **empty plan**: its mapping is fixed at power, and replaying the power
//! ops would re-run `FCEU_CheatAddRAM` and re-install the windows, which is
//! not idempotent. The C++ NROM bridge does not call either phase, so the
//! lifecycle is byte-for-byte what it was before the ABI was unified.

use crate::core::{MapperError, MapperSpec};
use crate::dispatch::{create_board, MapperBoard};
use crate::dipswitch::Dipswitch;
use crate::events;
use crate::plan::Plan;
use crate::state_cells::{process_cell, MapperCell};
use crate::ABI_REVISION;

/// Opaque to C++. The layout is private so nothing on the other side can
/// depend on it.
pub struct MapperCtx {
    /// The board state machine. Rev 5 dispatches through the family table
    /// (`crate::dispatch`), so this is one trait object rather than an enum
    /// with a match arm per family.
    inner: Option<Box<dyn MapperBoard>>,
    /// The shared one-byte dipswitch, when the board has one.
    ///
    /// Its address is stable for the life of the context: the read handler
    /// reads it and the savestate loader writes it directly, so it lives in
    /// its own heap cell rather than inside the context struct.
    dipswitch: Option<Dipswitch>,
    /// The contiguous FFI cell table built at `create`, kept alive so the
    /// `MapperInit::cells` pointer stays valid for the context lifetime.
    cell_table: Option<Box<[MapperCell]>>,
}

impl MapperCtx {
    fn new(board: Box<dyn MapperBoard>) -> Self {
        Self {
            inner: Some(board),
            dipswitch: None,
            cell_table: None,
        }
    }

    /// A context whose board owns a dipswitch byte.
    fn with_dipswitch(board: Box<dyn MapperBoard>, dipswitch: Option<Dipswitch>) -> Self {
        Self {
            inner: Some(board),
            dipswitch,
            cell_table: None,
        }
    }

    fn with_table(
        board: Box<dyn MapperBoard>,
        dipswitch: Option<Dipswitch>,
        cell_table: Option<Box<[MapperCell]>>,
    ) -> Self {
        Self {
            inner: Some(board),
            dipswitch,
            cell_table,
        }
    }

    /// The address of the shared dipswitch byte, or null when the board has
    /// none. C++ registers it as the DIPSW ex-state.
    pub fn dipswitch_ptr(&mut self) -> *mut u8 {
        match self.dipswitch.as_mut() {
            Some(d) => d.ptr(),
            None => std::ptr::null_mut(),
        }
    }

    /// Release the cartridge. Idempotent.
    pub fn close(&mut self) {
        self.inner = None;
    }

    fn board(&self) -> Result<&(dyn MapperBoard + 'static), MapperError> {
        self.inner.as_deref().ok_or(MapperError::BadState)
    }

    fn board_mut(&mut self) -> Result<&mut (dyn MapperBoard + 'static), MapperError> {
        self.inner.as_deref_mut().ok_or(MapperError::BadState)
    }
}

/// What `fceux11_mapper_create` hands back.
#[repr(C)]
#[derive(Debug)]
pub struct MapperInit {
    /// Opaque context. Never null on success.
    pub ctx: *mut MapperCtx,
    /// WRAM base. Stable until `fceux11_mapper_close`; null when the cart has
    /// no WRAM.
    pub wram: *mut u8,
    /// WRAM length in bytes; 0 when the cart has no WRAM.
    pub wram_len: u32,
    /// Length in bytes of the latch cell at `latche_ptr`: 1 for the datalatch
    /// family, 2 for the addrlatch family (a 16-bit latch), 0 for NROM.
    /// C++ uses it as the `AddExState(..., len, ...)` width for `"LATC"`.
    pub latche_len: u32,
    /// Stable address of the live latch cell — register it as the `"LATC"`
    /// ex-state. Null for NROM, which has no latch byte.
    pub latche_ptr: *mut u8,
    /// Stable address of the shared 1-byte dipswitch — register it as the
    /// `"DIPSW"` ex-state. Null when the board has no dipswitch.
    pub dipswitch_ptr: *mut u8,
    /// Non-zero when the bus-conflict behaviour is active.
    pub bus_conflict: u8,
    /// Non-zero when the cart has a WRAM window.
    pub wram_enabled: u8,
    /// Non-zero when the cart is battery-backed (header byte 6 bit 1).
    pub battery: u8,
    pub _pad: u8,
    /// The board's mapper number.
    pub mapper_number: u32,
    /// Optional per-context state cells (P1-b). Null when `cell_count == 0`.
    /// Each entry is `{ptr, len, tag}`; C++ registers it with
    /// `AddExState(ptr, len, 0, tag)` in array order.
    pub cells: *const MapperCell,
    /// Number of entries in `cells` (0..=MAX_CELLS).
    pub cell_count: u32,
    pub _pad2: u32,
}

impl Default for MapperInit {
    fn default() -> Self {
        Self {
            ctx: std::ptr::null_mut(),
            wram: std::ptr::null_mut(),
            wram_len: 0,
            latche_len: 0,
            latche_ptr: std::ptr::null_mut(),
            dipswitch_ptr: std::ptr::null_mut(),
            bus_conflict: 0,
            wram_enabled: 0,
            battery: 0,
            _pad: 0,
            mapper_number: 0,
            cells: std::ptr::null(),
            cell_count: 0,
            _pad2: 0,
        }
    }
}

/// Probe: returns the mapper ABI revision.
#[unsafe(no_mangle)]
pub extern "C" fn fceux11_mapper_probe() -> u32 {
    ABI_REVISION
}

/// Create a cartridge of the board `spec.board` names and allocate its WRAM
/// (if it has one).
///
/// Returns 0 on success or a negative [`MapperError::code`]. On failure `out`
/// is left zeroed and nothing is allocated.
///
/// # Safety
/// `spec` must point to a readable [`MapperSpec`] and `out` to a writable
/// [`MapperInit`]; either may be null, in which case the call fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_create(
    spec: *const MapperSpec,
    out: *mut MapperInit,
) -> i32 {
    if spec.is_null() || out.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: both pointers were null-checked; the caller guarantees the
    // pointee sizes per the documented contract.
    let spec = unsafe { *spec };
    let out = unsafe { &mut *out };
    *out = MapperInit::default();

    // The one place the board id is looked at (rev 5: the family table in
    // `dispatch.rs`, so adding a family does not touch this function).
    let mut board = match create_board(&spec) {
        Ok(board) => board,
        Err(e) => return e.code(),
    };

    // Build the per-context cell table before moving the board into the
    // context, so the FFI array and each cell's bytes keep stable addresses.
    let table: Box<[MapperCell]> = match board.cells_mut() {
        Some(cells) => cells.build_ffi(),
        None => Box::new([]),
    };
    let cell_ptr = if table.is_empty() {
        std::ptr::null()
    } else {
        table.as_ptr()
    };
    let cell_count = table.len() as u32;

    // The context-level dipswitch seam is empty today: the addrlatch boards
    // own their cell and report it through the board-level pointer below.
    let dipswitch = crate::dipswitch::board_dipswitch(spec.board);
    let cell_table = if table.is_empty() { None } else { Some(table) };

    let ctx = Box::into_raw(Box::new(MapperCtx::with_table(board, dipswitch, cell_table)));
    // SAFETY: `ctx` was just created from a `Box` and is uniquely owned here.
    let inner = unsafe { &mut *ctx };
    let meta = match inner.board_mut() {
        Ok(board) => board.meta(),
        Err(e) => return e.code(),
    };

    out.ctx = ctx;
    out.wram = meta.wram;
    out.wram_len = meta.wram_len;
    out.wram_enabled = u8::from(meta.wram_enabled);
    out.battery = u8::from(meta.battery);
    out.mapper_number = meta.mapper_number;
    out.latche_ptr = meta.latche_ptr;
    out.latche_len = meta.latche_len;
    out.dipswitch_ptr = meta.dipswitch_ptr;
    out.bus_conflict = u8::from(meta.bus_conflict);
    out.cells = cell_ptr;
    out.cell_count = cell_count;
    // The shared dipswitch byte.  A board that owns a cell (the addrlatch
    // family's mapper 60) reported it above; the context slot is the generic
    // seam for the boards that do not own one.
    if out.dipswitch_ptr.is_null() {
        out.dipswitch_ptr = inner.dipswitch_ptr();
    }
    0
}

/// Emit the init-phase bus effects (the NES 2.0 branch of legacy
/// `Latch_Init`). NROM has none and returns an empty plan.
///
/// # Safety
/// `ctx` must be a live context from `fceux11_mapper_create` and `plan` must
/// point to a writable [`Plan`]; either may be null, in which case the call
/// fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_begin(ctx: *mut MapperCtx, plan: *mut Plan) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &*ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board() {
        Ok(board) => match board.begin(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Emit the power-on mapping plan.
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_power(ctx: *mut MapperCtx, plan: *mut Plan) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board_mut() {
        Ok(board) => match board.power(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Handle a CPU write to the board's write window.
///
/// `bus_value` is the byte the CPU would read at `addr` **before** the
/// re-mapping (legacy: `CartBR(A)`). Only the datalatch family uses it, and
/// only when the board has the bus-conflict behaviour active.
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_write(
    ctx: *mut MapperCtx,
    addr: u32,
    val: u8,
    bus_value: u8,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board_mut() {
        Ok(board) => match board.write(addr, val, bus_value, plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Handle a board read handler's side effects (P3d-1). C++ performs the
/// bus reads the handler needs and passes the latched byte; the board
/// returns the mapping plan those side effects require (BMW8544).
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_read(
    ctx: *mut MapperCtx,
    addr: u32,
    bus_value: u8,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board_mut() {
        Ok(board) => match board.read(addr, bus_value, plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Re-apply the mapping for the current latch value (legacy `StateRestore`).
/// It does **not** reset the latch byte.
///
/// NROM returns an **empty plan**: see the module docs — replaying its power
/// ops would not be idempotent.
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_resync(ctx: *mut MapperCtx, plan: *mut Plan) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &*ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board() {
        Ok(board) => match board.resync(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Emit the reset-phase mapping plan (legacy `Reset` callback).
///
/// NROM has no reset logic, and the datalatch family has no reset callback on
/// the Rust path yet, so both return an **empty plan** in this phase. The
/// latch byte is deliberately left untouched: resetting it is a board-profile
/// decision (addrlatch, P2+), not a property of this entry point.
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_reset(ctx: *mut MapperCtx, plan: *mut Plan) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board_mut() {
        Ok(board) => match board.reset(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Deliver a timer / PPU event into the mapper (MMC3 framework expansion
/// P1-d, r3 = a).
///
/// `kind` is one of the kinds in `crate::events`: 1 = HBlank (a = scanline,
/// b = scanline_ref), 2 = PpuChrRead (a = A & 0x1FFF), 3 = PPU full address
/// (a = A, unmasked -- rev 6, P1-3), 4 = second scanline hook slot (a =
/// scanline, b = scanline_ref -- rev 6, P1-3).
/// An unknown kind is a hard error (BadSpec), never an ignored event.
/// Families with no timed behaviour return 0 with an empty plan.
///
/// The channel is one-way: C++ forwards events and applies the returned plan;
/// Rust can only request engine effects (including IRQ lines) through ops.
///
/// # Safety
/// Same contract as [`fceux11_mapper_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_event(
    ctx: *mut MapperCtx,
    kind: u32,
    a: u32,
    b: u32,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return MapperError::NullPointer.code();
    }
    if !events::is_known_event_kind(kind) {
        return MapperError::BadSpec.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.board_mut() {
        Ok(board) => match board.event(kind, a, b, plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Address and byte length of a process-level cell (P1-b, Q5 = a).
///
/// `id` is `FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS` (1 byte, initial 0) or
/// `FCEUX11_MAPPER_PROCESS_CELL_ISREVB` (4 bytes, initial 1). The address is
/// process-global and stable for the life of the process; it is never freed by
/// `fceux11_mapper_close` and is **not** registered as ex-state. Unknown ids
/// return null and write 0 to `out_len`.
///
/// # Safety
/// `out_len` may be null; when non-null it must point to a writable `u32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_process_cell(id: u32, out_len: *mut u32) -> *mut u8 {
    let (ptr, len) = process_cell(id);
    if !out_len.is_null() {
        // SAFETY: the caller guarantees `out_len` is writable.
        unsafe { *out_len = len };
    }
    ptr
}

/// Read a board's runtime-only byte (never part of any savestate): the MMC3
/// t-227-1 reset flag used by that board's C++ read handler. Returns 0 for a
/// null context, a closed context, or a family without the byte.
///
/// # Safety
/// `ctx` must be null or a live context from `fceux11_mapper_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_mmc3_reset_flag(ctx: *mut MapperCtx) -> u8 {
    if ctx.is_null() {
        return 0;
    }
    // SAFETY: null-checked above; the caller owns a live context.
    let ctx = unsafe { &*ctx };
    match ctx.board() {
        Ok(board) => board.runtime_reset_flag(),
        Err(_) => 0,
    }
}

/// Pass the game-database PRG bonus mask to an fk23c board (runtime-only, not
/// saved in any savestate). Returns 0 on success or a negative mapper error.
///
/// # Safety
/// `ctx` must be null or a live context from `fceux11_mapper_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_mmc3_set_prg_mask(ctx: *mut MapperCtx, mask: u8) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context.
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.set_mmc3_prg_mask(mask);
            0
        }
        Err(e) => e.code(),
    }
}

/// Write the state body: 16 bytes for NROM, 17 for the datalatch family.
/// Returns bytes written, or 0 on failure (null arguments, a closed context,
/// or a `cap` below that board's body length).
///
/// # Safety
/// `ctx` must be a live context and `dst` must point to at least `cap`
/// writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_snapshot(
    ctx: *const MapperCtx,
    dst: *mut u8,
    cap: u32,
) -> u32 {
    if ctx.is_null() || dst.is_null() {
        return 0;
    }
    // SAFETY: null-checked above; the caller owns a live context.
    let ctx = unsafe { &*ctx };
    // The body length is a property of the board (16 bytes for mappers 38/93,
    // 17 for every other latch board, 16 for NROM), so it has to be known
    // before the destination slice is built.
    let need = match ctx.board() {
        Ok(board) => board.state_len(),
        Err(_) => return 0,
    };
    if (cap as usize) < need {
        return 0;
    }
    // SAFETY: null-checked; `cap` was checked against the board's body length,
    // and the caller guarantees `dst` covers it.
    let dst = unsafe { std::slice::from_raw_parts_mut(dst, cap as usize) };
    match ctx.board() {
        Ok(board) => board.snapshot(dst).unwrap_or(0) as u32,
        Err(_) => 0,
    }
}

/// Release the cartridge and its WRAM. The context pointer is invalid
/// afterwards; the caller must null its own copy.
///
/// # Safety
/// `ctx` must come from `fceux11_mapper_create` and must not be used again.
/// A null pointer is accepted and ignored.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_close(ctx: *mut MapperCtx) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: the pointer came from Box::into_raw in `create`, and the caller
    // promises not to reuse it. Reclaiming it twice is the caller's bug, the
    // same as any C free.
drop(unsafe { Box::from_raw(ctx) });
}

// ---------------------------------------------------------------------------
// Rev 6 entry points — P1-0 "ABI freeze"
//
// The signatures below are the **frozen** rev-6 contract.  The shapes are
// decided once, here, so that the behavioural commits that follow (P1-1 for
// the CPU tick, P1-2 for the expansion audio) cannot cause another ABI bump.
//
// Status convention — every rev-6 entry point returns `i32`:
//   0       success, and for the tick "no IRQ requested"
//   > 0     success with a request (tick: 1 = assert the external IRQ line)
//   < 0     hard error (never a silent no-op)
//
// An entry point that is not wired yet returns `ABI_REV6_NOT_WIRED` (-1).
// Returning "success / no IRQ" instead would break parity on the first
// migrated CPU-tick board **without any error surfacing** — the exact
// failure mode the framework's "unknown == hard error" rule exists to stop.
//
// The rev-6 surface is **additive**: no layout changed (`aux` stays `u8`,
// `MAX_CELLS` stays 24, `MAX_PLAN_OPS` stays 32), so the four already
// migrated families are untouched.
//
// # Safety
// `ctx` must be a live context from `fceux11_mapper_create` or null (which
// is reported as an error, never dereferenced).  `out` must point to `count`
// writable `i32` slots or be null (also an error).
// ---------------------------------------------------------------------------

/// Rev 6 status: the entry point exists but is not wired yet.
pub const ABI_REV6_NOT_WIRED: i32 = -1;

/// Tick result: no IRQ requested.
pub const TICK_RESULT_NO_IRQ: i32 = 0;

/// Tick result: assert the external IRQ line (`X6502_IRQBegin(FCEU_IQEXT)`).
pub const TICK_RESULT_IRQ_EXTERNAL: i32 = 1;

/// The frozen rev-6 symbol list (names only — the signatures live in the
/// functions below and are locked by the C++ side's compile-time asserts).
/// Adding an eighth symbol is an ABI change and needs a revision bump.
pub const REV6_ENTRY_POINTS: [&str; 7] = [
    "fceux11_mapper_tick",
    "fceux11_mapper_audio_fill",
    "fceux11_mapper_audio_neo_fill",
    "fceux11_mapper_audio_hi_fill",
    "fceux11_mapper_audio_hi_sync",
    "fceux11_mapper_audio_region_changed",
    "fceux11_mapper_audio_kill",
];

/// The additive rev-7 surface: exactly one read-only clock entry (P2-2).
///
/// Rev 7 adds no layout change and rewrites none of the frozen rev-6
/// signatures; the seven rev-6 names stay byte-for-byte what they were.
pub const REV7_ENTRY_POINTS: [&str; 1] = ["fceux11_mapper_audio_set_clock"];

/// **Rev 6** — the per-instruction CPU tick entry point.
///
/// Called once per executed instruction with the cycle count of that
/// instruction (`cycles`), mirroring the legacy `g_cpu.set_map_irq_hook`
/// hook exactly: same call site, same frequency, same payload.  Rust owns
/// the cycle counter and decides when the IRQ line must be asserted; C++
/// executes the assertion (returns [`TICK_RESULT_IRQ_EXTERNAL`]).
///
/// The entry point is **pure**: no allocation, no callback into C++, no bus
/// access, no plan — the purity guard is G13.
///
/// Wired in P1-1: the board decides (trait `tick`), C++ executes.
///
/// # Safety
/// `ctx` must be a live context or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_tick(ctx: *mut MapperCtx, cycles: u32) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context.
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            if board.tick(cycles) {
                TICK_RESULT_IRQ_EXTERNAL
            } else {
                TICK_RESULT_NO_IRQ
            }
        }
        Err(e) => e.code(),
    }
}

/// The engine's LQ expansion buffer is `Wave` (2048 + 512 i32 slots) and
/// the HQ buffer is `WaveHi` (40000 slots) -- see `src/apu.h`.  The LQ
/// path counts in the v domain (16 v-steps per output slot), so its ceiling
/// in that domain is 2560 * 16 = 40960 -- exactly the bound the legacy
/// `Vrc6Audio::do_sqv` relied on when it wrote `Wave[V >> 4]` for V < end.
const LQ_SLOT_CAPACITY: u32 = 2048 + 512;
const LQ_V_DOMAIN_CEILING: u32 = LQ_SLOT_CAPACITY * 16;
const HQ_SLOT_CAPACITY: u32 = 40000;

/// Build the caller's LQ output slice.
///
/// `end` is the frame's sample end in the v domain (the legacy
/// `(SOUNDTS << 16) / soundtsinc` value).  The engine's LQ buffer holds one
/// i32 per output *slot*, so the caller owns ceil(end / 16) of them -- the
/// legacy board wrote `Wave[V >> 4]` for V < end.  Building a slice of
/// `end` elements (what this used to do) claimed 16x the memory the engine
/// actually owns, which is undefined behaviour even when every write landed
/// inside the buffer.
///
/// # Safety
/// When out is non-null it must point to at least ceil(end / 16) writable
/// i32 slots.
unsafe fn audio_out_lq<'a>(end: u32, out: *mut i32) -> Option<&'a mut [i32]> {
    if end == 0 {
        return Some(&mut []);
    }
    if out.is_null() {
        return None;
    }
    if end > LQ_V_DOMAIN_CEILING {
        // Would run past the engine's Wave buffer.  A hard error, never a
        // clamp: a silently truncated fill is a wrong mix, not an error.
        return None;
    }
    let slots = ((end as usize) + 15) / 16;
    // SAFETY: the caller guarantees at least `slots` writable slots behind out.
    Some(unsafe { std::slice::from_raw_parts_mut(out, slots) })
}

/// Build the caller's HQ output slice (the HQ path already counts in slots).
///
/// # Safety
/// When out is non-null it must point to at least count writable i32 slots.
unsafe fn audio_out_hq<'a>(count: u32, out: *mut i32) -> Option<&'a mut [i32]> {
    if count == 0 {
        return Some(&mut []);
    }
    if out.is_null() {
        return None;
    }
    if count > HQ_SLOT_CAPACITY {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts_mut(out, count as usize) })
}

/// **Rev 6** -- expansion audio, low-quality mix path.
///
/// Wired in P1-2: the board decides (trait audio_fill), C++ executes.
/// The count argument is the frame's sample-end position end (the legacy
/// (SOUNDTS << 16) / soundtsinc value); out is the engine's Wave buffer,
/// so an LQ board writes out[v >> 4] for v in [its cursor, end).  The slice
/// the board receives holds ceil(end / 16) output slots (the engine's Wave
/// buffer has 2560 of them), and the v-domain end is passed separately so
/// the board still stops exactly where the legacy code stopped.
///
/// Mirrors EXPSOUND::Fill / ExpansionAudio::fill.
///
/// # Safety
/// ctx must be a live context or null; out must point to count writable
/// i32 slots or be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_fill(
    ctx: *mut MapperCtx,
    count: u32,
    out: *mut i32,
) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    if count != 0 && out.is_null() {
        return MapperError::NullPointer.code();
    }
    let Some(buf) = (unsafe { audio_out_lq(count, out) }) else {
        return MapperError::BadState.code();
    };
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_fill(buf, count as i32);
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 6** -- expansion audio, VRC7-style LQ path.
///
/// Wired in P1-2.  Mirrors EXPSOUND::NeoFill / ExpansionAudio::neo_fill.
///
/// # Safety
/// Same contract as fceux11_mapper_audio_fill.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_neo_fill(
    ctx: *mut MapperCtx,
    count: u32,
    out: *mut i32,
) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    if count != 0 && out.is_null() {
        return MapperError::NullPointer.code();
    }
    let Some(buf) = (unsafe { audio_out_lq(count, out) }) else {
        return MapperError::BadState.code();
    };
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_neo_fill(buf, count as i32);
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 6** -- expansion audio, high-quality mix path.
///
/// Wired in P1-2.  Mirrors EXPSOUND::HiFill / ExpansionAudio::hi_fill.
/// out holds count mono i32 slots in the engine's WaveHi domain; count is
/// the frame's sample-end position end.
///
/// # Safety
/// Same contract as fceux11_mapper_audio_fill.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_hi_fill(
    ctx: *mut MapperCtx,
    count: u32,
    out: *mut i32,
) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    if count != 0 && out.is_null() {
        return MapperError::NullPointer.code();
    }
    let Some(buf) = (unsafe { audio_out_hq(count, out) }) else {
        return MapperError::BadState.code();
    };
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_hi_fill(buf);
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 6** -- expansion audio, HQ resync after the filter.
///
/// Wired in P1-2.  Mirrors EXPSOUND::HiSync / ExpansionAudio::hi_sync; ts
/// is the engine's timestamp passed to the legacy hook.
///
/// # Safety
/// ctx must be a live context or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_hi_sync(ctx: *mut MapperCtx, ts: i32) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_hi_sync(ts);
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 6** -- expansion audio, region / sample-rate change.
///
/// Wired in P1-2.  Mirrors EXPSOUND::RChange / ExpansionAudio::region_changed.
///
/// # Safety
/// ctx must be a live context or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_region_changed(ctx: *mut MapperCtx) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_region_changed();
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 6** -- expansion audio, cleanup (e.g. the VRC7 OPLL's OPLL_free).
///
/// Wired in P1-2.  Mirrors EXPSOUND::Kill / ExpansionAudio::kill.
///
/// # Safety
/// ctx must be a live context or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_kill(ctx: *mut MapperCtx) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_kill();
            0
        }
        Err(e) => e.code(),
    }
}

/// **Rev 7** — expansion audio clock update (read-only timing input).
///
/// C++ calls this before every `audio_fill` / `audio_hi_fill` with the
/// engine's two time bases: `soundtsinc` is the 16.16 LQ sample-end divisor
/// (`end = (SOUNDTS << 16) / soundtsinc`) and `nesincsize` is the LQ phase
/// accumulator step (`vcount -= nesincsize`).  The board stores them in its
/// own clock fields; nothing else is touched — no output buffer, no plan, no
/// callback, so guard G14 still has exactly the six buffer-taking entries.
/// A null context is a hard error, never a silent success.
///
/// # Safety
/// `ctx` must be a live context or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_audio_set_clock(
    ctx: *mut MapperCtx,
    soundtsinc: u32,
    nesincsize: i32,
) -> i32 {
    if ctx.is_null() {
        return MapperError::NullPointer.code();
    }
    let ctx = unsafe { &mut *ctx };
    match ctx.board_mut() {
        Ok(board) => {
            board.audio_set_clock(soundtsinc, nesincsize);
            0
        }
        Err(e) => e.code(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::latch::STATE_LEN;
    use crate::boards::nrom::Nrom;

    fn nrom_spec() -> MapperSpec {
        MapperSpec {
            board: 0,
            mapper_number: 0,
            prg_banks_16k: 2,
            chr_banks_8k: 1,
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

    fn latch_spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 0,
            prg_banks_16k: 0,
            chr_banks_8k: 0,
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

#[test]
    fn probe_returns_abi_revision() {
        assert_eq!(fceux11_mapper_probe(), crate::ABI_REVISION);
    }

    // ---- rev 6 (P1-0 ABI freeze) ----------------------------------------

    #[test]
    fn the_rev6_surface_has_exactly_seven_entry_points() {
        // Adding an eighth rev-6 symbol is an ABI change: it must go through
        // a revision bump, not through a silent extension of this list.
        assert_eq!(REV6_ENTRY_POINTS.len(), 7);
        let mut sorted: Vec<&str> = REV6_ENTRY_POINTS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 7, "rev 6 symbol names must be unique");
        for name in REV6_ENTRY_POINTS {
            assert!(name.starts_with("fceux11_mapper_"), "{}", name);
        }
    }

    #[test]
    fn the_rev6_entries_are_wired_and_reject_a_null_context() {
        // P1-1 wired the CPU tick; P1-2 wired the six audio entries.  Every
        // rev-6 entry now answers with a result for a live context, and a
        // null context is always a hard error -- never a silent success.
        let ctx = std::ptr::null_mut::<MapperCtx>();
        let mut buf = [0i32; 4];
        let out = buf.as_mut_ptr();
        assert!(unsafe { fceux11_mapper_tick(ctx, 1) } < 0);
        assert!(unsafe { fceux11_mapper_audio_fill(ctx, 4, out) } < 0);
        assert!(unsafe { fceux11_mapper_audio_neo_fill(ctx, 4, out) } < 0);
        assert!(unsafe { fceux11_mapper_audio_hi_fill(ctx, 4, out) } < 0);
        assert!(unsafe { fceux11_mapper_audio_hi_sync(ctx, 0) } < 0);
        assert!(unsafe { fceux11_mapper_audio_region_changed(ctx) } < 0);
        assert!(unsafe { fceux11_mapper_audio_kill(ctx) } < 0);
    }

    #[test]
    fn the_lq_slice_is_the_slot_count_and_the_engine_cap_is_enforced() {
        // P0-b S-14 / N-05: the LQ path counts in the v domain (16 v-steps per
        // output slot), so the slice the board gets must hold ceil(end / 16)
        // slots -- the engine's Wave buffer only has 2560 of them.  The old
        // code built a slice of `end` elements and claimed 16x the memory the
        // engine owns (undefined behaviour even when every write was inside).
        let mut wave = [0i32; 2560];
        let out = wave.as_mut_ptr();
        // 11_740 v-steps is 734 slots -- inside Wave.
        let slice = unsafe { audio_out_lq(11_740, out) }.expect("734 slots fit");
        assert_eq!(slice.len(), 734, "the LQ slice is the slot count, not the v-domain end");
        // 40_960 v-steps is exactly 2560 slots: still allowed.
        assert_eq!(unsafe { audio_out_lq(40_960, out) }.map(|s| s.len()), Some(2560));
        // One v-step more needs slot 2561 -> refused, never clamped.
        assert!(unsafe { audio_out_lq(40_961, out) }.is_none());
        // count == 0 is a no-op even with a null buffer.
        assert_eq!(unsafe { audio_out_lq(0, std::ptr::null_mut()) }.map(|s| s.len()), Some(0));
        // The HQ path already counts in slots and is capped at WaveHi's 40_000.
        let mut wavehi = vec![0i32; 40_000];
        let hout = wavehi.as_mut_ptr();
        assert_eq!(unsafe { audio_out_hq(40_000, hout) }.map(|s| s.len()), Some(40_000));
        assert!(unsafe { audio_out_hq(40_001, hout) }.is_none());
    }

    #[test]
    fn the_rev6_audio_entry_points_do_not_touch_the_output_buffer() {
        // Guard G14: Rust only writes into the caller's buffer.  A board with
        // no audio logic (the trait default) must leave the buffer untouched.
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let ctx = init.ctx;
        let mut buf = [7i32; 4];
        let out = buf.as_mut_ptr();
        assert_eq!(unsafe { fceux11_mapper_audio_fill(ctx, 4, out) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_neo_fill(ctx, 4, out) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_hi_fill(ctx, 4, out) }, 0);
        assert_eq!(buf, [7i32; 4]);
        // A null buffer with a non-zero count is a hard error; count == 0 is
        // a no-op even with a null buffer.
        assert!(unsafe { fceux11_mapper_audio_fill(ctx, 4, std::ptr::null_mut()) } < 0);
        assert!(unsafe { fceux11_mapper_audio_neo_fill(ctx, 4, std::ptr::null_mut()) } < 0);
        assert!(unsafe { fceux11_mapper_audio_hi_fill(ctx, 4, std::ptr::null_mut()) } < 0);
        assert_eq!(unsafe { fceux11_mapper_audio_fill(ctx, 0, std::ptr::null_mut()) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_hi_sync(ctx, 0) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_region_changed(ctx) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_kill(ctx) }, 0);
        unsafe { fceux11_mapper_close(ctx) };
    }

    #[test]
    fn the_tick_entry_is_wired_and_a_quiet_board_requests_no_irq() {
        // P1-1 wired the CPU tick.  With a live context it must answer with a
        // result (no IRQ for a board that has no tick logic), not the
        // "not wired" sentinel; a null context is an error.
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let ctx = init.ctx;
        assert!(!ctx.is_null());
        assert_eq!(unsafe { fceux11_mapper_tick(ctx, 1) }, TICK_RESULT_NO_IRQ);
        assert_eq!(unsafe { fceux11_mapper_tick(ctx, 12345) }, TICK_RESULT_NO_IRQ);
        assert!(unsafe { fceux11_mapper_tick(std::ptr::null_mut(), 1) } < 0);
        unsafe { fceux11_mapper_close(ctx) };
    }

    #[test]
    fn tick_impls_stay_pure() {
        // Guard G13: the per-instruction tick may only count and raise the IRQ
        // mask.  The trait signature gives tick no plan, no bus and no
        // allocator; this scan keeps future board implementations honest --
        // a tick that allocates or produces a plan would run on the hottest
        // path in the emulator.
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        out.push(p);
                    }
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let mut checked = 0usize;
        for file in &files {
            let src = std::fs::read_to_string(file).unwrap_or_default();
            let mut from = 0usize;
            while let Some(i) = src[from..].find("fn tick(") {
                let at = from + i;
                let open = match src[at..].find('{') {
                    Some(x) => at + x,
                    None => break,
                };
                let close = src[open..].find('}').map(|x| open + x).unwrap_or(src.len() - 1);
                let body: String = src[open..close]
                    .lines()
                    .map(|l| l.split("//").next().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("\n");
                for bad in [
                    "plan", "Plan", "Vec", "Box", "String", "vec!", "alloc", "fceu11",
                    "extern", "Bus", "bus",
                ] {
                    assert!(
                        !body.contains(bad),
                        "G13: the tick implementation touches `{}` in {}: {}",
                        bad,
                        file.display(),
                        body
                    );
                }
                checked += 1;
                from = close + 1;
            }
        }
        assert!(checked >= 1, "the trait default tick implementation must exist");
    }

    #[test]
    fn the_rev6_status_values_are_frozen() {
        assert_eq!(ABI_REV6_NOT_WIRED, -1);
        assert_eq!(TICK_RESULT_NO_IRQ, 0);
        assert_eq!(TICK_RESULT_IRQ_EXTERNAL, 1);
        // A negative status is an error, a non-negative one is a result.
        assert!(ABI_REV6_NOT_WIRED < 0);
        assert!(TICK_RESULT_NO_IRQ >= 0);
        assert!(TICK_RESULT_IRQ_EXTERNAL > 0);
    }

    /// The merged header, as `src/rust/build.rs` wrote it.
    fn merged_header() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fceux11_rust.h");
        std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("the merged header at {path} must exist: {e}"))
            .replace("\r\n", "\n")
    }

    #[test]
    fn the_rev6_prototypes_reach_the_generated_header() {
        // The C-visible prototypes ARE the rev-6 contract, so they are locked
        // here as text.
        //
        // The C++ side also locks them with compile-time asserts, but that
        // layer only fires when the C++ translation unit is recompiled --
        // and the generated header is NOT tracked by ninja (the repo's
        // documented pitfall: "ninja does not track the included header"),
        // so an incremental build can keep a stale prototype and the
        // compile-time assert would never be evaluated.  This lock lives on
        // the Rust side, where a source change always rebuilds the crate
        // that reads the header.
        //
        // Note: the header is written by the ROOT crate's build script, so a
        // root-crate build must run before this test for it to see the
        // current prototypes.
        let header = merged_header();
        for expected in [
            "int32_t fceux11_mapper_tick(struct MapperCtx *ctx, uint32_t cycles);",
            "int32_t fceux11_mapper_audio_fill(struct MapperCtx *ctx, uint32_t count, int32_t *out);",
            "int32_t fceux11_mapper_audio_neo_fill(struct MapperCtx *ctx, uint32_t count, int32_t *out);",
            "int32_t fceux11_mapper_audio_hi_fill(struct MapperCtx *ctx, uint32_t count, int32_t *out);",
            "int32_t fceux11_mapper_audio_hi_sync(struct MapperCtx *ctx, int32_t ts);",
            "int32_t fceux11_mapper_audio_region_changed(struct MapperCtx *ctx);",
            "int32_t fceux11_mapper_audio_kill(struct MapperCtx *ctx);",
        ] {
            assert!(
                header.contains(expected),
                "the generated header does not carry the frozen rev-6 prototype \
                 `{}` -- the C-visible signature is the ABI contract; if it \
                 changed, rev 7 is due.  If the header looks current but this \
                 test fails, it is stale: it is written by the ROOT crate's \
                 build script, so run a root-crate build first",
                expected
            );
        }
    }

    #[test]
    fn audio_impls_stay_one_way_and_pure() {
        // Guard G14: the audio entries may only write into the caller's
        // buffer -- no callback into C++, no plan.  The trait gives the audio
        // methods no callback and no plan parameter; this scan keeps future
        // board implementations honest.
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        out.push(p);
                    }
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let names = [
            "fn audio_fill(",
            "fn audio_neo_fill(",
            "fn audio_hi_fill(",
            "fn audio_hi_sync(",
            "fn audio_region_changed(",
            "fn audio_kill(",
        ];
        let mut checked = 0usize;
        for file in &files {
            let src = std::fs::read_to_string(file).unwrap_or_default();
            for name in names {
                let mut from = 0usize;
                while let Some(i) = src[from..].find(name) {
                    let at = from + i;
                    let open = match src[at..].find('{') {
                        Some(x) => at + x,
                        None => break,
                    };
                    let close = src[open..].find('}').map(|x| open + x).unwrap_or(src.len() - 1);
                    let body: String = src[open..close]
                        .lines()
                        .map(|l| l.split("//").next().unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join("
");
                    for bad in ["extern", "fceu11", "callback", "plan", "Plan"] {
                        assert!(
                            !body.contains(bad),
                            "G14: the audio implementation touches {} in {}: {}",
                            bad,
                            file.display(),
                            body
                        );
                    }
                    checked += 1;
                    from = close + 1;
                }
            }
        }
        assert!(checked >= 6, "the six trait default audio implementations must exist");
    }

    #[test]
    fn the_event_entry_passes_a_unmasked() {
        // P1-3: EVENT_PPU_FULL carries the full PPU address.  The event entry
        // must hand the a argument to the board unchanged -- a mask such as
        // a & 0x1FFF here would silently hide the nametable domain (kind 2's
        // contract, not kind 3's).
        let src = include_str!("ffi.rs").replace("\r\n", "\n");
        let start = src.find("pub unsafe extern \"C\" fn fceux11_mapper_event(").expect("event fn");
        let open = src[start..].find("{").map(|i| start + i).unwrap();
        let end = src[open..].find("\n}\n").map(|i| open + i).expect("event fn end");
        let body = &src[open..end];
        assert!(body.contains("board.event(kind, a, b, plan)"), "event body changed shape");
        assert!(!body.contains("0x1FFF"), "the event entry must not mask the address");
    }

    // ---- rev 7 (P2-2 vrc6 pilot): one additive clock entry ---------------

    #[test]
    fn the_rev7_surface_has_exactly_one_entry_point() {
        // Rev 7 is additive: one new symbol, and none of the seven frozen
        // rev-6 names was renamed, removed or reused for it.
        assert_eq!(REV7_ENTRY_POINTS.len(), 1);
        assert_eq!(REV7_ENTRY_POINTS[0], "fceux11_mapper_audio_set_clock");
        assert_eq!(REV6_ENTRY_POINTS.len(), 7);
        assert!(!REV6_ENTRY_POINTS.contains(&REV7_ENTRY_POINTS[0]));
        assert!(REV7_ENTRY_POINTS[0].starts_with("fceux11_mapper_"));
        assert_eq!(crate::ABI_REVISION, 7);
    }

    #[test]
    fn the_rev7_clock_entry_is_wired_and_rejects_a_null_context() {
        // Null context is always a hard error, never a silent success.
        let null = std::ptr::null_mut::<MapperCtx>();
        assert_eq!(
            unsafe { fceux11_mapper_audio_set_clock(null, 1234, 5678) },
            MapperError::NullPointer.code()
        );
        assert!(unsafe { fceux11_mapper_audio_set_clock(null, 0, 0) } < 0);

        // A default board (NROM: no audio clock logic) accepts any clock and
        // answers 0 (wired), and the entry leaves the output buffer alone.
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let ctx = init.ctx;
        assert_eq!(unsafe { fceux11_mapper_audio_set_clock(ctx, 166_223, 264_000) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_set_clock(ctx, 0, 0) }, 0);
        let mut buf = [9i32; 4];
        assert_eq!(unsafe { fceux11_mapper_audio_set_clock(ctx, 1, 2) }, 0);
        assert_eq!(unsafe { fceux11_mapper_audio_fill(ctx, 4, buf.as_mut_ptr()) }, 0);
        assert_eq!(buf, [9i32; 4]);
        unsafe { fceux11_mapper_close(ctx) };
    }

    #[test]
    fn the_rev7_clock_prototype_reaches_the_generated_header() {
        let header = merged_header();
        // cbindgen wraps a long prototype over several lines, so compare
        // against a whitespace-normalised copy of the header.
        let flat: String = header.split_whitespace().collect::<Vec<_>>().join(" ");
        let expected = "int32_t fceux11_mapper_audio_set_clock(struct MapperCtx *ctx, uint32_t soundtsinc, int32_t nesincsize);";
        assert!(
            flat.contains(expected),
            "the generated header does not carry the rev-7 prototype `{expected}` \
             -- the C-visible signature is the ABI contract; if it changed, a \
             further revision is due. If the header looks current but this test \
             fails, run a root-crate build first"
        );
        // Rev 7 is additive: the frozen rev-6 prototypes are still verbatim.
        for kept in [
            "int32_t fceux11_mapper_tick(struct MapperCtx *ctx, uint32_t cycles);",
            "int32_t fceux11_mapper_audio_fill(struct MapperCtx *ctx, uint32_t count, int32_t *out);",
            "int32_t fceux11_mapper_audio_hi_fill(struct MapperCtx *ctx, uint32_t count, int32_t *out);",
            "int32_t fceux11_mapper_audio_hi_sync(struct MapperCtx *ctx, int32_t ts);",
            "int32_t fceux11_mapper_audio_region_changed(struct MapperCtx *ctx);",
            "int32_t fceux11_mapper_audio_kill(struct MapperCtx *ctx);",
        ] {
            assert!(flat.contains(kept), "rev 7 rewrote the frozen rev-6 prototype `{kept}`");
        }
        assert!(header.contains("#define FCEUX11_MAPPER_ABI_REVISION 7\n"));
        assert!(header.contains("#define FCEUX11_MAPPER_HANDLER_VRC6_WRITE 112\n"));
    }

    #[test]
    fn the_audio_clock_impls_stay_pure() {
        // Rev 7's entry only stores the two time bases in the board's clock
        // fields: like G14 for the six buffer-taking entries, an
        // implementation may not call out, take a plan or allocate.
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        out.push(p);
                    }
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let mut checked = 0usize;
        for file in &files {
            let src = std::fs::read_to_string(file).unwrap_or_default();
            let lines: Vec<&str> = src.lines().collect();
            for (idx, line) in lines.iter().enumerate() {
                if !line.contains("fn audio_set_clock(") {
                    continue;
                }
                checked += 1;
                if line.contains("{}") {
                    continue; // single-line default: empty body, nothing to check
                }
                let mut body = String::new();
                for l in &lines[idx + 1..] {
                    if l.trim() == "}" {
                        break;
                    }
                    body.push_str(l.split("//").next().unwrap_or(""));
                    body.push('\n');
                }
                for bad in ["extern", "fceu11", "callback", "plan", "Plan", "Vec", "Box"] {
                    assert!(
                        !body.contains(bad),
                        "the rev-7 audio clock implementation touches `{}` in {}: {}",
                        bad,
                        file.display(),
                        body
                    );
                }
            }
        }
        assert!(checked >= 2, "both the trait default and the vrc6 clock must exist");
    }

    // ---- NROM (board 0) ---------------------------------------------------

    #[test]
    fn create_reports_wram_and_battery() {
        let mut s = nrom_spec();
        s.battery = 1;
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        assert!(!init.ctx.is_null());
        assert!(!init.wram.is_null());
        assert_eq!(init.wram_len, 8192);
        assert_eq!(init.wram_enabled, 1);
        assert_eq!(init.battery, 1);
        // NROM has no latch byte, no dipswitch and no bus conflict.
        assert!(init.latche_ptr.is_null());
        assert_eq!(init.latche_len, 0);
        assert!(init.dipswitch_ptr.is_null());
        assert_eq!(init.bus_conflict, 0);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn create_rejects_null_arguments() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(
            unsafe { fceux11_mapper_create(std::ptr::null(), &mut init) },
            MapperError::NullPointer.code()
        );
        assert_eq!(
            unsafe { fceux11_mapper_create(&s, std::ptr::null_mut()) },
            MapperError::NullPointer.code()
        );
    }

    #[test]
    fn create_rejects_a_bad_spec_and_leaves_out_zeroed() {
        let mut s = nrom_spec();
        s.prg_banks_16k = 0;
        let mut init = MapperInit::default();
        assert_eq!(
            unsafe { fceux11_mapper_create(&s, &mut init) },
            MapperError::BadSpec.code()
        );
        assert!(init.ctx.is_null());
        assert!(init.wram.is_null());
        assert_eq!(init.wram_len, 0);
    }

    #[test]
    fn power_through_the_abi_matches_the_core() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(unsafe { fceux11_mapper_power(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 8);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn write_through_the_abi_returns_an_empty_plan() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_write(init.ctx, 0x8000, 0x42, 0x00, &mut plan) },
            0
        );
        assert_eq!(plan.len, 0);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    /// The two phases the latch family added to the ABI must be inert for
    /// NROM — an empty plan, never a replay of `power` (which would re-run
    /// `FCEU_CheatAddRAM`).
    #[test]
    fn nrom_begin_and_resync_are_empty_plans() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(unsafe { fceux11_mapper_begin(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 0);
        assert_eq!(unsafe { fceux11_mapper_resync(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 0);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    /// The reset phase exists on every board family from P1-b on, but NROM has
    /// no reset logic: the entry point must succeed and return an empty plan,
    /// clearing any stale contents the caller left in the struct.
    #[test]
    fn reset_returns_an_empty_plan_for_nrom() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        plan.len = 3;
        assert_eq!(unsafe { fceux11_mapper_reset(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 0);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn reset_returns_an_empty_plan_for_datalatch_without_touching_the_latch() {
        let s = latch_spec(2);
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_write(init.ctx, 0x8000, 0x77, 0x00, &mut plan) },
            0
        );
        assert_eq!(unsafe { *init.latche_ptr }, 0x77);
        plan.len = 5;
        assert_eq!(unsafe { fceux11_mapper_reset(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 0, "datalatch reset returns an empty plan");
        assert_eq!(
            unsafe { *init.latche_ptr },
            0x77,
            "the reset phase must not clear the latch byte"
        );
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn reset_rejects_null_pointers() {
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_reset(std::ptr::null_mut(), &mut plan) },
            MapperError::NullPointer.code()
        );
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        assert_eq!(
            unsafe { fceux11_mapper_reset(init.ctx, std::ptr::null_mut()) },
            MapperError::NullPointer.code()
        );
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn reset_on_a_closed_context_returns_bad_state() {
        let mut ctx = MapperCtx::new(Box::new(Nrom::new(nrom_spec().nrom()).unwrap()));
        ctx.close();
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_reset(&mut ctx, &mut plan) },
            MapperError::BadState.code()
        );
    }

    #[test]
    fn snapshot_through_the_abi_writes_sixteen_bytes() {
        let mut s = nrom_spec();
        s.mirror = 1;
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut dst = [0u8; 16];
        let n = unsafe { fceux11_mapper_snapshot(init.ctx, dst.as_mut_ptr(), 16) };
        assert_eq!(n, 16);
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn snapshot_refuses_a_short_cap() {
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut dst = [0xAAu8; 16];
        let n = unsafe { fceux11_mapper_snapshot(init.ctx, dst.as_mut_ptr(), 15) };
        assert_eq!(n, 0);
        assert_eq!(dst, [0xAAu8; 16]);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn power_and_snapshot_reject_null_pointers() {
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_power(std::ptr::null_mut(), &mut plan) },
            MapperError::NullPointer.code()
        );
        let mut dst = [0u8; 16];
        assert_eq!(
            unsafe { fceux11_mapper_snapshot(std::ptr::null(), dst.as_mut_ptr(), 16) },
            0
        );
    }

    #[test]
    fn close_is_idempotent_on_the_safe_wrapper() {
        let mut ctx = MapperCtx::new(Box::new(Nrom::new(nrom_spec().nrom()).unwrap()));
        ctx.close();
        assert!(ctx.board().is_err());
        ctx.close();
        assert_eq!(ctx.board().err(), Some(MapperError::BadState));
    }

    #[test]
    fn a_closed_context_refuses_power() {
        let mut ctx = MapperCtx::new(Box::new(Nrom::new(nrom_spec().nrom()).unwrap()));
        ctx.close();
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_power(&mut ctx, &mut plan) },
            MapperError::BadState.code()
        );
    }

    #[test]
    fn closing_a_null_context_is_a_no_op() {
        unsafe { fceux11_mapper_close(std::ptr::null_mut()) };
    }

    // ---- datalatch family (boards 2 / 3 / 7 / 13) -------------------------

    #[test]
    fn create_reports_the_board_and_its_ownership() {
        for (board, mapper, wram) in [(2u32, 2u32, 0u32), (3, 3, 8192), (7, 7, 8192), (13, 13, 0)] {
            let s = latch_spec(board);
            let mut init = MapperInit::default();
            assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
            assert!(!init.ctx.is_null());
            assert!(!init.latche_ptr.is_null());
            assert_eq!(init.latche_len, 1, "datalatch latch cell is one byte");
            assert!(init.dipswitch_ptr.is_null(), "datalatch has no dipswitch");
            assert_eq!(init.mapper_number, mapper);
            assert_eq!(init.wram_len, wram);
            assert_eq!(init.wram_enabled, u8::from(wram != 0));
            unsafe { fceux11_mapper_close(init.ctx) };
        }
    }

    #[test]
    fn create_leaves_the_out_struct_zeroed_on_failure() {
        let mut s = latch_spec(2);
        // P3-3B worker A (origH01) now owns board 99, so this leg needs a board
        // no family claims; 26 is pinned unclaimed by `dispatch.rs`.
        s.board = 26;
        let mut init = MapperInit::default();
        assert_eq!(
            unsafe { fceux11_mapper_create(&s, &mut init) },
            MapperError::BadSpec.code()
        );
        assert!(init.ctx.is_null());
        assert_eq!(init.wram_len, 0);
    }

    #[test]
    fn latch_power_through_the_abi_matches_the_core() {
        let s = latch_spec(3);
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(unsafe { fceux11_mapper_power(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 7, "CNROM: sync (3) + handlers (3) + latch window (1)");
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn the_write_entry_point_applies_the_bus_conflict() {
        let mut s = latch_spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        assert_eq!(init.bus_conflict, 1);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_write(init.ctx, 0x8000, 0xA5, 0x03, &mut plan) },
            0
        );
        let mut dst = [0u8; STATE_LEN];
        assert_eq!(
            unsafe { fceux11_mapper_snapshot(init.ctx, dst.as_mut_ptr(), 17) },
            17
        );
        assert_eq!(dst[8], 0xA5 & 0x03);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn the_latch_byte_pointer_sees_the_written_value() {
        let s = latch_spec(2);
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_write(init.ctx, 0x8000, 0x77, 0x00, &mut plan) },
            0
        );
        assert_eq!(unsafe { *init.latche_ptr }, 0x77);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn latch_snapshot_refuses_a_short_cap() {
        let s = latch_spec(2);
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let mut dst = [0xAAu8; 17];
        assert_eq!(
            unsafe { fceux11_mapper_snapshot(init.ctx, dst.as_mut_ptr(), 16) },
            0
        );
        assert_eq!(dst, [0xAAu8; 17]);
        unsafe { fceux11_mapper_close(init.ctx) };
    }

    #[test]
    fn a_closed_latch_context_refuses_power() {
        let s = latch_spec(2);
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        let ctx = init.ctx;
        // Close the context WITHOUT freeing it, so the pointer stays valid.
        // Going through the FFI close would free the box, and any later use of
        // the pointer would be a use-after-free rather than a test.
        // SAFETY: `ctx` came from `create` and is not used after the final
        // `close` below.
        unsafe { (*ctx).close() };
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_power(ctx, &mut plan) },
            MapperError::BadState.code()
        );
        unsafe { fceux11_mapper_close(ctx) };
    }

    /// NROM and the datalatch family have no dipswitch byte, so the ABI
    /// reports a null pointer for them.
    #[test]
    fn create_reports_a_null_dipswitch_for_the_current_families() {
        for board in [0u32, 2, 3, 7, 13] {
            let s = if board == 0 {
                nrom_spec()
            } else {
                latch_spec(board)
            };
            let mut init = MapperInit::default();
            assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
            assert!(
                init.dipswitch_ptr.is_null(),
                "board {board} has no dipswitch byte"
            );
            unsafe { fceux11_mapper_close(init.ctx) };
        }
    }

    /// The addrlatch boards own their dipswitch cell (mapper 60 and UNIF
    /// `43272`), and `create` reports its address through the ABI; boards
    /// without one report null. This also pins the I1 fix: the board-level
    /// pointer wins over the context-level fallback.
    #[test]
    fn create_reports_the_addrlatch_dipswitch() {
        for (board, want_dip) in [
            (58u32, false),
            (60u32, true),
            (92u32, false),
            (303u32, true),
            (305u32, false),
        ] {
            let mut s = latch_spec(board);
            s.mapper_number = board;
            let mut init = MapperInit::default();
            assert_eq!(
                unsafe { fceux11_mapper_create(&s, &mut init) },
                0,
                "board {board} must create"
            );
            assert_eq!(
                !init.dipswitch_ptr.is_null(),
                want_dip,
                "board {board} dipswitch pointer"
            );
            assert_eq!(init.latche_len, 2, "board {board} latch width");
            unsafe { fceux11_mapper_close(init.ctx) };
        }
    }

    /// A context that owns a dipswitch hands out its address, and the byte is
    /// **shared**: writing through the pointer is visible to the Rust side,
    /// which is what lets C++'s read handler and the savestate loader use it.
    #[test]
    fn a_context_with_a_dipswitch_reports_its_address() {
        let mut ctx = MapperCtx::with_dipswitch(
            Box::new(Nrom::new(nrom_spec().nrom()).unwrap()),
            Some(Dipswitch::new(0x11)),
        );
        let ptr = ctx.dipswitch_ptr();
        assert!(!ptr.is_null());
        // SAFETY: the pointer comes from the cell's own heap allocation and
        // the context is alive for the whole test.
        unsafe { *ptr = 0x2A };
        assert_eq!(
            ctx.dipswitch.as_ref().unwrap().get(),
            0x2A,
            "the byte is shared, not copied"
        );
        assert_eq!(
            ctx.dipswitch.as_mut().unwrap().bump(),
            3,
            "the legacy reset advances the dipswitch and wraps at four"
        );
    }

    #[test]
    fn the_init_struct_layout_is_stable() {
        // ctx(8) wram(8) wram_len(4) latche_len(4) latche_ptr(8)
        // dipswitch_ptr(8) 4x u8 mapper_number(4), size 48.
        // P1-a filled the old 4-byte hole after `wram_len` with `latche_len`
        // and appended `dipswitch_ptr`; C++ reads this struct directly, so a
        // padding surprise would silently misalign every field. The same
        // offsets are pinned by a C++ static_assert in
        // `src/mapper_latch_rust.cpp`.
        assert_eq!(std::mem::size_of::<MapperInit>(), 64);
        assert_eq!(std::mem::align_of::<MapperInit>(), 8);
        assert_eq!(std::mem::offset_of!(MapperInit, ctx), 0);
        assert_eq!(std::mem::offset_of!(MapperInit, wram), 8);
        assert_eq!(std::mem::offset_of!(MapperInit, wram_len), 16);
        assert_eq!(std::mem::offset_of!(MapperInit, latche_len), 20);
        assert_eq!(std::mem::offset_of!(MapperInit, latche_ptr), 24);
        assert_eq!(std::mem::offset_of!(MapperInit, dipswitch_ptr), 32);
        assert_eq!(std::mem::offset_of!(MapperInit, bus_conflict), 40);
        assert_eq!(std::mem::offset_of!(MapperInit, mapper_number), 44);
        // Rev 5 (P1-b): the generic cells table.
        assert_eq!(std::mem::offset_of!(MapperInit, cells), 48);
        assert_eq!(std::mem::offset_of!(MapperInit, cell_count), 56);
        assert_eq!(std::mem::offset_of!(MapperInit, _pad2), 60);
    }

    #[test]
    fn existing_families_report_no_cells() {
        for board in [0u32, 2, 58] {
            let mut s = latch_spec(board);
            if board == 0 {
                s = nrom_spec();
            }
            let mut init = MapperInit::default();
            assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
            assert!(init.cells.is_null(), "board {board} cells pointer");
            assert_eq!(init.cell_count, 0, "board {board} cell count");
            unsafe { fceux11_mapper_close(init.ctx) };
        }
    }

    #[test]
    fn event_returns_empty_plans_for_existing_families() {
        for board in [0u32, 2, 58] {
            let s = if board == 0 {
                nrom_spec()
            } else {
                latch_spec(board)
            };
            let mut init = MapperInit::default();
            assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
            for kind in [crate::events::EVENT_HBLANK, crate::events::EVENT_PPU_CHR_READ] {
                let mut plan = Plan::new();
                plan.len = 4;
                assert_eq!(
                    unsafe { fceux11_mapper_event(init.ctx, kind, 0x100, 0x200, &mut plan) },
                    0,
                    "board {board} accepts event kind {kind}"
                );
                assert_eq!(plan.len, 0, "board {board} event plan is empty");
            }
            let mut plan = Plan::new();
            assert_eq!(
                unsafe { fceux11_mapper_event(init.ctx, 99, 0, 0, &mut plan) },
                MapperError::BadSpec.code(),
                "an unknown event kind is a hard error"
            );
            assert_eq!(
                unsafe { fceux11_mapper_event(std::ptr::null_mut(), 1, 0, 0, &mut plan) },
                MapperError::NullPointer.code()
            );
            assert_eq!(
                unsafe { fceux11_mapper_event(init.ctx, 1, 0, 0, std::ptr::null_mut()) },
                MapperError::NullPointer.code()
            );
            unsafe { fceux11_mapper_close(init.ctx) };
        }
    }

    #[test]
    fn process_cell_abi_is_process_global_and_stable() {
        let mut len = 0u32;
        let opts = unsafe { fceux11_mapper_process_cell(crate::state_cells::PROCESS_CELL_MMC3OPTS, &mut len) };
        assert!(!opts.is_null());
        assert_eq!(len, 1);
        let mut len = 0u32;
        let rev = unsafe { fceux11_mapper_process_cell(crate::state_cells::PROCESS_CELL_ISREVB, &mut len) };
        assert!(!rev.is_null());
        assert_eq!(len, 4);
        // Unknown id: null pointer and zero length.
        let mut len = 7u32;
        let bad = unsafe { fceux11_mapper_process_cell(99, &mut len) };
        assert!(bad.is_null());
        assert_eq!(len, 0);
        // Null out_len is tolerated.
        assert_eq!(
            unsafe { fceux11_mapper_process_cell(crate::state_cells::PROCESS_CELL_MMC3OPTS, std::ptr::null_mut()) },
            opts
        );
        // Create/close a context: the process-cell addresses do not change and
        // do not depend on any context.
        let s = nrom_spec();
        let mut init = MapperInit::default();
        assert_eq!(unsafe { fceux11_mapper_create(&s, &mut init) }, 0);
        assert_eq!(
            unsafe { fceux11_mapper_process_cell(crate::state_cells::PROCESS_CELL_MMC3OPTS, &mut len) },
            opts
        );
        unsafe { fceux11_mapper_close(init.ctx) };
        assert_eq!(
            unsafe { fceux11_mapper_process_cell(crate::state_cells::PROCESS_CELL_ISREVB, &mut len) },
            rev
        );
    }
}
