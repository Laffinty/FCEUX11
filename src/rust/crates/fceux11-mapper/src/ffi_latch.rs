//! C ABI surface of the datalatch family (mappers 2 / 3 / 7 / 13).
//!
//! Every function here is `#[unsafe(no_mangle)]` and takes raw pointers, so
//! each one null-checks its own arguments and returns an error code rather
//! than panicking: the release profile is `panic = "abort"`, and a panic
//! across this boundary would take the emulator down instead of failing the
//! ROM load.
//!
//! # Ownership rules, in one place
//!
//! * `fceux11_mapper_latch_create` allocates the context **and** the WRAM.
//!   C++ receives both; it never frees the WRAM.
//! * The WRAM address is stable for the life of the context.
//! * The **latch byte** lives in its own heap cell inside the context.
//!   `fceux11_mapper_latch_create` hands out its address so C++ can register
//!   it as the one-byte ex-state `"LATC"` — exactly like legacy registers
//!   `&latche`. The byte is therefore shared between Rust and C++: Rust
//!   writes it on every latch write, and the savestate loader writes it
//!   directly when a state is loaded. `fceux11_mapper_latch_resync` then
//!   re-applies the mapping for whatever value is in the byte.
//! * `fceux11_mapper_latch_close` is the only release point, and it must not
//!   be called before the engine is done with the WRAM and latch pointers.
//!
//! # The bus never crosses this boundary
//!
//! The mapper computes *what* should change; the C++ executor applies it.
//! The one value Rust cannot compute is the bus byte the CPU would read at
//! the latch address — Rust has no bus. So C++ reads it (`CartBR(addr)`) and
//! passes it to `fceux11_mapper_latch_write`, which does the masking.

use crate::latch::{Latch, LatchError, LatchSpec, STATE_LEN, WRAM_SIZE};
use crate::plan::Plan;
use crate::ABI_REVISION;

/// ABI revision of the datalatch C surface.
///
/// Independent of [`crate::ABI_REVISION`], which belongs to the mapper-0 ABI
/// and is frozen at 2: adding a *new* family does not change any existing
/// symbol's signature or layout.
pub const LATCH_ABI_REVISION: u32 = 1;

/// Opaque to C++. The layout is private so nothing on the other side can
/// depend on it.
pub struct LatchCtx {
    inner: Option<Latch>,
}

impl LatchCtx {
    fn new(latch: Latch) -> Self {
        Self { inner: Some(latch) }
    }

    /// Release the cartridge. Idempotent.
    pub fn close(&mut self) {
        self.inner = None;
    }

    fn latch(&self) -> Result<&Latch, LatchError> {
        self.inner.as_ref().ok_or(LatchError::BadState)
    }

    fn latch_mut(&mut self) -> Result<&mut Latch, LatchError> {
        self.inner.as_mut().ok_or(LatchError::BadState)
    }
}

/// What `fceux11_mapper_latch_create` hands back.
#[repr(C)]
#[derive(Debug)]
pub struct LatchInit {
    /// Opaque context. Never null on success.
    pub ctx: *mut LatchCtx,
    /// WRAM base. Stable until `fceux11_mapper_latch_close`.
    pub wram: *mut u8,
    /// WRAM length in bytes; 0 when the cart has no WRAM.
    pub wram_len: u32,
    /// Stable address of the live latch byte — register it as the `"LATC"`
    /// ex-state.
    pub latche_ptr: *mut u8,
    /// Non-zero when the bus-conflict behaviour is active.
    pub bus_conflict: u8,
    /// Non-zero when the cart has a WRAM window.
    pub wram_enabled: u8,
    /// Non-zero when the cart is battery-backed (header byte 6 bit 1).
    pub battery: u8,
    pub _pad: u8,
    /// The board's mapper number (2, 3, 7 or 13).
    pub mapper_number: u32,
}

impl Default for LatchInit {
    fn default() -> Self {
        Self {
            ctx: std::ptr::null_mut(),
            wram: std::ptr::null_mut(),
            wram_len: 0,
            latche_ptr: std::ptr::null_mut(),
            bus_conflict: 0,
            wram_enabled: 0,
            battery: 0,
            _pad: 0,
            mapper_number: 0,
        }
    }
}

/// P0 probe: returns the datalatch ABI revision.
#[unsafe(no_mangle)]
pub extern "C" fn fceux11_mapper_latch_probe() -> u32 {
    LATCH_ABI_REVISION
}

/// Create a latch cartridge and allocate its WRAM (if it has one).
///
/// Returns 0 on success or a negative [`LatchError::code`]. On failure `out`
/// is left zeroed and nothing is allocated.
///
/// # Safety
/// `spec` must point to a readable [`LatchSpec`] and `out` to a writable
/// [`LatchInit`]; either may be null, in which case the call fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_create(
    spec: *const LatchSpec,
    out: *mut LatchInit,
) -> i32 {
    if spec.is_null() || out.is_null() {
        return LatchError::NullPointer.code();
    }
    // SAFETY: both pointers were null-checked; the caller guarantees the
    // pointee sizes per the documented contract.
    let spec = unsafe { *spec };
    let out = unsafe { &mut *out };
    *out = LatchInit::default();

    let latch = match Latch::new(spec) {
        Ok(l) => l,
        Err(e) => return e.code(),
    };

    let ctx = Box::into_raw(Box::new(LatchCtx::new(latch)));
    // SAFETY: `ctx` was just created from a `Box` and is uniquely owned here.
    let latch = unsafe { &mut *ctx };
    let inner = match latch.inner.as_mut() {
        Some(l) => l,
        None => return LatchError::BadState.code(),
    };

    out.ctx = ctx;
    out.wram = inner.wram_ptr();
    out.wram_len = if inner.has_wram() { WRAM_SIZE as u32 } else { 0 };
    out.latche_ptr = inner.latche_ptr();
    out.bus_conflict = u8::from(inner.bus_conflict());
    out.wram_enabled = u8::from(inner.has_wram());
    out.battery = u8::from(inner.has_battery());
    out.mapper_number = inner.board().mapper_number();
    0
}

/// Emit the init-phase bus effects (the NES 2.0 branch of legacy
/// `Latch_Init`). Returns 0 on success, a negative error code otherwise.
///
/// # Safety
/// `ctx` must be a live context from `fceux11_mapper_latch_create` and
/// `plan` must point to a writable [`Plan`]; either may be null, in which
/// case the call fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_begin(
    ctx: *mut LatchCtx,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return LatchError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &*ctx };
    let plan = unsafe { &mut *plan };
    match ctx.latch() {
        Ok(latch) => match latch.begin(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Emit the power-on mapping plan.
///
/// # Safety
/// Same contract as [`fceux11_mapper_latch_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_power(
    ctx: *mut LatchCtx,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return LatchError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.latch_mut() {
        Ok(latch) => match latch.power(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Handle a CPU write to the latch window.
///
/// `bus_value` is the byte the CPU would read at `addr` **before** the
/// re-mapping (legacy: `CartBR(A)`). It is only used when the board has the
/// bus-conflict behaviour active.
///
/// # Safety
/// Same contract as [`fceux11_mapper_latch_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_write(
    ctx: *mut LatchCtx,
    addr: u32,
    val: u8,
    bus_value: u8,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return LatchError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.latch_mut() {
        Ok(latch) => match latch.write(addr, val, bus_value, plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Re-apply the mapping for the current latch value (legacy
/// `StateRestore`). It does **not** reset the latch byte.
///
/// # Safety
/// Same contract as [`fceux11_mapper_latch_begin`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_resync(
    ctx: *mut LatchCtx,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return LatchError::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &*ctx };
    let plan = unsafe { &mut *plan };
    match ctx.latch() {
        Ok(latch) => match latch.resync(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Write the 17-byte state body. Returns bytes written, or 0 on failure
/// (null arguments, a closed context, or `cap < 17`).
///
/// # Safety
/// `ctx` must be a live context and `dst` must point to at least `cap`
/// writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_snapshot(
    ctx: *const LatchCtx,
    dst: *mut u8,
    cap: u32,
) -> u32 {
    if ctx.is_null() || dst.is_null() {
        return 0;
    }
    if (cap as usize) < STATE_LEN {
        return 0;
    }
    // SAFETY: null-checked; `cap` was checked against STATE_LEN, and the
    // caller guarantees `dst` covers it.
    let ctx = unsafe { &*ctx };
    let dst = unsafe { std::slice::from_raw_parts_mut(dst, cap as usize) };
    match ctx.latch() {
        Ok(latch) => latch.snapshot(dst).unwrap_or(0) as u32,
        Err(_) => 0,
    }
}

/// Release the cartridge and its WRAM. The context pointer is invalid
/// afterwards; the caller must null its own copy.
///
/// # Safety
/// `ctx` must come from `fceux11_mapper_latch_create` and must not be used
/// again. A null pointer is accepted and ignored.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper_latch_close(ctx: *mut LatchCtx) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: the pointer came from Box::into_raw in `create`, and the caller
    // promises not to reuse it. Reclaiming it twice is the caller's bug, the
    // same as any C free.
    drop(unsafe { Box::from_raw(ctx) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Plan;

    fn spec(board: u32) -> LatchSpec {
        LatchSpec {
            board,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
        }
    }

    #[test]
    fn the_probe_returns_the_latch_abi_revision() {
        assert_eq!(fceux11_mapper_latch_probe(), LATCH_ABI_REVISION);
        assert_eq!(LATCH_ABI_REVISION, 1);
    }

    #[test]
    fn the_latch_abi_revision_is_independent_of_the_mapper0_one() {
        // The mapper-0 ABI is frozen at 2; adding a family must not move it.
        assert_eq!(ABI_REVISION, 2);
    }

    #[test]
    fn create_reports_the_board_and_its_ownership() {
        for (board, mapper, wram) in [(2u32, 2u32, 0u32), (3, 3, 8192), (7, 7, 8192), (13, 13, 0)] {
            let s = spec(board);
            let mut init = LatchInit::default();
            assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
            assert!(!init.ctx.is_null());
            assert!(!init.latche_ptr.is_null());
            assert_eq!(init.mapper_number, mapper);
            assert_eq!(init.wram_len, wram);
            assert_eq!(init.wram_enabled, u8::from(wram != 0));
            unsafe { fceux11_mapper_latch_close(init.ctx) };
        }
    }

    #[test]
    fn create_rejects_null_arguments() {
        let s = spec(2);
        let mut init = LatchInit::default();
        assert_eq!(
            unsafe { fceux11_mapper_latch_create(std::ptr::null(), &mut init) },
            LatchError::NullPointer.code()
        );
        assert_eq!(
            unsafe { fceux11_mapper_latch_create(&s, std::ptr::null_mut()) },
            LatchError::NullPointer.code()
        );
    }

    #[test]
    fn create_leaves_the_out_struct_zeroed_on_failure() {
        let mut s = spec(2);
        s.board = 99;
        let mut init = LatchInit::default();
        assert_eq!(
            unsafe { fceux11_mapper_latch_create(&s, &mut init) },
            LatchError::BadSpec.code()
        );
        assert!(init.ctx.is_null());
        assert_eq!(init.wram_len, 0);
    }

    #[test]
    fn power_through_the_abi_matches_the_core() {
        let s = spec(3);
        let mut init = LatchInit::default();
        assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(unsafe { fceux11_mapper_latch_power(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 7, "CNROM: sync (3) + handlers (3) + latch window (1)");
        unsafe { fceux11_mapper_latch_close(init.ctx) };
    }

    #[test]
    fn the_write_entry_point_applies_the_bus_conflict() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        let mut init = LatchInit::default();
        assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
        assert_eq!(init.bus_conflict, 1);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_latch_write(init.ctx, 0x8000, 0xA5, 0x03, &mut plan) },
            0
        );
        let mut dst = [0u8; STATE_LEN];
        assert_eq!(
            unsafe { fceux11_mapper_latch_snapshot(init.ctx, dst.as_mut_ptr(), 17) },
            17
        );
        assert_eq!(dst[8], 0xA5 & 0x03);
        unsafe { fceux11_mapper_latch_close(init.ctx) };
    }

    #[test]
    fn the_latch_byte_pointer_sees_the_written_value() {
        let s = spec(2);
        let mut init = LatchInit::default();
        assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_latch_write(init.ctx, 0x8000, 0x77, 0x00, &mut plan) },
            0
        );
        assert_eq!(unsafe { *init.latche_ptr }, 0x77);
        unsafe { fceux11_mapper_latch_close(init.ctx) };
    }

    #[test]
    fn snapshot_refuses_a_short_cap() {
        let s = spec(2);
        let mut init = LatchInit::default();
        assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
        let mut dst = [0xAAu8; 17];
        assert_eq!(
            unsafe { fceux11_mapper_latch_snapshot(init.ctx, dst.as_mut_ptr(), 16) },
            0
        );
        assert_eq!(dst, [0xAAu8; 17]);
        unsafe { fceux11_mapper_latch_close(init.ctx) };
    }

    #[test]
    fn a_closed_context_refuses_power() {
        let s = spec(2);
        let mut init = LatchInit::default();
        assert_eq!(unsafe { fceux11_mapper_latch_create(&s, &mut init) }, 0);
        let ctx = init.ctx;
        // Close the context WITHOUT freeing it, so the pointer stays valid.
        // Going through the FFI close would free the box, and any later use of
        // the pointer would be a use-after-free rather than a test.
        // SAFETY: `ctx` came from `create` and is not used after the final
        // `close` below.
        unsafe { (*ctx).close() };
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper_latch_power(ctx, &mut plan) },
            LatchError::BadState.code()
        );
        unsafe { fceux11_mapper_latch_close(ctx) };
    }

    #[test]
    fn closing_a_null_context_is_a_no_op() {
        unsafe { fceux11_mapper_latch_close(std::ptr::null_mut()) };
    }

    #[test]
    fn the_init_struct_layout_is_stable() {
        // ctx(8) wram(8) wram_len(4) latche_ptr(8) 4x u8 mapper_number(4)
        // The 8-byte alignment of `latche_ptr` inserts a 4-byte hole after
        // `wram_len`.  C++ reads this struct directly, so a padding surprise
        // would silently misalign every field.
        assert_eq!(std::mem::size_of::<LatchInit>(), 40);
        assert_eq!(std::mem::align_of::<LatchInit>(), 8);
    }
}
