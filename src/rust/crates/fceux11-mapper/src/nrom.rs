//! Mapper 0 (NROM) as a pure state machine.
//!
//! This mirrors `NROM_Init` + `NROMPower` in `src/boards/datalatch.cpp:140-169`
//! op for op. It deliberately does **not** model what the emulator does with
//! those requests: allocation is the only side effect here, and every bus
//! effect leaves as a [`crate::plan::PlanOp`].
//!
//! # Parity notes (read before changing anything)
//!
//! * **WRAM is always 8192 bytes**, even when the header says otherwise. For
//!   an iNES 1.0 cart `wram_size` is 0 and the loader's "0 means 8 KB"
//!   compatibility rule is what makes this right. For a NES 2.0 cart whose
//!   PRG-RAM shift count is 0 it is a deliberate compatibility deviation, not
//!   a bug fix opportunity — see the plan's §1.8 and §7.2.
//! * **The WRAM contents are not initialised here.** C++ allocates through
//!   `FCEU_gmalloc`, which runs `FCEU_MemoryRand(ptr, size, default_zero=true)`
//!   (`src/utils/memory.cpp:82-93`, `src/fceu.cpp:995-1027`): all-zero for
//!   `RAMInitOption` 0 and 2, all-`0xFF` for 1, xoroshiro128+ for 3. A
//!   zero-filled Rust buffer would therefore only match under options 0/2, so
//!   the fill pattern stays in C++ and this module only owns the allocation.
//! * **NROM has no registers**, so [`Nrom::write`] always returns an empty
//!   plan. The entry point exists so the next mapper does not change the ABI,
//!   and so "no registers" is an executable assertion rather than a comment.

use crate::plan::{OpKind, Plan, PlanFull, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};
use crate::state::{encode_snapshot, SNAPSHOT_LEN};

/// WRAM size NROM always allocates, in bytes.
pub const WRAM_SIZE: usize = 8192;
/// The PRG chip index NROM maps its WRAM through (`setprg8r(0x10, ...)`).
pub const WRAM_CHIP: u8 = 0x10;
/// Number of ops [`Nrom::power`] emits.
pub const POWER_OP_COUNT: usize = 8;

/// Everything the state machine needs to know about the cartridge.
///
/// Field order is ABI (`#[repr(C)]`). `mapper_number` is carried even though
/// it is always 0 for NROM, because the 16-byte state body starts with it and
/// the UNIF path reports its own number through the same field.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Mapper0Spec {
    pub mapper_number: u32,
    /// PRG-ROM size in 16 KiB banks, after the loader's power-of-two rounding.
    pub prg_banks_16k: u32,
    /// CHR-ROM size in 8 KiB banks (0 when the cart has CHR-RAM).
    pub chr_banks_8k: u32,
    /// `CartInfo::mirror` verbatim. NROM never acts on it; it only reaches the
    /// state body.
    pub mirror: u32,
    pub battery: u8,
    pub ines2: u8,
    pub submapper: u8,
    pub _pad: u8,
    /// `CartInfo::wram_size` verbatim — a header value, see module docs.
    pub wram_size_hdr: i32,
    /// `CartInfo::battery_wram_size` verbatim — a header value.
    pub bat_wram_hdr: i32,
}

/// Why a mapper-0 entry point refused.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mapper0Error {
    /// A required pointer was null.
    NullPointer,
    /// The spec cannot describe an NROM cartridge.
    BadSpec,
    /// The context is closed (or was never created).
    BadState,
    /// The plan had no room left; the caller must not proceed.
    PlanFull,
}

impl Mapper0Error {
    /// The negative code handed to C++.
    pub const fn code(self) -> i32 {
        match self {
            Mapper0Error::NullPointer => -1,
            Mapper0Error::BadSpec => -2,
            Mapper0Error::BadState => -3,
            Mapper0Error::PlanFull => -4,
        }
    }
}

impl From<PlanFull> for Mapper0Error {
    fn from(_: PlanFull) -> Self {
        Mapper0Error::PlanFull
    }
}

/// An NROM cartridge: the spec plus the WRAM it owns.
pub struct Nrom {
    spec: Mapper0Spec,
    wram: Box<[u8; WRAM_SIZE]>,
}

impl Nrom {
    /// Create the cartridge and allocate its WRAM.
    ///
    /// The buffer is zero-filled by Rust's allocator, but **that is not the
    /// parity contract** — see the module docs: the C++ side owns the fill
    /// pattern and must apply it through `FCEU_MemoryRand`.
    pub fn new(spec: Mapper0Spec) -> Result<Self, Mapper0Error> {
        // The loader turns an iNES-1.0 "0 banks" header into 256 before the
        // mapper ever sees it, so 0 here means a malformed spec.
        if spec.prg_banks_16k == 0 {
            return Err(Mapper0Error::BadSpec);
        }
        Ok(Self {
            spec,
            wram: Box::new([0u8; WRAM_SIZE]),
        })
    }

    pub fn spec(&self) -> &Mapper0Spec {
        &self.spec
    }

    /// Whether the cart has a battery, i.e. whether WRAM is save-backed.
    pub fn has_battery(&self) -> bool {
        self.spec.battery != 0
    }

    /// Stable address of the WRAM. Valid until the `Nrom` is dropped.
    pub fn wram_ptr(&mut self) -> *mut u8 {
        self.wram.as_mut_ptr()
    }

    pub fn wram_len(&self) -> u32 {
        WRAM_SIZE as u32
    }

    /// Read-only view of the WRAM, for tests and diagnostics.
    pub fn wram(&self) -> &[u8; WRAM_SIZE] {
        &self.wram
    }

    /// Produce the power-on mapping plan.
    ///
    /// The eight ops are, in order, the eight effects of `NROMPower`:
    /// `setprg8r(0x10,0x6000,0)`, `setprg16(0x8000,~1)`,
    /// `setprg16(0xC000,~0)`, `setchr8(0)`, a read window over
    /// `$6000-$7FFF`, a write window over `$6000-$7FFF`, a read window over
    /// `$8000-$FFFF`, and `FCEU_CheatAddRAM(8,0x6000)`.
    ///
    /// The two `~` bank values are reproduced as `u32` bit patterns, not
    /// recomputed from the cart size: `setprg16` masks them with
    /// `prg_mask16_[0]` on the C++ side, and that masking is what turns
    /// `~0` into "the last bank" for NROM-128.
    pub fn power(&self, plan: &mut Plan) -> Result<(), Mapper0Error> {
        plan.clear();
        let ops = [
            PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0),
            PlanOp::new(OpKind::SetPrg16, 0, 0x8000, !1u32),
            PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32),
            PlanOp::new(OpKind::SetChr8, 0, 0, 0),
            PlanOp::new(OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF),
            PlanOp::new(OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF),
            PlanOp::new(OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF),
            PlanOp::new(OpKind::CheatRam, 0, (WRAM_SIZE as u32) >> 10, 0x6000),
        ];
        for op in ops {
            plan.push(op)?;
        }
        debug_assert_eq!(plan.len as usize, POWER_OP_COUNT);
        Ok(())
    }

    /// NROM has no registers: this always emits an empty plan.
    pub fn write(&mut self, _addr: u32, _val: u8, plan: &mut Plan) -> Result<(), Mapper0Error> {
        plan.clear();
        Ok(())
    }

    /// Encode the 16-byte state body. Returns bytes written, or 0 if `dst` is
    /// too short.
    pub fn snapshot(&self, dst: &mut [u8]) -> Result<usize, Mapper0Error> {
        if dst.len() < SNAPSHOT_LEN {
            return Err(Mapper0Error::BadState);
        }
        Ok(encode_snapshot(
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
    fn new_allocates_the_full_8k_wram() {
        let mut nrom = Nrom::new(spec()).unwrap();
        assert_eq!(nrom.wram_len(), 8192);
        assert!(!nrom.wram_ptr().is_null());
        assert_eq!(nrom.wram().len(), 8192);
    }

    #[test]
    fn new_rejects_a_zero_bank_spec() {
        let mut bad = spec();
        bad.prg_banks_16k = 0;
        // `.err()` rather than `unwrap_err()`: `Nrom` owns 8 KiB and has no
        // `Debug`, and printing it on a failure would be noise anyway.
        assert_eq!(Nrom::new(bad).err(), Some(Mapper0Error::BadSpec));
    }

    #[test]
    fn battery_flag_is_reported_verbatim() {
        let mut s = spec();
        s.battery = 1;
        assert!(Nrom::new(s).unwrap().has_battery());
        assert!(!Nrom::new(spec()).unwrap().has_battery());
    }

    #[test]
    fn power_emits_exactly_eight_ops() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        assert_eq!(plan.len as usize, POWER_OP_COUNT);
        assert_eq!(plan.as_slice().len(), 8);
    }

    #[test]
    fn power_op0_maps_wram_through_chip_0x10() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        let op = plan.as_slice()[0];
        assert_eq!(op.kind, OpKind::SetPrg8r as u8);
        assert_eq!(op.aux, 0x10);
        assert_eq!(op.a, 0x6000);
        assert_eq!(op.b, 0);
    }

    #[test]
    fn power_op1_and_op2_are_the_two_16k_prg_windows() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        let ops = plan.as_slice();
        assert_eq!(ops[1].kind, OpKind::SetPrg16 as u8);
        assert_eq!(ops[1].a, 0x8000);
        assert_eq!(ops[1].b, 0xFFFF_FFFE, "setprg16(0x8000, ~1)");
        assert_eq!(ops[2].kind, OpKind::SetPrg16 as u8);
        assert_eq!(ops[2].a, 0xC000);
        assert_eq!(ops[2].b, 0xFFFF_FFFF, "setprg16(0xC000, ~0)");
    }

    #[test]
    fn power_op3_is_setchr8_bank_zero() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        let op = plan.as_slice()[3];
        assert_eq!(op.kind, OpKind::SetChr8 as u8);
        assert_eq!(op.b, 0);
    }

    #[test]
    fn power_ops_4_to_6_install_the_three_windows() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        let ops = plan.as_slice();
        assert_eq!(ops[4].kind, OpKind::InstallRead as u8);
        assert_eq!((ops[4].a, ops[4].b), (0x6000, 0x7FFF));
        assert_eq!(ops[5].kind, OpKind::InstallWrite as u8);
        assert_eq!((ops[5].a, ops[5].b), (0x6000, 0x7FFF));
        assert_eq!(ops[6].kind, OpKind::InstallRead as u8);
        assert_eq!((ops[6].a, ops[6].b), (0x8000, 0xFFFF));
    }

    #[test]
    fn power_op7_registers_cheat_ram_as_eight_pages() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        let op = plan.as_slice()[7];
        assert_eq!(op.kind, OpKind::CheatRam as u8);
        assert_eq!(op.a, 8, "WRAMSIZE >> 10");
        assert_eq!(op.b, 0x6000);
    }

    #[test]
    fn power_is_deterministic_and_replaces_a_previous_plan() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut first = Plan::new();
        nrom.power(&mut first).unwrap();
        let mut second = Plan::new();
        // A stale plan from an unrelated call must not leak into the result.
        second.push(PlanOp::new(OpKind::SetMirror, 0, 3, 0)).unwrap();
        nrom.power(&mut second).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn write_always_yields_an_empty_plan() {
        let mut nrom = Nrom::new(spec()).unwrap();
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        nrom.write(0x8000, 0x55, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
        assert!(plan.as_slice().is_empty());
    }

    #[test]
    fn snapshot_carries_the_header_fields_not_the_allocation() {
        let mut s = spec();
        s.mirror = 1;
        s.wram_size_hdr = 0; // iNES 1.0: 0 means "8 KB", and NROM allocates 8 KB.
        s.bat_wram_hdr = 8192;
        let nrom = Nrom::new(s).unwrap();
        let mut dst = [0u8; 16];
        assert_eq!(nrom.snapshot(&mut dst).unwrap(), 16);
        assert_eq!(&dst[0..4], &0u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &0u32.to_le_bytes(), "header value, not 8192");
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());
    }

    #[test]
    fn snapshot_refuses_a_short_buffer() {
        let nrom = Nrom::new(spec()).unwrap();
        let mut dst = [0u8; 15];
        assert_eq!(nrom.snapshot(&mut dst).unwrap_err(), Mapper0Error::BadState);
    }

    #[test]
    fn error_codes_are_the_frozen_negative_set() {
        assert_eq!(Mapper0Error::NullPointer.code(), -1);
        assert_eq!(Mapper0Error::BadSpec.code(), -2);
        assert_eq!(Mapper0Error::BadState.code(), -3);
        assert_eq!(Mapper0Error::PlanFull.code(), -4);
    }

    #[test]
    fn wram_address_is_stable_across_power_calls() {
        // C++ registers the raw pointer with the engine, so it must not move.
        let mut nrom = Nrom::new(spec()).unwrap();
        let before = nrom.wram_ptr() as usize;
        let mut plan = Plan::new();
        nrom.power(&mut plan).unwrap();
        nrom.power(&mut plan).unwrap();
        assert_eq!(nrom.wram_ptr() as usize, before);
    }
}
