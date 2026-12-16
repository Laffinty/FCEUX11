//! Board-agnostic core: the one spec the C ABI speaks, the one error type, and
//! the projections onto each family's own input.
//!
//! Before P1 each family had its own ABI struct (`Mapper0Spec`, `LatchSpec`)
//! and its own error enum, and each had its own set of `#[no_mangle]` symbols,
//! so a second family cost a second ABI. P1 collapses them: the C++ side fills
//! one [`MapperSpec`] and calls one `fceux11_mapper_*` symbol set, and the
//! board is resolved once, in `fceux11_mapper_create`.
//!
//! What stays family-specific on purpose: the state machines themselves
//! (`crate::boards::nrom`, `crate::boards::latch`) and their own spec structs,
//! so neither family's existing unit tests had to change shape.

use crate::plan::PlanFull;

/// Everything the C ABI needs to know about a cartridge.
///
/// Field order is ABI (`#[repr(C)]`). This is the **only** spec struct that
/// crosses the boundary; [`MapperSpec::nrom`] and [`MapperSpec::latch`] project
/// it onto the family state machines' own inputs.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MapperSpec {
    /// Which board: 0 = NROM; 2 / 3 / 7 / 13 = the datalatch family.
    ///
    /// The dispatch happens once, in `fceux11_mapper_create`; nothing after
    /// that takes a board id.
    pub board: u32,
    /// `CartInfo::mapper_number` verbatim.
    ///
    /// NROM's 16-byte state body starts with it (and the UNIF path reports its
    /// own number through the same field), so it must not be derived from
    /// `board`. The latch family ignores it — its boards report their own
    /// number through `LatchBoard::mapper_number`.
    pub mapper_number: u32,
    /// PRG-ROM size in 16 KiB banks, after the loader's power-of-two rounding.
    /// Read by NROM only.
    pub prg_banks_16k: u32,
    /// CHR-ROM size in 8 KiB banks (0 when the cart has CHR-RAM). NROM only.
    pub chr_banks_8k: u32,
    /// `CartInfo::mirror` verbatim — the header's mirroring value.
    ///
    /// ⚠️ **This is NOT `Cart::mirror_raw()`**, which is what the legacy state
    /// body read. The two differ on the iNES path: `Cart::set_mirror()` is
    /// only ever called from `src/unif.cpp`, so for an iNES cartridge
    /// `mirror_raw()` stays at its default 0 while this field carries the
    /// header value. Harmless today — UNROM's state mirror byte is pinned to
    /// `0x00` (R20) — but if that legacy dead code is ever "fixed", the two
    /// sources would produce different bytes.
    pub mirror: u32,
    /// `CartInfo::battery` verbatim — header byte 6 bit 1.
    pub battery: u8,
    /// `CartInfo::ines2` verbatim — non-zero for a NES 2.0 header.
    pub ines2: u8,
    /// `CartInfo::submapper` verbatim.
    pub submapper: u8,
    pub _pad: u8,
    /// `CartInfo::wram_size` verbatim — a header value.
    pub wram_size_hdr: i32,
    /// `CartInfo::battery_wram_size` verbatim — a header value.
    pub bat_wram_hdr: i32,
}

impl MapperSpec {
    /// The NROM state machine's view of this spec.
    pub const fn nrom(self) -> crate::boards::nrom::Mapper0Spec {
        crate::boards::nrom::Mapper0Spec {
            mapper_number: self.mapper_number,
            prg_banks_16k: self.prg_banks_16k,
            chr_banks_8k: self.chr_banks_8k,
            mirror: self.mirror,
            battery: self.battery,
            ines2: self.ines2,
            submapper: self.submapper,
            _pad: self._pad,
            wram_size_hdr: self.wram_size_hdr,
            bat_wram_hdr: self.bat_wram_hdr,
        }
    }

    /// The addrlatch state machine's view of this spec.
    pub const fn addrlatch(self) -> crate::boards::addrlatch::AddrLatchSpec {
        crate::boards::addrlatch::AddrLatchSpec {
            board: self.board,
            mirror: self.mirror,
            battery: self.battery,
            ines2: self.ines2,
            submapper: self.submapper,
            _pad: self._pad,
            wram_size_hdr: self.wram_size_hdr,
            bat_wram_hdr: self.bat_wram_hdr,
        }
    }

    /// The datalatch state machine's view of this spec.
    pub const fn latch(self) -> crate::boards::latch::LatchSpec {
        crate::boards::latch::LatchSpec {
            board: self.board,
            mirror: self.mirror,
            battery: self.battery,
            ines2: self.ines2,
            submapper: self.submapper,
            _pad: self._pad,
            wram_size_hdr: self.wram_size_hdr,
            bat_wram_hdr: self.bat_wram_hdr,
        }
    }
}

/// Why a mapper entry point refused.
///
/// One type for every family: the codes were already identical, so two enums
/// bought nothing and could drift apart. `Mapper0Error` and `LatchError` are
/// aliases of this, which is why no existing test had to change.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MapperError {
    /// A required pointer was null.
    NullPointer,
    /// The spec cannot describe a cartridge of that board.
    BadSpec,
    /// The context is closed (or was never created).
    BadState,
    /// The plan had no room left; the caller must not proceed.
    PlanFull,
}

impl MapperError {
    /// The negative code handed to C++.
    pub const fn code(self) -> i32 {
        match self {
            MapperError::NullPointer => -1,
            MapperError::BadSpec => -2,
            MapperError::BadState => -3,
            MapperError::PlanFull => -4,
        }
    }
}

impl From<PlanFull> for MapperError {
    fn from(_: PlanFull) -> Self {
        MapperError::PlanFull
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: 0,
            prg_banks_16k: 2,
            chr_banks_8k: 1,
            mirror: 1,
            battery: 1,
            ines2: 0,
            submapper: 3,
            _pad: 0,
            wram_size_hdr: 128,
            bat_wram_hdr: 8192,
        }
    }

    #[test]
    fn the_spec_layout_is_stable() {
        // The C++ side fills this struct field by field; a size change without
        // a matching header change would silently shift every field.
        assert_eq!(std::mem::size_of::<MapperSpec>(), 32);
        assert_eq!(std::mem::align_of::<MapperSpec>(), 4);
    }

    #[test]
    fn the_nrom_projection_carries_the_bank_counts_and_mapper_number() {
        let nrom = spec(0).nrom();
        assert_eq!(nrom.mapper_number, 0);
        assert_eq!(nrom.prg_banks_16k, 2);
        assert_eq!(nrom.chr_banks_8k, 1);
        assert_eq!(nrom.mirror, 1);
        assert_eq!(nrom.battery, 1);
        assert_eq!(nrom.submapper, 3);
        assert_eq!(nrom.wram_size_hdr, 128);
        assert_eq!(nrom.bat_wram_hdr, 8192);
    }

    #[test]
    fn the_latch_projection_carries_the_board_and_drops_the_bank_counts() {
        let latch = spec(7).latch();
        assert_eq!(latch.board, 7);
        assert_eq!(latch.mirror, 1);
        assert_eq!(latch.battery, 1);
        assert_eq!(latch.submapper, 3);
        assert_eq!(latch.wram_size_hdr, 128);
        assert_eq!(latch.bat_wram_hdr, 8192);
    }

    #[test]
    fn the_error_codes_are_the_frozen_negative_set() {
        assert_eq!(MapperError::NullPointer.code(), -1);
        assert_eq!(MapperError::BadSpec.code(), -2);
        assert_eq!(MapperError::BadState.code(), -3);
        assert_eq!(MapperError::PlanFull.code(), -4);
    }
}
