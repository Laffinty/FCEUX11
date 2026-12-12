//! Mapper 3 (CNROM).
//!
//! Legacy: `src/boards/datalatch.cpp:169-177`.
//!
//! ```c
//! static void CNROMSync(void) {
//!     setchr8(latche);
//!     setprg32(0x8000, 0);
//!     setprg8r(0x10, 0x6000, 0);   // Hayauchy IGO uses 2Kb or RAM
//! }
//! void CNROM_Init(CartInfo *info) {
//!     Latch_Init(info, CNROMSync, 0, 0x8000, 0xFFFF, 1,
//!                 info->ines2 && info->submapper == 2);
//! }
//! ```
//!
//! CNROM is the first board in the family with WRAM by default, and its
//! `sync` is the only one that maps the WRAM chip on every update.
//!
//! # Deviation from the NESdev spec (D1 — registered, NOT a design choice)
//!
//! The NESdev "CNROM" page says the board carries **2 KiB** of PRG-RAM,
//! **mirrored three times** across `$6000-$7FFF`, and that only the Namco
//! game *Hayauchi Super Igo* has it at all.  The legacy C++ mapper instead
//! always allocates **8 KiB** and maps it **linearly** over
//! `$6000-$7FFF` (`Latch_Init:81-126`).
//!
//! This module reproduces the legacy behaviour, because the port's contract is
//! byte-for-byte parity with legacy, not conformance to the spec.  "Fixing it"
//! would be a behaviour change and belongs in a separate, separately reviewed
//! piece of work.  See `docs/tech/cartridge.md` §2.5 and the migration
//! plan's §8.7.

use crate::boards::latch::{LatchBoard, LatchSpec, WRAM_CHIP};
use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

/// The CNROM board.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Cnrom;

impl LatchBoard for Cnrom {
    fn mapper_number(&self) -> u32 {
        3
    }

    /// Legacy `CnromCart::save_mapper_state` (`datalatch.cpp:618-619`) pins
    /// the mirror byte to zero — CNROM does not change the mirroring.
    fn state_mirror_byte(&self, _mirror_raw: u32) -> u8 {
        0x00
    }

    /// Legacy pins both WRAM bytes to zero (`datalatch.cpp:619-620`).
    fn state_wram_bytes(&self, _spec: &LatchSpec) -> (u8, u8) {
        (0, 0)
    }

    fn default_wram(&self) -> bool {
        // Legacy passes `wram = 1` for CNROM.
        true
    }

    fn supports_bus_conflict(&self) -> bool {
        true
    }

    /// Legacy `CNROM_Init` passes `adr0 = 0x8000`, `adr1 = 0xFFFF`.
    fn write_window(&self) -> (u32, u32) {
        (0x8000, 0xFFFF)
    }

    /// Legacy `CNROM_Init` passes `init = 0`.
    fn latch_init(&self) -> u8 {
        0
    }

    fn sync(&self, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
        plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, latche as u32))?;
        plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
        plan.push(PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::latch::LatchSpec;

    fn spec() -> LatchSpec {
        LatchSpec {
            board: 3,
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
    fn the_board_reports_mapper_3() {
        assert_eq!(Cnrom.mapper_number(), 3);
    }

    #[test]
    fn sync_emits_three_ops_in_the_legacy_order() {
        let mut plan = Plan::new();
        Cnrom.sync(0x02, &mut plan).unwrap();
        assert_eq!(plan.len, 3);
        let ops = plan.as_slice();
        assert_eq!(ops[0].kind, OpKind::SetChr8 as u8);
        assert_eq!(ops[0].b, 0x02);
        assert_eq!(ops[1].kind, OpKind::SetPrg32 as u8);
        assert_eq!(ops[1].a, 0x8000);
        assert_eq!(ops[1].b, 0);
        assert_eq!(ops[2].kind, OpKind::SetPrg8r as u8);
        assert_eq!(ops[2].aux, WRAM_CHIP);
        assert_eq!(ops[2].a, 0x6000);
        assert_eq!(ops[2].b, 0);
    }

    #[test]
    fn the_chr_bank_follows_the_latch_value_verbatim() {
        for v in [0x00u8, 0x01, 0x03, 0xFF] {
            let mut plan = Plan::new();
            Cnrom.sync(v, &mut plan).unwrap();
            assert_eq!(plan.as_slice()[0].b, v as u32);
        }
    }

    #[test]
    fn the_mirror_and_wram_bytes_are_pinned() {
        assert_eq!(Cnrom.state_mirror_byte(0), 0x00);
        assert_eq!(Cnrom.state_mirror_byte(1), 0x00);
        let mut s = spec();
        s.wram_size_hdr = 128;
        assert_eq!(Cnrom.state_wram_bytes(&s), (0, 0));
    }

    #[test]
    fn the_board_defaults_to_wram_and_supports_bus_conflict() {
        assert!(Cnrom.default_wram());
        assert!(Cnrom.supports_bus_conflict());
    }
}
