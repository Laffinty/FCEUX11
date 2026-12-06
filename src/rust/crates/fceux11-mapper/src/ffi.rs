//! C ABI surface of the mapper core.
//!
//! Every function here is `#[unsafe(no_mangle)]` and takes raw pointers, so
//! each one null-checks its own arguments and returns an error code rather
//! than panicking: the release profile is `panic = "abort"`, and a panic
//! across this boundary would take the emulator down instead of failing the
//! ROM load.
//!
//! Ownership rules, in one place:
//!
//! * `fceux11_mapper0_create` allocates the context **and** the WRAM. C++
//!   receives both; it never frees the WRAM.
//! * The WRAM address is stable for the life of the context.
//! * `fceux11_mapper0_close` is the only release point, and it must not be
//!   called before the engine is done with the WRAM pointer.

use crate::nrom::{Mapper0Error, Mapper0Spec, Nrom, WRAM_SIZE};
use crate::plan::Plan;
use crate::state::SNAPSHOT_LEN;
use crate::ABI_REVISION;

/// Opaque to C++. The layout is private so nothing on the other side can
/// depend on it.
pub struct Mapper0Ctx {
    inner: Option<Nrom>,
}

impl Mapper0Ctx {
    fn new(nrom: Nrom) -> Self {
        Self { inner: Some(nrom) }
    }

    /// Release the cartridge. Idempotent.
    pub fn close(&mut self) {
        self.inner = None;
    }

    fn nrom(&self) -> Result<&Nrom, Mapper0Error> {
        self.inner.as_ref().ok_or(Mapper0Error::BadState)
    }

    fn nrom_mut(&mut self) -> Result<&mut Nrom, Mapper0Error> {
        self.inner.as_mut().ok_or(Mapper0Error::BadState)
    }
}

/// What `fceux11_mapper0_create` hands back.
#[repr(C)]
#[derive(Debug)]
pub struct Mapper0Init {
    /// Opaque context. Never null on success.
    pub ctx: *mut Mapper0Ctx,
    /// WRAM base. Stable until `fceux11_mapper0_close`.
    pub wram: *mut u8,
    /// Always [`WRAM_SIZE`] for mapper 0.
    pub wram_len: u32,
    /// Non-zero when the cart is battery-backed.
    pub battery: u8,
    pub _pad: [u8; 3],
}

impl Default for Mapper0Init {
    fn default() -> Self {
        Self {
            ctx: std::ptr::null_mut(),
            wram: std::ptr::null_mut(),
            wram_len: 0,
            battery: 0,
            _pad: [0; 3],
        }
    }
}

/// P0 probe: returns the mapper ABI revision.
#[unsafe(no_mangle)]
pub extern "C" fn fceux11_mapper0_probe() -> u32 {
    ABI_REVISION
}

/// Create a mapper-0 cartridge and allocate its WRAM.
///
/// Returns 0 on success or a negative [`Mapper0Error::code`]. On failure
/// `out` is left zeroed and nothing is allocated.
///
/// # Safety
/// `spec` must point to a readable `Mapper0Spec` and `out` to a writable
/// `Mapper0Init`; either may be null, in which case the call fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper0_create(
    spec: *const Mapper0Spec,
    out: *mut Mapper0Init,
) -> i32 {
    if spec.is_null() || out.is_null() {
        return Mapper0Error::NullPointer.code();
    }
    // SAFETY: both pointers were null-checked; the caller guarantees the
    // pointee sizes per the documented contract.
    let spec = unsafe { *spec };
    let out = unsafe { &mut *out };
    *out = Mapper0Init::default();

    let mut nrom = match Nrom::new(spec) {
        Ok(n) => n,
        Err(e) => return e.code(),
    };
    let wram = nrom.wram_ptr();
    let battery = u8::from(nrom.has_battery());
    let ctx = Box::into_raw(Box::new(Mapper0Ctx::new(nrom)));

    out.ctx = ctx;
    out.wram = wram;
    out.wram_len = WRAM_SIZE as u32;
    out.battery = battery;
    0
}

/// Emit the power-on mapping plan.
///
/// Returns 0 on success, a negative error code otherwise. The plan is cleared
/// first, so a previous call's ops never survive.
///
/// # Safety
/// `ctx` must be a live context from `fceux11_mapper0_create` and `plan` must
/// point to a writable `Plan`; either may be null, in which case the call fails.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper0_power(ctx: *mut Mapper0Ctx, plan: *mut Plan) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return Mapper0Error::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &*ctx };
    let plan = unsafe { &mut *plan };
    match ctx.nrom() {
        Ok(nrom) => match nrom.power(plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Handle a CPU write. NROM has no registers, so the plan always comes back
/// empty — the entry point exists so the next mapper keeps the same ABI.
///
/// # Safety
/// Same contract as [`fceux11_mapper0_power`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper0_write(
    ctx: *mut Mapper0Ctx,
    addr: u32,
    val: u8,
    plan: *mut Plan,
) -> i32 {
    if ctx.is_null() || plan.is_null() {
        return Mapper0Error::NullPointer.code();
    }
    // SAFETY: null-checked above; the caller owns a live context and plan.
    let ctx = unsafe { &mut *ctx };
    let plan = unsafe { &mut *plan };
    match ctx.nrom_mut() {
        Ok(nrom) => match nrom.write(addr, val, plan) {
            Ok(()) => 0,
            Err(e) => e.code(),
        },
        Err(e) => e.code(),
    }
}

/// Release the cartridge and its WRAM. The context pointer is invalid
/// afterwards; the caller must null its own copy.
///
/// # Safety
/// `ctx` must come from `fceux11_mapper0_create` and must not be used again.
/// A null pointer is accepted and ignored.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper0_close(ctx: *mut Mapper0Ctx) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: the pointer came from Box::into_raw in `create`, and the caller
    // promises not to reuse it. Reclaiming it twice is the caller's bug, the
    // same as any C free.
    drop(unsafe { Box::from_raw(ctx) });
}

/// Write the 16-byte state body. Returns bytes written, or 0 on failure
/// (null arguments, a closed context, or `cap < 16`).
///
/// # Safety
/// `ctx` must be a live context and `dst` must point to at least `cap`
/// writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fceux11_mapper0_snapshot(
    ctx: *const Mapper0Ctx,
    dst: *mut u8,
    cap: u32,
) -> u32 {
    if ctx.is_null() || dst.is_null() {
        return 0;
    }
    if (cap as usize) < SNAPSHOT_LEN {
        return 0;
    }
    // SAFETY: null-checked; `cap` was checked against SNAPSHOT_LEN, and the
    // caller guarantees `dst` covers it.
    let ctx = unsafe { &*ctx };
    let dst = unsafe { std::slice::from_raw_parts_mut(dst, cap as usize) };
    match ctx.nrom() {
        Ok(nrom) => nrom.snapshot(dst).unwrap_or(0) as u32,
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Mapper0Spec {
        Mapper0Spec {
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
        }
    }

    #[test]
    fn probe_returns_abi_revision() {
        assert_eq!(fceux11_mapper0_probe(), crate::ABI_REVISION);
    }

    #[test]
    fn create_reports_wram_and_battery() {
        let mut s = spec();
        s.battery = 1;
        let mut init = Mapper0Init::default();
        assert_eq!(unsafe { fceux11_mapper0_create(&s, &mut init) }, 0);
        assert!(!init.ctx.is_null());
        assert!(!init.wram.is_null());
        assert_eq!(init.wram_len, 8192);
        assert_eq!(init.battery, 1);
        unsafe { fceux11_mapper0_close(init.ctx) };
    }

    #[test]
    fn create_rejects_null_arguments() {
        let s = spec();
        let mut init = Mapper0Init::default();
        assert_eq!(
            unsafe { fceux11_mapper0_create(std::ptr::null(), &mut init) },
            Mapper0Error::NullPointer.code()
        );
        assert_eq!(
            unsafe { fceux11_mapper0_create(&s, std::ptr::null_mut()) },
            Mapper0Error::NullPointer.code()
        );
    }

    #[test]
    fn create_rejects_a_bad_spec_and_leaves_out_zeroed() {
        let mut s = spec();
        s.prg_banks_16k = 0;
        let mut init = Mapper0Init::default();
        assert_eq!(
            unsafe { fceux11_mapper0_create(&s, &mut init) },
            Mapper0Error::BadSpec.code()
        );
        assert!(init.ctx.is_null());
        assert!(init.wram.is_null());
        assert_eq!(init.wram_len, 0);
    }

    #[test]
    fn power_through_the_abi_matches_the_core() {
        let s = spec();
        let mut init = Mapper0Init::default();
        assert_eq!(unsafe { fceux11_mapper0_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(unsafe { fceux11_mapper0_power(init.ctx, &mut plan) }, 0);
        assert_eq!(plan.len, 8);
        unsafe { fceux11_mapper0_close(init.ctx) };
    }

    #[test]
    fn write_through_the_abi_returns_an_empty_plan() {
        let s = spec();
        let mut init = Mapper0Init::default();
        assert_eq!(unsafe { fceux11_mapper0_create(&s, &mut init) }, 0);
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper0_write(init.ctx, 0x8000, 0x42, &mut plan) },
            0
        );
        assert_eq!(plan.len, 0);
        unsafe { fceux11_mapper0_close(init.ctx) };
    }

    #[test]
    fn snapshot_through_the_abi_writes_sixteen_bytes() {
        let mut s = spec();
        s.mirror = 1;
        let mut init = Mapper0Init::default();
        assert_eq!(unsafe { fceux11_mapper0_create(&s, &mut init) }, 0);
        let mut dst = [0u8; 16];
        let n = unsafe { fceux11_mapper0_snapshot(init.ctx, dst.as_mut_ptr(), 16) };
        assert_eq!(n, 16);
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        unsafe { fceux11_mapper0_close(init.ctx) };
    }

    #[test]
    fn snapshot_refuses_a_short_cap() {
        let s = spec();
        let mut init = Mapper0Init::default();
        assert_eq!(unsafe { fceux11_mapper0_create(&s, &mut init) }, 0);
        let mut dst = [0xAAu8; 16];
        let n = unsafe { fceux11_mapper0_snapshot(init.ctx, dst.as_mut_ptr(), 15) };
        assert_eq!(n, 0);
        assert_eq!(dst, [0xAAu8; 16]);
        unsafe { fceux11_mapper0_close(init.ctx) };
    }

    #[test]
    fn power_and_snapshot_reject_null_pointers() {
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper0_power(std::ptr::null_mut(), &mut plan) },
            Mapper0Error::NullPointer.code()
        );
        let mut dst = [0u8; 16];
        assert_eq!(
            unsafe { fceux11_mapper0_snapshot(std::ptr::null(), dst.as_mut_ptr(), 16) },
            0
        );
    }

    #[test]
    fn close_is_idempotent_on_the_safe_wrapper() {
        let mut ctx = Mapper0Ctx::new(Nrom::new(spec()).unwrap());
        ctx.close();
        assert!(ctx.nrom().is_err());
        ctx.close();
        assert_eq!(ctx.nrom().err(), Some(Mapper0Error::BadState));
    }

    #[test]
    fn a_closed_context_refuses_power() {
        let mut ctx = Mapper0Ctx::new(Nrom::new(spec()).unwrap());
        ctx.close();
        let mut plan = Plan::new();
        assert_eq!(
            unsafe { fceux11_mapper0_power(&mut ctx, &mut plan) },
            Mapper0Error::BadState.code()
        );
    }

    #[test]
    fn closing_a_null_context_is_a_no_op() {
        unsafe { fceux11_mapper0_close(std::ptr::null_mut()) };
    }

    #[test]
    fn init_struct_is_24_bytes() {
        // C++ reads this directly; pointer + pointer + u32 + u8 + pad.
        assert_eq!(std::mem::size_of::<Mapper0Init>(), 24);
    }
}
