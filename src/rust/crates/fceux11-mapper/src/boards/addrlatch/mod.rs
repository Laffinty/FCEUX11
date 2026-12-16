//! The addrlatch family as one shared core plus one profile table.
//!
//! This mirrors the legacy C++ in `src/boards/addrlatch.cpp` op for op: the
//! per-board `*Sync` functions plus the shared `Latch_Init` / `LatchPower` /
//! `LatchWrite` / `StateRestore` machinery.  The family differs from the
//! datalatch family in three ways, and all three are load-bearing:
//!
//! * the latch is **16 bits** wide (`uint16 latche`),
//! * the write handler stores the **address** of the write, not its value,
//!
//! # Why one core
//!
//! The boards share **exactly** the parts legacy shares (`Latch_Init`,
//! their `sync` does plus a few constants.  So the core owns the shared
//! parts and [`profiles::PROFILES`] owns the differences.
//!
//! * The core keeps **no global state**: every [`AddrLatch`] owns its own
//!   latch word, its own dipswitch byte and its own WRAM.  Legacy kept all
//!   of them in file-scope statics, so loading two of these boards in a row
//!   leaked one board's latch value into the next.
//!
//! # Parity notes (read before changing anything)
//!
//! * **The latch word is shared with C++.**  Legacy registers `&latche` as
//!   the **two-byte** ex-state `"LATC"`, so the savestate loader writes the
//!   restored value straight into the live word.  Rust therefore keeps the
//!   word in its own heap cell and hands C++ a stable pointer to it; the
//!   width travels with it in `MapperInit::latche_len`.
//! * **The WRAM is allocated here, but its contents are not.**  C++ fills it
//!   with `FCEU_MemoryRand`, whose pattern depends on `RAMInitOption`.
//! * **`defread` defaults to `CartBROB`** — the open-bus reader — not
//!   `CartBR`.  Mapper 60 and mapper 59 pass their own read function.
//! * **The read window is `$6000-$FFFF`** (legacy `LatchPower`), not
//!   `$8000-$FFFF` as in the datalatch family.
//! * **Mapper 60's reset only advances the dipswitch.**  It does not reset
//!   the latch and does not re-sync; see [`profiles::ResetKind`].
//! * **The state body is `MapperStrategyA`'s 16-byte default** — the same
//!   shape the A-class boards have always had, pinned by
//!   `tests/fixtures/golden_mapper/mapper58.bin` and its four siblings.

use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_ADDRLATCH_BMCD1038_READ, HANDLER_ADDRLATCH_M212_READ,
    HANDLER_ADDRLATCH_M59_READ, HANDLER_ADDRLATCH_UNL43272_READ, HANDLER_ADDRLATCH_WRITE,
    HANDLER_CART_BR, HANDLER_CART_BROB, HANDLER_CART_BW,
};

pub mod profiles;

pub use profiles::{AddrLatchProfile, ReadKind, ResetKind};

/// WRAM size the addrlatch boards allocate when they have WRAM at all.
pub const WRAM_SIZE: usize = 8192;
/// The PRG chip index the WRAM is mapped through (`setprg8r(0x10, ...)`).
pub const WRAM_CHIP: u8 = 0x10;
/// Length of the mapper-state body: the `MapperStrategyA` default.
pub const STATE_LEN: usize = 16;

/// Which board an [`AddrLatch`] is: a handle to one row of
/// [`profiles::PROFILES`].
#[derive(Copy, Clone, Debug)]
pub struct Board(&'static AddrLatchProfile);

impl PartialEq for Board {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}
impl Eq for Board {}

impl Board {
    /// The board code used in [`AddrLatchSpec::board`].
    pub const fn code(self) -> u32 {
        self.0.code
    }

    /// Resolve a board code.
    pub fn from_code(code: u32) -> Option<Self> {
        profiles::profile_for(code).map(Board)
    }

    /// The mapper number the state body carries in its first field.
    pub const fn mapper_number(self) -> u32 {
        self.0.mapper_number
    }

    /// The row behind this handle.
    pub const fn profile(self) -> &'static AddrLatchProfile {
        self.0
    }
}

/// Everything the state machine needs to know about the cartridge.
///
/// This is the family's own view of the cartridge.  The struct that crosses
/// the C ABI is [`crate::core::MapperSpec`];
/// [`crate::core::MapperSpec::addrlatch`] projects it onto this one, so
/// nothing here is ABI any more and the layout is Rust's own.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AddrLatchSpec {
    /// Which board: an iNES mapper number.
    pub board: u32,
    /// `CartInfo::mirror` verbatim — the header's mirroring value.
    pub mirror: u32,
    pub battery: u8,
    pub ines2: u8,
    pub submapper: u8,
    pub _pad: u8,
    /// `CartInfo::wram_size` verbatim — a header value.
    pub wram_size_hdr: i32,
    /// `CartInfo::battery_wram_size` verbatim — a header value.
    pub bat_wram_hdr: i32,
}

/// Why an addrlatch entry point refused.
pub type AddrLatchError = crate::core::MapperError;

/// An addrlatch cartridge: one board's profile plus the state it owns.
pub struct AddrLatch {
    board: Board,
    spec: AddrLatchSpec,
    /// The live 16-bit latch word, in its own heap cell so C++ can hold a
    /// stable pointer to it for the two-byte `"LATC"` ex-state.
    latche: Box<u16>,
    /// The shared dipswitch byte (mapper 60 only).
    dipswitch: Option<Box<u8>>,
    /// The WRAM buffer, when the board has one.
    wram: Option<Box<[u8; WRAM_SIZE]>>,
}

impl AddrLatch {
    /// Create the cartridge.
    pub fn new(spec: AddrLatchSpec) -> Result<Self, AddrLatchError> {
        let board = Board::from_code(spec.board).ok_or(AddrLatchError::BadSpec)?;
        Ok(Self::with_profile(board, spec))
    }

    /// Build the cartridge around a profile row.
    pub fn with_profile(board: Board, spec: AddrLatchSpec) -> Self {
        let profile = board.profile();
        Self {
            board,
            spec,
            latche: Box::new(0),
            dipswitch: if profile.has_dipswitch {
                Some(Box::new(0))
            } else {
                None
            },
            wram: if profile.default_wram {
                Some(Box::new([0u8; WRAM_SIZE]))
            } else {
                None
            },
        }
    }

    pub fn spec(&self) -> &AddrLatchSpec {
        &self.spec
    }

    /// The board handle.
    pub fn board(&self) -> Board {
        self.board
    }

    /// The state body's length (16 — `MapperStrategyA`'s default body).
    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Whether the cart ends up with a WRAM window.
    pub fn has_wram(&self) -> bool {
        self.wram.is_some()
    }

    /// Whether the cart is battery-backed (header byte 6 bit 1).
    pub fn has_battery(&self) -> bool {
        self.spec.battery != 0
    }

    /// The live latch word.
    pub fn latche(&self) -> u16 {
        *self.latche
    }

    /// Stable address of the live latch word.
    ///
    /// C++ registers this as the **two-byte** ex-state `"LATC"`, exactly
    /// like legacy registers `&latche`.  The address is stable for the life
    /// of the context.
    pub fn latche_ptr(&mut self) -> *mut u8 {
        self.latche.as_mut() as *mut u16 as *mut u8
    }

    /// The shared dipswitch byte, when the board has one.
    pub fn dipswitch(&self) -> Option<u8> {
        self.dipswitch.as_ref().map(|d| **d)
    }

    /// Stable address of the shared dipswitch byte, or null when the board
    /// has none.  C++ registers it as the `"DIPSW"` ex-state.
    pub fn dipswitch_ptr(&mut self) -> *mut u8 {
        match self.dipswitch.as_mut() {
            Some(d) => d.as_mut(),
            None => std::ptr::null_mut(),
        }
    }

    /// Stable address of the WRAM, or null when the cart has none.
    pub fn wram_ptr(&mut self) -> *mut u8 {
        match self.wram.as_mut() {
            Some(w) => w.as_mut_ptr(),
            None => std::ptr::null_mut(),
        }
    }

    /// WRAM length in bytes (0 when the cart has no WRAM).
    pub fn wram_len(&self) -> u32 {
        if self.wram.is_some() {
            WRAM_SIZE as u32
        } else {
            0
        }
    }

    /// The handler id the board installs on its read window.
    pub fn read_handler_id(&self) -> u8 {
        match self.board.profile().read {
            ReadKind::OpenBus => HANDLER_CART_BROB,
            ReadKind::Bmcd1038 => HANDLER_ADDRLATCH_BMCD1038_READ,
            ReadKind::M59 => HANDLER_ADDRLATCH_M59_READ,
            ReadKind::M212 => HANDLER_ADDRLATCH_M212_READ,
            ReadKind::Unl43272 => HANDLER_ADDRLATCH_UNL43272_READ,
        }
    }

    /// The init-phase bus effects.
    ///
    /// Legacy addrlatch's `Latch_Init` has **no** init-phase bus effect:
    /// unlike the datalatch family it has no iNES 2.0 branch, so nothing is
    /// installed on the bus before the first power.  The WRAM mapping is
    /// engine registration, and the C++ init trampoline does it.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), AddrLatchError> {
        plan.clear();
        Ok(())
    }

    /// Produce the power-on mapping plan.
    ///
    /// Mirrors legacy `LatchPower` in order: reset the latch word, apply the
    /// board's mapping, install the read window (and the WRAM window when
    /// the board has WRAM), and finally install the latch write window —
    /// last, so it wins where it overlaps.
    pub fn power(&mut self, plan: &mut Plan) -> Result<(), AddrLatchError> {
        plan.clear();
        *self.latche = self.board.profile().latch_init;
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;

        if self.has_wram() {
            plan.push(PlanOp::new(OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF))?;
            plan.push(PlanOp::new(OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF))?;
            plan.push(PlanOp::new(
                OpKind::CheatRam,
                0,
                (WRAM_SIZE as u32) >> 10,
                0x6000,
            ))?;
        } else {
            plan.push(PlanOp::new(
                OpKind::InstallRead,
                self.read_handler_id(),
                0x6000,
                0xFFFF,
            ))?;
        }

        let (adr0, adr1) = profile.write_window;
        plan.push(PlanOp::new(
            OpKind::InstallWrite,
            HANDLER_ADDRLATCH_WRITE,
            adr0,
            adr1,
        ))?;
        Ok(())
    }

    /// Handle a CPU write to the latch window.
    ///
    /// Legacy `LatchWrite` (`addrlatch.cpp:34-37`): `latche = A; WSync();` —
    /// the **address** of the write, not its value, truncated to the 16-bit
    /// latch word.  The written value is ignored entirely.
    pub fn write(
        &mut self,
        addr: u32,
        _val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), AddrLatchError> {
        plan.clear();
        *self.latche = (addr & 0xFFFF) as u16;
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;
        Ok(())
    }

    /// The reset phase.
    ///
    /// Legacy `LatchReset` resets the latch word and re-syncs; mapper 60's
    /// `BMCD1038Reset` only advances the dipswitch — no latch reset, no
    /// re-sync — and produces an empty plan.
    pub fn reset(&mut self, plan: &mut Plan) -> Result<(), AddrLatchError> {
        plan.clear();
        let profile = self.board.profile();
        match profile.reset {
            ResetKind::LatchDefault => {
                *self.latche = profile.latch_init;
                (profile.sync)(&self.spec, self.latche(), plan)?;
            }
            ResetKind::Bmcd1038Dip => {
                if let Some(dip) = self.dipswitch.as_mut() {
                    **dip = (**dip).wrapping_add(1) & 3;
                }
            }
            ResetKind::Unl43272Zero => {
                // Legacy `UNL43272Reset`: `latche = 0` and a re-sync — it
                // ignores the board's own init value (0x0081).
                *self.latche = 0;
                (profile.sync)(&self.spec, self.latche(), plan)?;
            }
        }
        Ok(())
    }

    /// Re-apply the mapping for the *current* latch value.
    ///
    /// Legacy `StateRestore` calls `WSync()` and nothing else — it does
    /// **not** reset the latch word.  A savestate load restores the word
    /// through the `"LATC"` ex-state and then calls this, so the mapping
    /// follows the restored value.
    pub fn resync(&self, plan: &mut Plan) -> Result<(), AddrLatchError> {
        plan.clear();
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;
        Ok(())
    }

    /// Write the mapper-state body, returning its length.
    ///
    /// The body is `MapperStrategyA`'s 16-byte default: four little-endian
    /// `u32`s — `mapper_number`, `mirror_raw`, `wram_size`,
    /// `battery_wram_size`.
    ///
    /// Legacy `MapperStrategyA::save_mapper_state()` packed the **Cart
    /// members**, which both loaders populate from `CartInfo` right after the
    /// board Init: `ines.cpp` calls `set_mirror(iNESCart.mirror)`,
    /// `set_wram_size(iNESCart.wram_size)` and the battery counterpart; the
    /// UNIF loader leaves the WRAM fields at 0 and calls
    /// `set_mirror(UNIFCart.mirror)`. `info->mirror` / `info->wram_size` /
    /// `info->battery_wram_size` are the exact same `CartInfo` fields, so the
    /// spec captured at Init carries them verbatim. (Hard-coding 0 for the
    /// mirror field was wrong: an iNES cart with vertical mirroring has a
    /// non-zero raw mirror value.)
    pub fn snapshot(&self, dst: &mut [u8]) -> Result<usize, AddrLatchError> {
        if dst.len() < STATE_LEN {
            return Err(AddrLatchError::BadState);
        }
        Ok(crate::state::encode_snapshot(
            self.board.mapper_number(),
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
    use crate::plan::{
        HANDLER_ADDRLATCH_BMCD1038_READ, HANDLER_ADDRLATCH_M59_READ,
        HANDLER_ADDRLATCH_WRITE, HANDLER_CART_BROB,
    };

    fn spec(board: u32) -> AddrLatchSpec {
        AddrLatchSpec {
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

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    const A_CODES: [u32; 5] = [58, 59, 60, 61, 92];

    // -- board resolution ---------------------------------------------------

    #[test]
    fn board_codes_round_trip() {
        for code in A_CODES {
            let b = Board::from_code(code).expect("known code");
            assert_eq!(b.code(), code);
        }
        assert_eq!(Board::from_code(0), None);
        assert_eq!(Board::from_code(2), None, "2 is a datalatch board");
        assert_eq!(Board::from_code(300), None);
    }

    #[test]
    fn new_rejects_an_unknown_board() {
        assert!(AddrLatch::new(spec(99)).is_err());
    }

    /// Every A-class board's window, init value, reader and reset behaviour,
    /// straight from the legacy `Latch_Init` calls.
    #[test]
    fn every_board_reports_the_legacy_constants() {
        let expected: [(u32, u16, ReadKind, ResetKind, bool); 5] = [
            (58, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false),
            (59, 0x0000, ReadKind::M59, ResetKind::LatchDefault, false),
            (60, 0x0000, ReadKind::Bmcd1038, ResetKind::Bmcd1038Dip, true),
            (61, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false),
            (92, 0x80B0, ReadKind::OpenBus, ResetKind::LatchDefault, false),
        ];
        for (code, init, read, reset, dip) in expected {
            let p = Board::from_code(code).unwrap().profile();
            assert_eq!(p.write_window, (0x8000, 0xFFFF), "mapper {code} window");
            assert_eq!(p.latch_init, init, "mapper {code} init");
            assert_eq!(p.read, read, "mapper {code} reader");
            assert_eq!(p.reset, reset, "mapper {code} reset");
            assert_eq!(p.has_dipswitch, dip, "mapper {code} dipswitch");
            assert!(!p.default_wram, "mapper {code} has no WRAM in the A class");
        }
    }

    /// The B and C class boards' constants, straight from the legacy
    /// `Latch_Init` calls.  The behavioural anchor for these boards is the
    /// legacy fingerprint (tests/fixtures/golden_addrlatch_fingerprint.txt),
    /// which is captured from the legacy implementation itself; this test pins
    /// the data around it.
    #[test]
    fn every_bc_board_reports_the_legacy_constants() {
        let expected: [(u32, u16, ReadKind, ResetKind, bool, bool); 18] = [
            (174, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (200, 0xFFFF, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (201, 0xFFFF, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (202, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (204, 0xFFFF, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (212, 0x0000, ReadKind::M212, ResetKind::LatchDefault, false, false),
            (213, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (214, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (217, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (227, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, true, false),
            (229, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (231, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (242, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, true, false),
            (261, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (302, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (303, 0x0081, ReadKind::Unl43272, ResetKind::Unl43272Zero, false, true),
            (304, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
            (305, 0x0000, ReadKind::OpenBus, ResetKind::LatchDefault, false, false),
        ];
        for (code, init, read, reset, wram, dip) in expected {
            let p = Board::from_code(code).unwrap().profile();
            assert_eq!(p.write_window, (0x8000, 0xFFFF), "mapper {code} window");
            assert_eq!(p.latch_init, init, "mapper {code} init");
            assert_eq!(p.read, read, "mapper {code} reader");
            assert_eq!(p.reset, reset, "mapper {code} reset");
            assert_eq!(p.default_wram, wram, "mapper {code} WRAM");
            assert_eq!(p.has_dipswitch, dip, "mapper {code} dipswitch");
        }
    }

    // -- the power plans ---------------------------------------------------

    /// The full op list each board emits at power.  Hand-copied from the
    /// legacy `*Sync` bodies — this is the independent anchor that says the
    /// migration is right (G11).
    #[test]
    fn every_board_emits_the_legacy_power_plan() {
        let expected: [(u32, Vec<(u8, u8, u32, u32)>); 5] = [
            (
                58,
                vec![
                    (4, 0, 0x8000, 0),   // setprg32(0x8000, (latche >> 1) & 3)
                    (7, 0, 0, 0),       // setchr8((latche >> 3) & 7)
                    (8, 0, 1, 0),       // setmirror(((latche & 0x80) >> 7) ^ 1)
                    (11, HANDLER_CART_BROB, 0x6000, 0xFFFF),
                    (12, HANDLER_ADDRLATCH_WRITE, 0x8000, 0xFFFF),
                ],
            ),
            (
                59,
                vec![
                    (4, 0, 0x8000, 0),   // setprg32(0x8000, (latche >> 4) & 7)
                    (7, 0, 0, 0),       // setchr8(latche & 0x7)
                    (8, 0, 0, 0),       // setmirror((latche >> 3) & 1)
                    (11, HANDLER_ADDRLATCH_M59_READ, 0x6000, 0xFFFF),
                    (12, HANDLER_ADDRLATCH_WRITE, 0x8000, 0xFFFF),
                ],
            ),
            (
                60,
                vec![
                    (4, 0, 0x8000, 0),   // setprg32(0x8000, (latche & 0x60) >> 5)
                    (7, 0, 0, 0),       // setchr8(latche & 7)
                    (8, 0, 1, 0),       // setmirror(((latche & 8) >> 3) ^ 1)
                    (11, HANDLER_ADDRLATCH_BMCD1038_READ, 0x6000, 0xFFFF),
                    (12, HANDLER_ADDRLATCH_WRITE, 0x8000, 0xFFFF),
                ],
            ),
            (
                61,
                vec![
                    (4, 0, 0x8000, 0),   // setprg32(0x8000, latche & 0xF)
                    (7, 0, 0, 0),       // setchr8(0)
                    (8, 0, 1, 0),       // setmirror(((latche >> 7) & 1) ^ 1)
                    (11, HANDLER_CART_BROB, 0x6000, 0xFFFF),
                    (12, HANDLER_ADDRLATCH_WRITE, 0x8000, 0xFFFF),
                ],
            ),
            (
                92,
                vec![
                    (3, 0, 0x8000, 0),   // setprg16(0x8000, 0)
                    (3, 0, 0xC000, 0),   // setprg16(0xC000, latche & 15)  [reg 0xB0]
                    (11, HANDLER_CART_BROB, 0x6000, 0xFFFF),
                    (12, HANDLER_ADDRLATCH_WRITE, 0x8000, 0xFFFF),
                ],
            ),
        ];
        for (code, want) in expected {
            let mut latch = AddrLatch::new(spec(code)).unwrap();
            let mut plan = Plan::new();
            latch.power(&mut plan).unwrap();
            assert_eq!(ops(&plan), want, "mapper {code} power plan");
        }
    }

    // -- the write handler -------------------------------------------------

    /// Legacy `LatchWrite` stores the **address** of the write, not its
    /// value, and the latch is **16 bits** wide.
    #[test]
    fn a_write_stores_the_address_not_the_value() {
        let mut latch = AddrLatch::new(spec(58)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8123, 0xAB, 0x00, &mut plan).unwrap();
        assert_eq!(latch.latche(), 0x8123);
        assert_eq!(
            ops(&plan),
            vec![
                (4, 0, 0x8000, 1),   // setprg32(0x8000, (0x8123 >> 1) & 3)
                (7, 0, 0, 4),       // setchr8((0x8123 >> 3) & 7)
                (8, 0, 1, 0),       // setmirror(((0x8123 & 0x80) >> 7) ^ 1)
            ],
            "the plan follows the address, not the written value"
        );
    }

    /// Mapper 92 compares the latch against 0x9000 with a **16-bit**
    /// comparison; truncating to 8 bits would pick the wrong branch.
    #[test]
    fn mapper92_keeps_the_high_half_of_the_latch() {
        let mut latch = AddrLatch::new(spec(92)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x90D0, 0x00, 0x00, &mut plan).unwrap();
        assert_eq!(latch.latche(), 0x90D0);
        assert_eq!(
            ops(&plan),
            vec![
                (3, 0, 0x8000, 0),   // setprg16(0x8000, 0)
                (3, 0, 0xC000, 0),   // setprg16(0xC000, latche & 15)  [reg 0xD0]
            ],
            "latche >= 0x9000 selects the high branch"
        );
    }

    /// Mapper 227 emits the CHR write-protection op first on every sync: a
    /// non-battery cart protects CHR-RAM when latch bit 7 is set, and a
    /// battery cart never protects it (legacy `!hasBattery && (latche & 0x80)
    /// == 0x80`).
    #[test]
    fn mapper227_chr_write_protect_follows_battery_and_latch() {
        let mut latch = AddrLatch::new(spec(227)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8000, 0x00, 0x00, &mut plan).unwrap();
        assert_eq!(
            ops(&plan)[0],
            (15, 0, 0x2000, 1),
            "bit 7 clear: CHR-RAM stays writable"
        );
        latch.write(0x8080, 0x00, 0x00, &mut plan).unwrap();
        assert_eq!(
            ops(&plan)[0],
            (15, 0, 0x2000, 0),
            "bit 7 set on a non-battery cart: CHR-RAM is protected"
        );

        let mut s = spec(227);
        s.battery = 1;
        let mut battery = AddrLatch::new(s).unwrap();
        battery.write(0x8080, 0x00, 0x00, &mut plan).unwrap();
        assert_eq!(
            ops(&plan)[0],
            (15, 0, 0x2000, 1),
            "a battery cart never turns the CHR-RAM protect on"
        );
    }

    // -- the reset phase ---------------------------------------------------

    /// Legacy `BMCD1038Reset` advances the dipswitch and does **nothing
    /// else**: no latch reset, no re-sync, so the plan stays empty.
    #[test]
    fn mapper60_reset_only_advances_the_dipswitch() {
        let mut latch = AddrLatch::new(spec(60)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8123, 0x00, 0x00, &mut plan).unwrap();
        assert_eq!(latch.dipswitch(), Some(0));
        latch.reset(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "the legacy reset re-syncs nothing");
        assert_eq!(latch.latche(), 0x8123, "the latch is not reset");
        assert_eq!(latch.dipswitch(), Some(1));
        latch.reset(&mut plan).unwrap();
        assert_eq!(latch.dipswitch(), Some(2));
    }

    /// Legacy `LatchReset`: the latch goes back to its init value and the
    /// board re-syncs.
    #[test]
    fn the_default_reset_restores_the_init_value_and_syncs() {
        let mut latch = AddrLatch::new(spec(58)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8123, 0x00, 0x00, &mut plan).unwrap();
        latch.reset(&mut plan).unwrap();
        assert_eq!(latch.latche(), 0x0000);
        assert_eq!(
            ops(&plan),
            vec![(4, 0, 0x8000, 0), (7, 0, 0, 0), (8, 0, 1, 0)],
            "the reset re-syncs with the init value"
        );
    }

    // -- the state body -----------------------------------------------------

    /// The body is MapperStrategyA's 16-byte default: the mapper number
    /// first, then three zero fields (the A-class goldens pin exactly this).
    #[test]
    fn the_state_body_is_the_sixteen_byte_default() {
        for code in A_CODES {
            let latch = AddrLatch::new(spec(code)).unwrap();
            let mut dst = [0xAAu8; 16];
            assert_eq!(latch.snapshot(&mut dst).unwrap(), 16);
            assert_eq!(dst[0], code as u8, "mapper {code} body");
            assert_eq!(&dst[1..16], &[0u8; 15], "mapper {code} body tail");
        }
    }

    /// The other three fields are the header/CartInfo values, not constants:
    /// the loaders copy them into the legacy Cart members the body used to
    /// read (mirror_raw especially — an iNES cart can carry a non-zero value).
    #[test]
    fn the_state_body_carries_mirror_and_wram_header_fields() {
        let mut s = spec(60);
        s.mirror = 1;
        s.wram_size_hdr = 8192;
        s.bat_wram_hdr = 8192;
        let latch = AddrLatch::new(s).unwrap();
        let mut dst = [0u8; 16];
        assert_eq!(latch.snapshot(&mut dst).unwrap(), 16);
        let (mapper, mirror, wram, bat) =
            crate::state::decode_snapshot(&dst).expect("16-byte body decodes");
        assert_eq!(mapper, 60);
        assert_eq!(mirror, 1);
        assert_eq!(wram, 8192);
        assert_eq!(bat, 8192);
    }

    #[test]
    fn the_state_body_refuses_a_short_buffer() {
        let latch = AddrLatch::new(spec(58)).unwrap();
        let mut dst = [0xAAu8; 15];
        assert!(latch.snapshot(&mut dst).is_err());
        assert_eq!(dst, [0xAAu8; 15], "a refused snapshot must not scribble");
    }

    // -- the shared bytes ---------------------------------------------------

    /// The latch word and the dipswitch byte are shared with C++: their
    /// addresses are stable and point at the live cells.
    #[test]
    fn the_shared_bytes_hand_out_stable_addresses() {
        let mut latch = AddrLatch::new(spec(60)).unwrap();
        let latche_ptr = latch.latche_ptr();
        let dip_ptr = latch.dipswitch_ptr();
        assert!(!latche_ptr.is_null());
        assert!(!dip_ptr.is_null());
        assert_eq!(latch.latche_ptr(), latche_ptr, "the address is stable");
        assert_eq!(latch.dipswitch_ptr(), dip_ptr, "the address is stable");

        // SAFETY: both pointers come from the cartridge's own heap cells and
        // the cartridge is alive for the whole test.
        unsafe {
            std::ptr::write_unaligned(latche_ptr as *mut u16, 0x1234u16);
            *dip_ptr = 2;
        }
        assert_eq!(latch.latche(), 0x1234);
        assert_eq!(latch.dipswitch(), Some(2));
    }

    /// A board without a dipswitch reports a null address, so C++ does not
    /// register a DIPSW chunk for it.
    #[test]
    fn a_board_without_a_dipswitch_reports_null() {
        let mut latch = AddrLatch::new(spec(58)).unwrap();
        assert!(latch.dipswitch_ptr().is_null());
        assert_eq!(latch.dipswitch(), None);
    }
}

