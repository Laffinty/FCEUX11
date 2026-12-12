//! Mapper 7 (ANROM / AxROM).
//!
//! Legacy: `src/boards/datalatch.cpp:181-194`.
//!
//! ```c
//! static void ANROMSync() {
//!     setprg32(0x8000, latche & 0xF);
//!     setmirror(MI_0 + ((latche >> 4) & 1));
//!     setchr8(0);
//! }
//! void ANROM_Init(CartInfo *info) {
//!     Latch_Init(info, ANROMSync, 0, 0x8000, 0xFFFF, 1, 0);
//! }
//! ```
//!
//! ANROM is the only board in the family that **changes the mirroring**, and
//! the only one that does not support the bus conflict (legacy passes
//! `busc = 0`).
//!
//! `MI_0` is `fceu11::MirrorMode::Mode0` = 2 (`src/cart_class.h:88-93`), so
//! the mirror op's value is 2 or 3 — `MI_0` or `MI_1`.
//!
//! Note the legacy comment above `ANROM_Init` (`datalatch.cpp:187-191`): the
//! write window used to be `$4020-$FFFF` and is now `$8000-$FFFF`, because
//! the old window swallowed the blargg `$6000` result-protocol writes. That is
//! a fixed historical defect; this module reproduces the current behaviour and
//! must not reintroduce the old window.
//!
//! # Deviations from the NESdev spec (D2 / D3 — registered, NOT design choices)
//!
//! * **D2 — PRG RAM.** The spec says AxROM has **no** PRG RAM.  Legacy gives
//!   the board 8 KiB anyway (`Latch_Init` called with `wram = 1`), because the
//!   blargg `$6000` result protocol needs a RAM window at `$6000-$7FFF`.
//!   Reproduced as-is.
//! * **D3 — bus conflicts.** The spec says NES 2.0 **submapper 2** means
//!   AND-type bus conflicts for AxROM (submapper 0 = unknown, 1 = none).
//!   Legacy passes `busc = 0` for every AxROM, so conflicts are never
//!   emulated here.  (The physical ANROM board has a 74HC02 that disables the
//!   PRG ROM during writes, so it genuinely has none — but AMROM/AOROM do.)
//!
//! Both reproduce the legacy behaviour on purpose: the port's contract is
//! byte-for-byte parity, not spec conformance.  See
//! `docs/tech/cartridge.md` §2.5 and the migration plan's §8.7.

use crate::boards::latch::{LatchBoard, LatchSpec, MIRROR_MODE_0};
use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

/// The ANROM board.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Axrom;

impl LatchBoard for Axrom {
    fn mapper_number(&self) -> u32 {
        7
    }

    /// Legacy `AnromCart::save_mapper_state` (`datalatch.cpp:630-631`) pins
    /// the mirror byte to `0xFF` — "ANROM does its own" mirroring.
    fn state_mirror_byte(&self, _mirror_raw: u32) -> u8 {
        0xFF
    }

    /// Legacy pins both WRAM bytes to zero (`datalatch.cpp:632-633`).
    fn state_wram_bytes(&self, _spec: &LatchSpec) -> (u8, u8) {
        (0, 0)
    }

    fn default_wram(&self) -> bool {
        // Legacy passes `wram = 1` for ANROM.
        true
    }

    fn supports_bus_conflict(&self) -> bool {
        // Legacy passes `busc = 0` for ANROM.
        false
    }

    /// Legacy `ANROM_Init` passes `adr0 = 0x8000`, `adr1 = 0xFFFF`.
    ///
    /// ⚠️ An older revision of this port had the window at `$4020-$FFFF`;
    /// `axrom.rs`'s module docs record why that must not come back.
    fn write_window(&self) -> (u32, u32) {
        (0x8000, 0xFFFF)
    }

    /// Legacy `ANROM_Init` passes `init = 0`.
    fn latch_init(&self) -> u8 {
        0
    }

    fn sync(&self, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
        plan.push(PlanOp::new(
            OpKind::SetPrg32,
            0,
            0x8000,
            (latche & 0x0F) as u32,
        ))?;
        plan.push(PlanOp::new(
            OpKind::SetMirror,
            0,
            MIRROR_MODE_0 + ((latche >> 4) & 1) as u32,
            0,
        ))?;
        plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::latch::LatchSpec;

    fn spec() -> LatchSpec {
        LatchSpec {
            board: 7,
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
    fn the_board_reports_mapper_7() {
        assert_eq!(Axrom.mapper_number(), 7);
    }

    #[test]
    fn sync_emits_three_ops_in_the_legacy_order() {
        let mut plan = Plan::new();
        Axrom.sync(0x21, &mut plan).unwrap();
        assert_eq!(plan.len, 3);
        let ops = plan.as_slice();
        assert_eq!(ops[0].kind, OpKind::SetPrg32 as u8);
        assert_eq!(ops[0].a, 0x8000);
        assert_eq!(ops[0].b, 0x21 & 0x0F);
        assert_eq!(ops[1].kind, OpKind::SetMirror as u8);
        assert_eq!(ops[1].a, MIRROR_MODE_0 + ((0x21 >> 4) & 1));
        assert_eq!(ops[2].kind, OpKind::SetChr8 as u8);
    }

    #[test]
    fn the_prg_bank_keeps_only_the_low_nibble() {
        for v in [0x00u8, 0x0F, 0x10, 0xA5, 0xFF] {
            let mut plan = Plan::new();
            Axrom.sync(v, &mut plan).unwrap();
            assert_eq!(plan.as_slice()[0].b, (v & 0x0F) as u32);
        }
    }

    #[test]
    fn the_mirror_follows_bit_4_of_the_latch_value() {
        // bit 4 clear -> MI_0 (2), bit 4 set -> MI_1 (3)
        for (v, want) in [(0x00u8, 2u32), (0x0F, 2), (0x10, 3), (0x1F, 3), (0xFF, 3)] {
            let mut plan = Plan::new();
            Axrom.sync(v, &mut plan).unwrap();
            assert_eq!(plan.as_slice()[1].a, want, "latche={v:#04x}");
        }
    }

    #[test]
    fn the_mirror_and_wram_bytes_are_pinned() {
        assert_eq!(Axrom.state_mirror_byte(0), 0xFF);
        assert_eq!(Axrom.state_mirror_byte(1), 0xFF);
        let mut s = spec();
        s.wram_size_hdr = 128;
        assert_eq!(Axrom.state_wram_bytes(&s), (0, 0));
    }

    #[test]
    fn the_board_defaults_to_wram_and_has_no_bus_conflict() {
        assert!(Axrom.default_wram());
        assert!(!Axrom.supports_bus_conflict());
    }
}
