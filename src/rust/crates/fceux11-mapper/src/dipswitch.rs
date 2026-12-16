//! The shared one-byte dipswitch cell.
//!
//! Legacy addrlatch keeps one file-scope `uint8 dipswitch` that two boards
//! touch:
//!
//! * mapper 60 (BMCD1038) reads it from its custom read handler and advances
//!   it on reset -- `dipswitch = (dipswitch + 1) & 3`, with **no** latch
//!   reset and **no** re-sync;
//! * UNIF `43272` registers it as the `"DIPSW"` savestate chunk but never
//!   reads it (legacy quirk, reproduced verbatim).
//!
//! The byte therefore has to be *shared*: Rust owns it, C++ reads it from the
//! read handler and the savestate loader writes it directly. This module is
//! the Rust half of that contract; `MapperInit::dipswitch_ptr` hands the
//! address to C++ and `register_dipswitch_state` (src/mapper_rust_exec.h)
//! registers it with the engine's state table.

/// The shared one-byte dipswitch.
///
/// The byte lives in its own heap cell, exactly like the datalatch family's
/// latch byte: the address must stay stable for the life of the cartridge,
/// because the savestate loader writes the restored value straight into it.
pub struct Dipswitch {
    cell: Box<u8>,
}

impl Dipswitch {
    /// A cell holding `initial`.
    pub fn new(initial: u8) -> Self {
        Self {
            cell: Box::new(initial),
        }
    }

    /// Stable address of the byte -- register it as the `"DIPSW"` ex-state.
    pub fn ptr(&mut self) -> *mut u8 {
        self.cell.as_mut()
    }

    /// The current value.
    pub fn get(&self) -> u8 {
        *self.cell
    }

    /// Overwrite the value (the savestate loader does this on load).
    pub fn set(&mut self, value: u8) {
        *self.cell = value;
    }

    /// Legacy `BMCD1038Reset`: `dipswitch = (dipswitch + 1) & 3`.
    ///
    /// Verbatim: the reset advances the dipswitch and does nothing else --
    /// it does not touch the latch and it does not re-sync the mapping.
    pub fn bump(&mut self) -> u8 {
        *self.cell = self.cell.wrapping_add(1) & 3;
        *self.cell
    }
}

/// The context-level dipswitch of the board `board`, if any.
///
/// This is the generic seam added in P1-d; the addrlatch boards (mapper 60
/// and UNIF `43272`) ended up owning their byte in `AddrLatch::dipswitch`,
/// so they report it through the board-level `MapperInit::dipswitch_ptr`
/// instead and this lookup stays empty for every board today.
pub fn board_dipswitch(_board: u32) -> Option<Dipswitch> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cell_holds_one_byte() {
        let mut d = Dipswitch::new(0x2A);
        assert_eq!(d.get(), 0x2A);
        assert!(!d.ptr().is_null());
        // SAFETY: the pointer comes from the cell's own heap allocation and
        // the cell is alive for the whole test.
        unsafe { *d.ptr() = 0x11 };
        assert_eq!(d.get(), 0x11, "the byte is shared, not copied");
    }

    #[test]
    fn bump_matches_the_legacy_reset() {
        let mut d = Dipswitch::new(0);
        assert_eq!(d.bump(), 1);
        assert_eq!(d.bump(), 2);
        assert_eq!(d.bump(), 3);
        assert_eq!(d.bump(), 0, "the legacy reset wraps at four");
    }

    #[test]
    fn the_context_level_seam_is_unused() {
        assert!(board_dipswitch(0).is_none());
        // Mapper 60's byte lives in `AddrLatch::dipswitch` (board-level
        // `dipswitch_ptr`), not in this fallback seam.
        assert!(board_dipswitch(60).is_none());
        assert!(board_dipswitch(303).is_none());
    }
}
