//! Mapper 13 (CPROM).
//!
//! Legacy: `src/boards/datalatch.cpp:225-233`.
//!
//! ```c
//! static void CPROMSync(void) {
//!     setchr4(0x0000, 0);
//!     setchr4(0x1000, latche & 3);
//!     setprg32(0x8000, 0);
//! }
//! void CPROM_Init(CartInfo *info) {
//!     Latch_Init(info, CPROMSync, 0, 0x8000, 0xFFFF, 0, 0);
//! }
//! ```
//!
//! CPROM is the only board in the family that switches **4 KiB** CHR banks,
//! and it has no WRAM and no bus conflict.
//!
//! The "4 KiB banks, `$0000` fixed" part matches the NESdev spec exactly
//! (4 KiB CHR-RAM, four banks, `$0000-$0FFF` fixed, `$1000-$1FFF` swappable).
//!
//! # Deviation from the NESdev spec (D4 — registered, NOT a design choice)
//!
//! The spec says CPROM is **"Subject to bus conflicts: Yes"**.  Legacy passes
//! `busc = 0` (`Latch_Init` in `datalatch.cpp:232`), so CPROM never emulates
//! bus conflicts.  This module reproduces the legacy behaviour, because the
//! port's contract is byte-for-byte parity with legacy, not conformance to the
//! spec.  See `docs/tech/cartridge.md` §2.5 and the migration plan's §8.7.

use crate::boards::latch::{LatchBoard, LatchSpec};
use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

/// The CPROM board.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Cprom;

impl LatchBoard for Cprom {
    fn mapper_number(&self) -> u32 {
        13
    }

    /// Legacy `CpromCart::save_mapper_state` (`datalatch.cpp:642-643`) pins
    /// the mirror byte to zero.
    fn state_mirror_byte(&self, _mirror_raw: u32) -> u8 {
        0x00
    }

    /// Legacy pins both WRAM bytes to zero (`datalatch.cpp:644-645`).
    fn state_wram_bytes(&self, _spec: &LatchSpec) -> (u8, u8) {
        (0, 0)
    }

    fn default_wram(&self) -> bool {
        // Legacy passes `wram = 0` for CPROM.
        false
    }

    fn supports_bus_conflict(&self) -> bool {
        // Legacy passes `busc = 0` for CPROM.
        false
    }

    /// Legacy `CPROM_Init` passes `adr0 = 0x8000`, `adr1 = 0xFFFF`.
    fn write_window(&self) -> (u32, u32) {
        (0x8000, 0xFFFF)
    }

    /// Legacy `CPROM_Init` passes `init = 0`.
    fn latch_init(&self) -> u8 {
        0
    }

    fn sync(&self, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
        plan.push(PlanOp::new(OpKind::SetChr4, 0, 0x0000, 0))?;
        plan.push(PlanOp::new(
            OpKind::SetChr4,
            0,
            0x1000,
            (latche & 3) as u32,
        ))?;
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::latch::LatchSpec;

    fn spec() -> LatchSpec {
        LatchSpec {
            board: 13,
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
    fn the_board_reports_mapper_13() {
        assert_eq!(Cprom.mapper_number(), 13);
    }

    #[test]
    fn sync_emits_three_ops_in_the_legacy_order() {
        let mut plan = Plan::new();
        Cprom.sync(0x02, &mut plan).unwrap();
        assert_eq!(plan.len, 3);
        let ops = plan.as_slice();
        assert_eq!(ops[0].kind, OpKind::SetChr4 as u8);
        assert_eq!(ops[0].a, 0x0000);
        assert_eq!(ops[0].b, 0);
        assert_eq!(ops[1].kind, OpKind::SetChr4 as u8);
        assert_eq!(ops[1].a, 0x1000);
        assert_eq!(ops[1].b, 0x02);
        assert_eq!(ops[2].kind, OpKind::SetPrg32 as u8);
        assert_eq!(ops[2].a, 0x8000);
        assert_eq!(ops[2].b, 0);
    }

    #[test]
    fn the_chr_bank_keeps_only_the_low_two_bits() {
        for v in [0x00u8, 0x01, 0x02, 0x03, 0x0F, 0xFF] {
            let mut plan = Plan::new();
            Cprom.sync(v, &mut plan).unwrap();
            assert_eq!(plan.as_slice()[1].b, (v & 3) as u32);
        }
    }

    #[test]
    fn the_mirror_and_wram_bytes_are_pinned() {
        assert_eq!(Cprom.state_mirror_byte(0), 0x00);
        assert_eq!(Cprom.state_mirror_byte(1), 0x00);
        let mut s = spec();
        s.wram_size_hdr = 128;
        assert_eq!(Cprom.state_wram_bytes(&s), (0, 0));
    }

    #[test]
    fn the_board_defaults_to_no_wram_and_has_no_bus_conflict() {
        assert!(!Cprom.default_wram());
        assert!(!Cprom.supports_bus_conflict());
    }
}
