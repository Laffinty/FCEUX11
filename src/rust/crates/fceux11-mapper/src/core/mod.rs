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
    /// Both loaders copy this field into the legacy Cart member right after
    /// board Init (`ines.cpp` and `unif.cpp` call
    /// `Cart::set_mirror(CartInfo::mirror)`), so it is the verbatim source of
    /// what `MapperStrategyA::save_mapper_state()` used to read as
    /// `mirror_raw()`.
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
    /// `CartInfo::CRC32` verbatim. MMC3 needs it for the hook variant
    /// selection and for mapper 4's Low-G-Man `ws = 0` branch (P1-c).
    pub crc32: u32,
    /// Explicit board PRG size in KiB (`GenMMC3_Init`'s `prg` argument).
    pub prg_kb: u32,
    /// Explicit board CHR size in KiB (`GenMMC3_Init`'s `chr` argument).
    pub chr_kb: u32,
    /// Explicit board WRAM size in KiB (`GenMMC3_Init`'s `wram` argument).
    pub wram_kb: u32,
    /// Non-zero when the UNIF loader has `UNIFchrrama` set.
    pub unif_chrram: u8,
    /// Non-zero when the PRG mapping is split across two chips (mapper 205's
    /// `PRGsize[1] != 0` branch).
    pub split_prg_chip: u8,
    /// Non-zero when the CHR mapping is split across two chips (mapper 205's
    /// `CHRsize[1] != 0` branch).
    pub split_chr_chip: u8,
    pub _pad2: u8,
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

    /// The MMC3 state machine's view of this spec (P2 pilot boards).
    pub const fn mmc3(self) -> crate::boards::mmc3::Mmc3Spec {
        crate::boards::mmc3::Mmc3Spec {
            board: self.board,
            mapper_number: self.mapper_number,
            mirror: self.mirror,
            battery: self.battery,
            crc32: self.crc32,
            wram_size_hdr: self.wram_size_hdr,
            bat_wram_hdr: self.bat_wram_hdr,
            wram_kb: self.wram_kb,
            unif_chrram: self.unif_chrram,
            split_prg_chip: self.split_prg_chip,
            split_chr_chip: self.split_chr_chip,
            prg_banks_16k: self.prg_banks_16k,
            submapper: self.submapper,
            chr_kb: self.chr_kb,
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
            crc32: 0xDEAD_BEEF,
            prg_kb: 512,
            chr_kb: 256,
            wram_kb: 8,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    #[test]
    fn the_spec_layout_is_stable() {
        // The C++ side fills this struct field by field; a size change without
        // a matching header change would silently shift every field.
        assert_eq!(std::mem::size_of::<MapperSpec>(), 52);
        assert_eq!(std::mem::align_of::<MapperSpec>(), 4);
        // Pre-rev-5 fields stay at their frozen offsets (the three bridges
        // zero the struct and set fields by name, but the ABI contract still
        // pins the layout).
        assert_eq!(std::mem::offset_of!(MapperSpec, board), 0);
        assert_eq!(std::mem::offset_of!(MapperSpec, mapper_number), 4);
        assert_eq!(std::mem::offset_of!(MapperSpec, prg_banks_16k), 8);
        assert_eq!(std::mem::offset_of!(MapperSpec, chr_banks_8k), 12);
        assert_eq!(std::mem::offset_of!(MapperSpec, mirror), 16);
        assert_eq!(std::mem::offset_of!(MapperSpec, battery), 20);
        assert_eq!(std::mem::offset_of!(MapperSpec, ines2), 21);
        assert_eq!(std::mem::offset_of!(MapperSpec, submapper), 22);
        assert_eq!(std::mem::offset_of!(MapperSpec, wram_size_hdr), 24);
        assert_eq!(std::mem::offset_of!(MapperSpec, bat_wram_hdr), 28);
        // Rev 5 additive fields.
        assert_eq!(std::mem::offset_of!(MapperSpec, crc32), 32);
        assert_eq!(std::mem::offset_of!(MapperSpec, prg_kb), 36);
        assert_eq!(std::mem::offset_of!(MapperSpec, chr_kb), 40);
        assert_eq!(std::mem::offset_of!(MapperSpec, wram_kb), 44);
        assert_eq!(std::mem::offset_of!(MapperSpec, unif_chrram), 48);
        assert_eq!(std::mem::offset_of!(MapperSpec, split_prg_chip), 49);
        assert_eq!(std::mem::offset_of!(MapperSpec, split_chr_chip), 50);
        assert_eq!(std::mem::offset_of!(MapperSpec, _pad2), 51);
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
