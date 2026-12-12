//! Mapper 2 (UNROM).
//!
//! Legacy: `src/boards/datalatch.cpp:150-165`.
//!
//! ```c
//! static void UNROMSync(void) {
//!     setprg16(0x8000, latche);
//!     setprg16(0xc000, ~0);
//!     setchr8(0);
//! }
//! void UNROM_Init(CartInfo *info) {
//!     Latch_Init(info, UNROMSync, 0, 0x8000, 0xFFFF, 0,
//!                 info->ines2 && info->submapper == 2);
//! }
//! ```
//!
//! Two things make UNROM the odd one out in this family:
//!
//! * it is the only board whose **state body** reports the header's WRAM
//!   sizes (the other three pin those bytes to zero), and
//! * it is the only board whose **state mirror byte** is derived from the
//!   header mirror instead of being pinned.

use crate::boards::latch::{LatchBoard, LatchSpec};
use crate::plan::{OpKind, Plan, PlanFull, PlanOp};

/// The UNROM board.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Uxrom;

impl LatchBoard for Uxrom {
    fn mapper_number(&self) -> u32 {
        2
    }

    /// Legacy `UnromCart::save_mapper_state` (`datalatch.cpp:597-602`).
    ///
    /// ⚠️ **The legacy derivation is dead code, and this reproduces that.**
    ///
    /// Legacy reads:
    ///
    /// ```c
    /// uint8 mirror = 0;
    /// switch (mirror_raw()) {
    ///     uint8 raw = static_cast<uint8_t>(mirror_raw());   // a DECLARATION
    ///     mirror = (raw == 0) ? 0x00 : (raw == 1) ? 0x01 : 0xFF;
    /// }
    /// ```
    ///
    /// The `uint8 raw = ...` line sits where a case label would go, so the
    /// `switch` has **no case labels at all** and its body never runs: the
    /// byte is therefore **always 0x00**, whatever the header says.
    ///
    /// The port's contract is byte-for-byte parity with legacy, so this
    /// returns 0x00 unconditionally.  Deriving the byte from the header
    /// instead (0x01 for vertical mirroring) was tried and is exactly what
    /// the fingerprint caught — see the mutation leg M4 in the migration
    /// plan.  "Fixing" the legacy bug is a behaviour change and belongs in a
    /// separate, separately reviewed piece of work; it is registered as R20.
    fn state_mirror_byte(&self, _mirror_raw: u32) -> u8 {
        0x00
    }

    /// Legacy pushes `wram_size() & 0xFF` and `battery_wram_size() & 0xFF`
    /// (`datalatch.cpp:603-604`) — the **header** values, not the size the
    /// mapper allocated.
    fn state_wram_bytes(&self, spec: &LatchSpec) -> (u8, u8) {
        (
            (spec.wram_size_hdr as u8) & 0xFF,
            (spec.bat_wram_hdr as u8) & 0xFF,
        )
    }

    fn default_wram(&self) -> bool {
        // Legacy passes `wram = 0` for UNROM.
        false
    }

    fn supports_bus_conflict(&self) -> bool {
        // Legacy passes `busc = info->ines2 && info->submapper == 2`.
        true
    }

    /// Legacy `UNROM_Init` passes `adr0 = 0x8000`, `adr1 = 0xFFFF`.
    fn write_window(&self) -> (u32, u32) {
        (0x8000, 0xFFFF)
    }

    /// Legacy `UNROM_Init` passes `init = 0`.
    fn latch_init(&self) -> u8 {
        0
    }

    fn sync(&self, latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, latche as u32))?;
        // `~0` is reproduced as a u32 bit pattern; the C++ side masks it with
        // prg_mask16, which is what turns it into "the last bank".
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0xC000, !0u32))?;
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
            board: 2,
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
    fn the_board_reports_mapper_2() {
        assert_eq!(Uxrom.mapper_number(), 2);
    }

    #[test]
    fn sync_emits_three_ops_in_the_legacy_order() {
        let mut plan = Plan::new();
        Uxrom.sync(0x03, &mut plan).unwrap();
        assert_eq!(plan.len, 3);
        let ops = plan.as_slice();
        assert_eq!(ops[0].kind, OpKind::SetPrg16 as u8);
        assert_eq!(ops[0].a, 0x8000);
        assert_eq!(ops[0].b, 0x03);
        assert_eq!(ops[1].kind, OpKind::SetPrg16 as u8);
        assert_eq!(ops[1].a, 0xC000);
        assert_eq!(ops[1].b, !0u32);
        assert_eq!(ops[2].kind, OpKind::SetChr8 as u8);
        assert_eq!(ops[2].b, 0);
    }

    #[test]
    fn sync_carries_the_latch_value_verbatim() {
        for v in [0x00u8, 0x01, 0x07, 0x0F, 0xFF] {
            let mut plan = Plan::new();
            Uxrom.sync(v, &mut plan).unwrap();
            assert_eq!(plan.as_slice()[0].b, v as u32);
        }
    }

    #[test]
    fn the_state_mirror_byte_ignores_the_header_mirror() {
        // The legacy derivation is dead code (see state_mirror_byte), so the
        // byte is 0x00 for every header.  This test pins THAT, not the
        // derivation the legacy code meant to write.
        assert_eq!(Uxrom.state_mirror_byte(0), 0x00);
        assert_eq!(Uxrom.state_mirror_byte(1), 0x00);
        assert_eq!(Uxrom.state_mirror_byte(2), 0x00);
        assert_eq!(Uxrom.state_mirror_byte(0x100), 0x00);
    }

    #[test]
    fn the_header_wram_bytes_are_reported_verbatim() {
        let mut s = spec();
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        assert_eq!(Uxrom.state_wram_bytes(&s), (0x80, 0x00));
    }

    #[test]
    fn the_board_defaults_to_no_wram_but_supports_bus_conflict() {
        assert!(!Uxrom.default_wram());
        assert!(Uxrom.supports_bus_conflict());
    }
}
