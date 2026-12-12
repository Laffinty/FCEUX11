//! The datalatch family as one shared core plus one profile table.
//!
//! This mirrors the legacy C++ in `src/boards/datalatch.cpp` op for op:
//! the per-board `*Sync` functions plus the shared `Latch_Init` / `LatchPower` /
//! `LatchWrite` / `StateRestore` machinery. P3 moved the family from "one module
//! per board" to a single [`profiles`] table: the sync bodies are still one
//! function each, but everything around them — write window, init value, WRAM
//! default, state body shape — is data, and with 30 boards that data belongs in
//! one place instead of scattered across 30 files.
//!
//! # Why one core
//!
//! The boards share **exactly** the parts legacy shares (`Latch_Init`,
//! `LatchPower`, `LatchWrite`, one `latche` byte), and differ only in what their
//! `sync` does plus those few constants. So the core owns the shared parts and
//! [`profiles::PROFILES`] owns the differences.
//!
//! * The core keeps **no global state**: every [`Latch`] owns its own latch
//!   byte, its own WRAM and its own bus-conflict flag. Two boards can never
//!   see each other's state, which is exactly the coupling the legacy
//!   file-scope statics had.
//!
//! # Parity notes (read before changing anything)
//!
//! * **The WRAM is allocated here, but its contents are not.** C++ allocates
//!   through `FCEU_gmalloc`, which runs `FCEU_MemoryRand(ptr, size,
//!   default_zero=true)`: all-zero for `RAMInitOption` 0 and 2, all-`0xFF`
//!   for 1, xoroshiro128+ for 3. A zero-filled Rust buffer would only match
//!   under options 0/2, so the fill pattern stays in C++ and this module only
//!   owns the allocation.
//! * **The iNES 2.0 rule is a header rule, not a board rule.** Legacy
//!   `Latch_Init` forces WRAM on for *any* NES 2.0 cart whose header declares
//!   PRG-(NV)RAM, whatever the board's own default is (`Latch_Init:78-80`).
//!   That is why UNROM — whose own default is "no WRAM" — ends up with 8 KiB
//!   of WRAM on a NES 2.0 header that declares RAM.
//! * **The "WRAM" state tag is asymmetric, and the asymmetry is C++-side
//!   work.** Legacy registers the WRAM as an ex-state
//!   (`AddExState(WRAM, ..., "WRAM")`) only on the **non**-iNES-2 branch
//!   (`Latch_Init:116-126`); the iNES 2.0 branch has no such tag
//!   (`Latch_Init:83-115`). `AddExState` / `addSaveGameBuf` are **engine APIs
//!   that only C++ can call** (there is no `AddExState` op kind), so **Rust
//!   does not implement this split** — Rust only decides
//!   [`Latch::has_wram`]. The C++ init trampoline must reproduce the split
//!   exactly, or the savestate layout changes and old savestates stop
//!   loading.
//! * **The two battery branches key on different fields.** Legacy's
//!   non-iNES-2 branch registers the battery buffer when `info->battery` is
//!   set (`Latch_Init:122-124`), while the iNES 2.0 branch registers it when
//!   `info->battery_wram_size` is set (`Latch_Init:111-114`). The header
//!   battery bit and the header PRG-NVRAM size are **different things**, so
//!   the iNES 2.0 trampoline must not use [`LatchSpec::battery`] for that
//!   decision.
//! * **Bus conflict needs the bus.** Legacy `LatchWrite` computes
//!   `latche = V & CartBR(A)` — it reads the bus *before* re-mapping. Rust
//!   never touches the bus, so C++ reads `CartBR(A)` and hands the value in;
//!   the masking itself happens here, so the arithmetic exists once.
//! * **The latch byte is shared with C++.** Legacy registers `&latche` as the
//!   one-byte ex-state `"LATC"`, so the savestate loader writes the restored
//!   value straight into the live byte. Rust therefore keeps the byte in its
//!   own heap cell and hands C++ a stable pointer to it; see
//!   [`Latch::latche_ptr`].

use crate::plan::{OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};

pub mod profiles;

pub use profiles::{LatchProfile, MirrorByte, StateShape, MIRROR_MODE_0};

/// WRAM size the latch boards allocate when they have WRAM at all.
pub const WRAM_SIZE: usize = 8192;
/// The PRG chip index the WRAM is mapped through (`setprg8r(0x10, ...)`).
pub const WRAM_CHIP: u8 = 0x10;
/// Length of the 17-byte latch state body (mappers 38 and 93 use 16 — see
/// [`StateShape`]).
pub const STATE_LEN: usize = 17;

/// Which board a [`Latch`] is: a handle to one row of [`profiles::PROFILES`].
#[derive(Copy, Clone, Debug)]
pub struct Board(&'static LatchProfile);

impl PartialEq for Board {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}
impl Eq for Board {}

impl Board {
    /// The board code used in [`LatchSpec::board`].
    pub const fn code(self) -> u32 {
        self.0.code
    }

    /// Resolve a board code.
    pub fn from_code(code: u32) -> Option<Self> {
        profiles::profile_for(code).map(Board)
    }

    /// The mapper number the state body carries in its first byte.
    pub const fn mapper_number(self) -> u32 {
        self.0.mapper_number
    }

    /// The row behind this handle.
    pub const fn profile(self) -> &'static LatchProfile {
        self.0
    }
}

/// Everything the state machine needs to know about the cartridge.
///
/// This is the family's own view of the cartridge. The struct that crosses the
/// C ABI is [`crate::core::MapperSpec`]; [`crate::core::MapperSpec::latch`]
/// projects it onto this one, so nothing here is ABI any more and the layout
/// is Rust's own.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LatchSpec {
    /// Which board: an iNES mapper number, or 300/301 for the two UNIF-only
    /// boards (see [`Board::from_code`]).
    pub board: u32,
    /// `CartInfo::mirror` verbatim — the header's mirroring value.
    ///
    /// ⚠️ **This is NOT `Cart::mirror_raw()`**, which is what the legacy state
    /// body read.  The two differ on the iNES path: `Cart::set_mirror()` is
    /// only ever called from `src/unif.cpp`, so for an iNES cartridge
    /// `mirror_raw()` stays at its default 0 while this field carries the
    /// header value.  Harmless today — every board's state mirror byte is
    /// pinned (see [`MirrorByte`]) — but if that ever changes the two sources
    /// would produce different bytes.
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

/// Why a latch entry point refused.
///
/// P1 gave every family one error type ([`crate::core::MapperError`]); the
/// name is kept as an alias so the module's own code and tests read the same
/// as before.
pub type LatchError = crate::core::MapperError;

/// A latch cartridge: one board's profile plus the state it owns.
pub struct Latch {
    board: Board,
    spec: LatchSpec,
    /// The live latch byte. In its own heap cell so C++ can hold a stable
    /// pointer to it for the `"LATC"` ex-state.
    latche: Box<u8>,
    latche_init: u8,
    bus_conflict: bool,
    wram: Option<Box<[u8; WRAM_SIZE]>>,
}

impl Latch {
    /// Create the cartridge.
    ///
    /// Reproduces legacy `Latch_Init`'s decisions: the board's own WRAM
    /// default, the NES 2.0 forcing rule, and the bus-conflict flag.
    pub fn new(spec: LatchSpec) -> Result<Self, LatchError> {
        let board = Board::from_code(spec.board).ok_or(LatchError::BadSpec)?;
        Ok(Self::with_profile(board, spec))
    }

    /// Build the cartridge around a profile row.
    ///
    /// Split out of [`Latch::new`] so a test can drive the core with a profile
    /// the table does not ship — that is what proves the core really reads the
    /// profile instead of a constant it happens to share with every real board.
    pub fn with_profile(board: Board, spec: LatchSpec) -> Self {
        let profile = board.profile();

        // Latch_Init:78-80 — a NES 2.0 cart whose header declares PRG-(NV)RAM
        // gets WRAM whatever the board's own default says.
        let mut wram_enabled = profile.default_wram;
        if spec.ines2 != 0 && (spec.bat_wram_hdr + spec.wram_size_hdr) > 0 {
            wram_enabled = true;
        }

        // UNROM and CNROM are the two boards whose legacy Init passes
        // `busc = info->ines2 && info->submapper == 2`; every other board
        // passes 0.
        let bus_conflict =
            profile.bus_conflict_capable && spec.ines2 != 0 && spec.submapper == 2;

        let wram = if wram_enabled {
            Some(Box::new([0u8; WRAM_SIZE]))
        } else {
            None
        };

        Self {
            board,
            spec,
            latche: Box::new(0),
            latche_init: profile.latch_init,
            bus_conflict,
            wram,
        }
    }

    pub fn spec(&self) -> &LatchSpec {
        &self.spec
    }

    /// The board handle.
    pub fn board(&self) -> Board {
        self.board
    }

    /// The state body's length, which is a property of the board.
    pub fn state_len(&self) -> usize {
        self.board.profile().state.len()
    }

    /// Whether the cart ends up with a WRAM window.
    pub fn has_wram(&self) -> bool {
        self.wram.is_some()
    }

    /// Whether the bus-conflict behaviour is active.
    pub fn bus_conflict(&self) -> bool {
        self.bus_conflict
    }

    /// Whether the cart is battery-backed (header byte 6 bit 1).
    pub fn has_battery(&self) -> bool {
        self.spec.battery != 0
    }

    /// The live latch byte.
    pub fn latche(&self) -> u8 {
        *self.latche
    }

    /// Stable address of the live latch byte.
    ///
    /// C++ registers this as the one-byte ex-state `"LATC"`, exactly like
    /// legacy registers `&latche`. The address is stable for the life of the
    /// context.
    pub fn latche_ptr(&mut self) -> *mut u8 {
        self.latche.as_mut()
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

    /// Read-only view of the WRAM, for tests and diagnostics.
    pub fn wram(&self) -> Option<&[u8; WRAM_SIZE]> {
        self.wram.as_deref()
    }

    /// The init-phase bus effects of legacy `Latch_Init`.
    ///
    /// Only the **NES 2.0** branch of `Latch_Init` touches the bus at init
    /// time (`Latch_Init:108-110`): it installs the `$6000-$7FFF` read and
    /// write windows and maps the WRAM chip at `$6000`. The non-NES-2.0 branch
    /// has no init-phase bus effect at all.
    ///
    /// `SetupCartPRGMapping(0x10, WRAM, ...)` is *not* here: that is engine
    /// registration, not a bus effect, and C++ does it in the init trampoline.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), LatchError> {
        plan.clear();
        if self.spec.ines2 == 0 || !self.has_wram() {
            return Ok(());
        }
        let ops = [
            PlanOp::new(OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF),
            PlanOp::new(OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF),
            PlanOp::new(OpKind::SetPrg8r, WRAM_CHIP, 0x6000, 0),
        ];
        for op in ops {
            plan.push(op)?;
        }
        Ok(())
    }

    /// Produce the power-on mapping plan.
    ///
    /// Mirrors legacy `LatchPower` (`datalatch.cpp:46-57`) in order:
    /// reset the latch byte, apply the board's mapping, install the read and
    /// write windows, register the cheat RAM, and finally install the latch
    /// write window.
    pub fn power(&mut self, plan: &mut Plan) -> Result<(), LatchError> {
        plan.clear();
        *self.latche = self.latche_init;
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;

        if self.has_wram() {
            plan.push(PlanOp::new(
                OpKind::InstallRead,
                HANDLER_CART_BR,
                0x6000,
                0xFFFF,
            ))?;
            plan.push(PlanOp::new(
                OpKind::InstallWrite,
                HANDLER_CART_BW,
                0x6000,
                0x7FFF,
            ))?;
            plan.push(PlanOp::new(
                OpKind::CheatRam,
                0,
                (WRAM_SIZE as u32) >> 10,
                0x6000,
            ))?;
        } else {
            plan.push(PlanOp::new(
                OpKind::InstallRead,
                HANDLER_CART_BR,
                0x8000,
                0xFFFF,
            ))?;
        }

        // The latch write window comes from the board profile (legacy
        // `Latch_Init`'s `adr0` / `adr1`). Installed last, so it wins where it
        // overlaps the `CartBW` window above — that ordering is legacy's.
        let (adr0, adr1) = profile.write_window;
        plan.push(PlanOp::new(
            OpKind::InstallWrite,
            crate::plan::HANDLER_LATCH_WRITE,
            adr0,
            adr1,
        ))?;
        Ok(())
    }

    /// Handle a CPU write to the latch window.
    ///
    /// Legacy `LatchWrite` (`datalatch.cpp:37-44`):
    /// `latche = bus_conflict ? (V & CartBR(A)) : V;` then re-map.
    ///
    /// `bus_value` is the byte the CPU would read at `addr` **before** the
    /// re-mapping; C++ reads it with `CartBR(addr)` and hands it in, because
    /// Rust never touches the bus.
    pub fn write(
        &mut self,
        _addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), LatchError> {
        plan.clear();
        *self.latche = if self.bus_conflict {
            val & bus_value
        } else {
            val
        };
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;
        Ok(())
    }

    /// Re-apply the mapping for the *current* latch value.
    ///
    /// Legacy `StateRestore` (`datalatch.cpp:64-66`) calls `WSync()` and
    /// nothing else — it does **not** reset the latch byte. A savestate load
    /// restores the byte through the `"LATC"` ex-state and then calls this,
    /// so the mapping follows the restored value.
    pub fn resync(&self, plan: &mut Plan) -> Result<(), LatchError> {
        plan.clear();
        let profile = self.board.profile();
        (profile.sync)(&self.spec, self.latche(), plan)?;
        Ok(())
    }

    /// Write the mapper-state body, returning its length.
    ///
    /// Two shapes exist (see [`StateShape`]): the 17-byte latch body with the
    /// live latch byte at offset 8, and the 16-byte `MapperStrategyA` default
    /// that mappers 38 and 93 have always had.
    pub fn snapshot(&self, dst: &mut [u8]) -> Result<usize, LatchError> {
        let profile = self.board.profile();
        let len = profile.state.len();
        if dst.len() < len {
            return Err(LatchError::BadState);
        }
        match profile.state {
            StateShape::StrategyA16 => {
                // Four LE u32s: mapper, then three zeros (mirror_raw,
                // wram_size, battery_wram_size are zero on every path these
                // two boards reach — see the profile docs).
                Ok(crate::state::encode_snapshot(
                    profile.mapper_number,
                    0,
                    0,
                    0,
                    dst,
                ))
            }
            StateShape::Latche17 {
                mirror,
                wram_from_header,
            } => {
                let mirror_byte = match mirror {
                    MirrorByte::Zero => 0x00,
                    MirrorByte::Ones => 0xFF,
                };
                let (wram_byte, bat_byte) = if wram_from_header {
                    (
                        (self.spec.wram_size_hdr & 0xFF) as u8,
                        (self.spec.bat_wram_hdr & 0xFF) as u8,
                    )
                } else {
                    (0, 0)
                };
                dst[0] = profile.mapper_number as u8;
                dst[1] = mirror_byte;
                dst[2] = wram_byte;
                dst[3] = bat_byte;
                dst[4..8].fill(0);
                dst[8] = self.latche();
                dst[9..len].fill(0);
                Ok(len)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(board: u32) -> LatchSpec {
        LatchSpec {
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

    fn op_kinds(plan: &Plan) -> Vec<u8> {
        plan.as_slice().iter().map(|o| o.kind).collect()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    const ALL_CODES: [u32; 30] = [
        2, 3, 7, 13, // pre-P3
        8, 11, 29, 38, 66, 70, 78, 86, 87, 89, 93, 94, 97, 101, 107, 113, 140, 144,
        152, 180, 184, 203, 240, 241, // P3 A + B
        300, 301, // P3 C (UNIF-only)
    ];

    // -- board resolution ---------------------------------------------------

    #[test]
    fn board_codes_round_trip() {
        for code in ALL_CODES {
            let b = Board::from_code(code).expect("known code");
            assert_eq!(b.code(), code);
        }
        assert_eq!(Board::from_code(0), None);
        assert_eq!(Board::from_code(4), None);
        assert_eq!(Board::from_code(255), None);
        assert_eq!(Board::from_code(302), None);
    }

    #[test]
    fn new_rejects_an_unknown_board() {
        assert!(Latch::new(spec(99)).is_err());
    }

    /// Every board's window and init value, straight from the legacy calls.
    #[test]
    fn every_board_reports_the_legacy_window_and_init() {
        let expected: [(u32, (u32, u32), u8); 30] = [
            (2, (0x8000, 0xFFFF), 0),
            (3, (0x8000, 0xFFFF), 0),
            (7, (0x8000, 0xFFFF), 0),
            (13, (0x8000, 0xFFFF), 0),
            (8, (0x8000, 0xFFFF), 0),
            (11, (0x8000, 0xFFFF), 0),
            (29, (0x8000, 0xFFFF), 0),
            (38, (0x7000, 0x7FFF), 0),
            (66, (0x8000, 0xFFFF), 0),
            (70, (0x8000, 0xFFFF), 0),
            (78, (0x8000, 0xFFFF), 0),
            (86, (0x6000, 0x6FFF), 0xFF),
            (87, (0x6000, 0xFFFF), 0xFF),
            (89, (0x8000, 0xFFFF), 0),
            (93, (0x8000, 0xFFFF), 0),
            (94, (0x8000, 0xFFFF), 0),
            (97, (0x8000, 0xFFFF), 0xFF),
            (101, (0x6000, 0x7FFF), 0xFF),
            (107, (0x8000, 0xFFFF), 0xFF),
            (113, (0x4100, 0x7FFF), 0),
            (140, (0x6000, 0x7FFF), 0),
            (144, (0x8001, 0xFFFF), 0),
            (152, (0x8000, 0xFFFF), 0),
            (180, (0x8000, 0xFFFF), 0),
            (184, (0x6000, 0x7FFF), 0),
            (203, (0x8000, 0xFFFF), 0),
            (240, (0x4020, 0x5FFF), 0),
            (241, (0x8000, 0xFFFF), 0),
            (300, (0x8000, 0xFFFF), 0),
            (301, (0x8000, 0xFFFF), 0),
        ];
        for (code, window, init) in expected {
            let p = Board::from_code(code).unwrap().profile();
            assert_eq!(p.write_window, window, "mapper {code} window");
            assert_eq!(p.latch_init, init, "mapper {code} init");
        }
    }

    // -- the sync bodies ----------------------------------------------------

    /// The full op list each board emits at power for a representative latch
    /// value. This is the per-board lock: a changed op, argument or order
    /// fails here even before a fingerprint runs.
    #[test]
    fn every_board_emits_the_legacy_sync_for_latche_zero() {
        let expected: [(u32, Vec<(u8, u8, u32, u32)>); 30] = [
            // kind, aux, a, b — OpKind numbers from plan.rs
            (2, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, !0), (7, 0, 0, 0)]),
            (3, vec![(7, 0, 0, 0), (4, 0, 0x8000, 0), (2, 0x10, 0x6000, 0)]),
            (7, vec![(4, 0, 0x8000, 0), (8, 0, 2, 0), (7, 0, 0, 0)]),
            (13, vec![(6, 0, 0x0000, 0), (6, 0, 0x1000, 0), (4, 0, 0x8000, 0)]),
            (8, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, 1), (7, 0, 0, 0)]),
            (11, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (
                29,
                vec![
                    (3, 0, 0x8000, 0),
                    (3, 0, 0xC000, !0),
                    (14, 0, 0, 0),
                    (2, 0x10, 0x6000, 0),
                ],
            ),
            (38, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (66, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (70, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, !0), (7, 0, 0, 0)]),
            (
                78,
                vec![
                    (3, 0, 0x8000, 0),
                    (3, 0, 0xC000, !0),
                    (7, 0, 0, 0),
                    (8, 0, 2, 0),
                ],
            ),
            (86, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (87, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (
                89,
                vec![
                    (3, 0, 0x8000, 0),
                    (3, 0, 0xC000, !0),
                    (7, 0, 0, 0),
                    (8, 0, 2, 0),
                ],
            ),
            (93, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, !0), (7, 0, 0, 0)]),
            (94, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, !0), (7, 0, 0, 0)]),
            (
                97,
                vec![
                    (7, 0, 0, 0),
                    (3, 0, 0x8000, !0),
                    (3, 0, 0xC000, 0),
                    (7, 0, 0, 0),
                ],
            ),
            (101, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (107, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (113, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (140, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (144, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (
                152,
                vec![
                    (3, 0, 0x8000, 0),
                    (3, 0, 0xC000, !0),
                    (7, 0, 0, 0),
                    (8, 0, 2, 0),
                ],
            ),
            (180, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, 0), (7, 0, 0, 0)]),
            (184, vec![(6, 0, 0x0000, 0), (6, 0, 0x1000, 0), (4, 0, 0x8000, 0)]),
            (203, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, 0), (7, 0, 0, 0)]),
            (240, vec![(2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0), (7, 0, 0, 0)]),
            (241, vec![(7, 0, 0, 0), (2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0)]),
            (300, vec![(3, 0, 0x8000, 0), (3, 0, 0xC000, 7), (7, 0, 0, 0), (8, 0, 1, 0)]),
            (301, vec![(4, 0, 0x8000, 0), (7, 0, 0, 0), (8, 0, 0, 0)]),
        ];
        for (code, want) in expected {
            let mut latch = Latch::new(spec(code)).unwrap();
            let mut plan = Plan::new();
            // Drive the sync through a write of 0, so the value is the same for
            // every board (five of them power up with latche = 0xFF).
            latch.write(0x8000, 0, 0, &mut plan).unwrap();
            assert_eq!(
                ops(&plan),
                want[..],
                "mapper {code}: sync body mismatch"
            );
        }
    }

    /// Mapper 78's mirror mode branches on the submapper, and the two branches
    /// pass *different* values (raw 0/1 vs `MI_0 + bit`).
    #[test]
    fn mapper_78_mirror_mode_depends_on_the_submapper() {
        // bit 3 of the latch selects horizontal vs vertical within the mode.
        // submapper 3 => raw 0/1; every other submapper => MI_0 + bit (2/3).
        for (submapper, want_clear, want_set) in
            [(0u8, 2u32, 3u32), (1, 2, 3), (2, 2, 3), (3, 0, 1)]
        {
            let mut s = spec(78);
            s.submapper = submapper;
            let mut latch = Latch::new(s).unwrap();

            // latche_init is 0 => bit 3 clear.
            let mut plan = Plan::new();
            latch.power(&mut plan).unwrap();
            let mode = ops(&plan)
                .into_iter()
                .find(|o| o.0 == 8)
                .expect("mapper 78 always emits a mirror op")
                .2;
            assert_eq!(mode, want_clear, "submapper {submapper}, bit clear");

            // Bit 3 set.
            let mut plan = Plan::new();
            latch.write(0x8000, 0x08, 0, &mut plan).unwrap();
            let mode = ops(&plan)
                .into_iter()
                .find(|o| o.0 == 8)
                .expect("mirror op after a write")
                .2;
            assert_eq!(mode, want_set, "submapper {submapper}, bit set");
        }
    }

    #[test]
    fn mapper_97_emits_two_setchr8_and_mirror_only_for_two_top_bits() {
        for (latche, mirrors) in [
            (0x00u8, 0usize),
            (0x40, 1),
            (0x80, 1),
            (0xC0, 0),
        ] {
            let mut latch = Latch::new(spec(97)).unwrap();
            let mut plan = Plan::new();
            latch.write(0x8000, latche, 0, &mut plan).unwrap();
            let o = ops(&plan);
            let chr8 = o.iter().filter(|x| x.0 == 7).count();
            let mirror = o.iter().filter(|x| x.0 == 8).count();
            assert_eq!(chr8, 2, "latche {latche:#04X}: two setchr8 calls");
            assert_eq!(mirror, mirrors, "latche {latche:#04X}: mirror count");
        }
    }

    #[test]
    fn mapper_113_never_emits_a_mirror_op() {
        let mut latch = Latch::new(spec(113)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x5000, 0xFF, 0, &mut plan).unwrap();
        assert!(ops(&plan).iter().all(|o| o.0 != 8));
    }

    // -- WRAM / bus conflict rules -----------------------------------------

    #[test]
    fn a_nes2_header_with_ram_forces_wram_on_a_board_that_defaults_off() {
        let mut s = spec(2); // UNROM defaults to no WRAM
        s.ines2 = 1;
        s.wram_size_hdr = 128;
        assert!(Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn the_nes2_rule_needs_both_the_flag_and_a_declared_size() {
        let mut s = spec(2);
        s.ines2 = 1; // flag but no size
        assert!(!Latch::new(s).unwrap().has_wram());
        let mut s = spec(2);
        s.wram_size_hdr = 128; // size but no flag
        assert!(!Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn a_battery_nvram_header_also_forces_wram() {
        let mut s = spec(8);
        s.ines2 = 1;
        s.bat_wram_hdr = 8192;
        assert!(Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn the_board_defaults_decide_when_the_header_says_nothing() {
        for code in [2u32, 13, 8, 11, 38, 86, 101, 184, 300, 301] {
            assert!(!Latch::new(spec(code)).unwrap().has_wram(), "mapper {code}");
        }
        for code in [3u32, 7, 29, 240, 241] {
            assert!(Latch::new(spec(code)).unwrap().has_wram(), "mapper {code}");
        }
    }

    #[test]
    fn bus_conflict_needs_nes2_submapper_2_and_a_capable_board() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        assert!(Latch::new(s).unwrap().bus_conflict());

        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 1;
        assert!(!Latch::new(s).unwrap().bus_conflict());

        // Every P3 board passes busc = 0, so none of them can take part.
        for code in [8u32, 11, 29, 38, 66, 70, 78, 86, 87, 89, 93, 94, 97, 101, 107,
                     113, 140, 144, 152, 180, 184, 203, 240, 241, 300, 301] {
            let mut s = spec(code);
            s.ines2 = 1;
            s.submapper = 2;
            assert!(!Latch::new(s).unwrap().bus_conflict(), "mapper {code}");
        }
    }

    #[test]
    fn a_conflicting_write_masks_the_value_with_the_bus_byte() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        let mut latch = Latch::new(s).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8000, 0xA5, 0x03, &mut plan).unwrap();
        let mut dst = [0u8; STATE_LEN];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!(dst[8], 0xA5 & 0x03);
    }

    #[test]
    fn a_non_conflicting_write_ignores_the_bus_byte() {
        // A 17-byte board: mappers 38/93 have no latch byte in their body.
        let mut latch = Latch::new(spec(11)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8000, 0xA5, 0x03, &mut plan).unwrap();
        let mut dst = [0u8; STATE_LEN];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!(dst[8], 0xA5);
    }

    // -- power / resync -----------------------------------------------------

    #[test]
    fn power_resets_the_latch_byte_but_resync_does_not() {
        let mut latch = Latch::new(spec(86)).unwrap(); // init 0xFF
        assert_eq!(latch.latche(), 0);
        let mut plan = Plan::new();
        latch.power(&mut plan).unwrap();
        assert_eq!(latch.latche(), 0xFF);
        latch.write(0x6000, 0x12, 0, &mut plan).unwrap();
        assert_eq!(latch.latche(), 0x12);
        latch.resync(&mut plan).unwrap();
        assert_eq!(latch.latche(), 0x12, "resync must not reset the latch");
    }

    #[test]
    fn resync_emits_the_same_ops_as_a_write_with_the_same_latch_value() {
        for code in ALL_CODES {
            let mut latch = Latch::new(spec(code)).unwrap();
            let mut a = Plan::new();
            latch.write(0x8000, 0x5A, 0, &mut a).unwrap();
            let mut b = Plan::new();
            latch.resync(&mut b).unwrap();
            assert_eq!(ops(&a), ops(&b), "mapper {code}");
        }
    }

    #[test]
    fn a_wram_board_gets_the_cheat_ram_op_and_a_non_wram_board_does_not() {
        let mut wram = Latch::new(spec(29)).unwrap();
        let mut plan = Plan::new();
        wram.power(&mut plan).unwrap();
        assert!(ops(&plan).iter().any(|o| o.0 == 13), "29 has WRAM");

        let mut plain = Latch::new(spec(8)).unwrap();
        let mut plan = Plan::new();
        plain.power(&mut plan).unwrap();
        assert!(!ops(&plan).iter().any(|o| o.0 == 13), "8 has no WRAM");
    }

    #[test]
    fn the_latch_window_is_installed_last_and_comes_from_the_profile() {
        for code in ALL_CODES {
            let mut latch = Latch::new(spec(code)).unwrap();
            let mut plan = Plan::new();
            latch.power(&mut plan).unwrap();
            let last = *ops(&plan).last().unwrap();
            let window = Board::from_code(code).unwrap().profile().write_window;
            assert_eq!(last.0, 12, "mapper {code}: last op is an InstallWrite");
            assert_eq!(last.1, 1, "mapper {code}: handler id 1");
            assert_eq!((last.2, last.3), window, "mapper {code}");
        }
    }

    #[test]
    fn the_init_phase_touches_the_bus_only_on_nes2() {
        let mut latch = Latch::new(spec(29)).unwrap();
        let mut plan = Plan::new();
        latch.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0);

        let mut s = spec(29);
        s.ines2 = 1;
        let latch = Latch::new(s).unwrap();
        let mut plan = Plan::new();
        latch.begin(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (11, 0, 0x6000, 0x7FFF),
                (12, 0, 0x6000, 0x7FFF),
                (2, 0x10, 0x6000, 0),
            ]
        );
    }

    // -- the state body -----------------------------------------------------

    #[test]
    fn the_state_body_is_seventeen_bytes_except_for_38_and_93() {
        for code in ALL_CODES {
            let latch = Latch::new(spec(code)).unwrap();
            let mut dst = [0u8; 17];
            let n = latch.snapshot(&mut dst).unwrap();
            if code == 38 || code == 93 {
                assert_eq!(n, 16, "mapper {code}");
            } else {
                assert_eq!(n, 17, "mapper {code}");
            }
        }
    }

    #[test]
    fn the_sixteen_byte_body_is_the_mapper_strategy_a_default() {
        for (code, want_first) in [(38u32, 38u32), (93, 93)] {
            let latch = Latch::new(spec(code)).unwrap();
            let mut dst = [0xAAu8; 16];
            let n = latch.snapshot(&mut dst).unwrap();
            assert_eq!(n, 16);
            assert_eq!(&dst[0..4], &want_first.to_le_bytes());
            assert_eq!(&dst[4..16], &[0u8; 12]);
        }
    }

    #[test]
    fn the_seventeen_byte_body_carries_mapper_mirror_and_latch() {
        // ANROM pins 0xFF; everything else 0x00.
        let mut latch = Latch::new(spec(7)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x8000, 0x33, 0, &mut plan).unwrap();
        let mut dst = [0u8; 17];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!(dst[0], 7);
        assert_eq!(dst[1], 0xFF);
        assert_eq!(&dst[4..8], &[0; 4]);
        assert_eq!(dst[8], 0x33);
        assert_eq!(&dst[9..17], &[0; 8]);

        let mut latch = Latch::new(spec(140)).unwrap();
        let mut plan = Plan::new();
        latch.write(0x6000, 0x44, 0, &mut plan).unwrap();
        let mut dst = [0u8; 17];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!(dst[0], 140);
        assert_eq!(dst[1], 0x00);
        assert_eq!(dst[8], 0x44);
    }

    #[test]
    fn only_unrom_reports_the_header_wram_sizes() {
        let mut s = spec(2);
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let latch = Latch::new(s).unwrap();
        let mut dst = [0u8; 17];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!((dst[2], dst[3]), (0x80, 0x00));

        // CNROM sees the same header values but pins both bytes to zero.
        let mut s = spec(3);
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let latch = Latch::new(s).unwrap();
        let mut dst = [0u8; 17];
        latch.snapshot(&mut dst).unwrap();
        assert_eq!((dst[2], dst[3]), (0, 0));
    }

    #[test]
    fn a_short_destination_is_refused_rather_than_truncated() {
        let latch = Latch::new(spec(11)).unwrap();
        let mut dst = [0xAAu8; 16];
        assert!(latch.snapshot(&mut dst).is_err());
        assert_eq!(dst, [0xAAu8; 16]);
    }

    #[test]
    fn the_state_body_carries_the_board_mapper_number() {
        for code in ALL_CODES {
            let latch = Latch::new(spec(code)).unwrap();
            let mut dst = [0u8; 17];
            latch.snapshot(&mut dst).unwrap();
            assert_eq!(dst[0], (code & 0xFF) as u8, "mapper {code}");
        }
    }

    // -- capacity -----------------------------------------------------------

    #[test]
    fn every_board_fits_the_plan_in_every_configuration() {
        for code in ALL_CODES {
            for ines2 in [0u8, 1] {
                for ram in [0i32, 128] {
                    let mut s = spec(code);
                    s.ines2 = ines2;
                    s.wram_size_hdr = ram;
                    let mut latch = Latch::new(s).unwrap();

                    let mut plan = Plan::new();
                    latch.power(&mut plan).expect("power fits");
                    assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);

                    let mut plan = Plan::new();
                    latch.begin(&mut plan).expect("begin fits");

                    let mut plan = Plan::new();
                    latch
                        .write(0x8000, 0xA5, 0, &mut plan)
                        .expect("write fits");
                }
            }
        }
    }

    // -- the core really reads the profile ---------------------------------

    /// A profile the table does not ship: window `$6000-$7FFF` and init `0xFF`.
    /// If `power()` ever went back to a constant, this goes red.
    static TEST_WINDOWED: LatchProfile = LatchProfile {
        code: 999,
        mapper_number: 240,
        write_window: (0x6000, 0x7FFF),
        latch_init: 0xFF,
        default_wram: false,
        bus_conflict_capable: false,
        state: StateShape::Latche17 {
            mirror: MirrorByte::Zero,
            wram_from_header: false,
        },
        sync: |_spec, _latche, plan| {
            plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
            Ok(())
        },
    };

    #[test]
    fn the_core_honours_the_board_write_window_and_init_value() {
        let latch = Latch::with_profile(Board(&TEST_WINDOWED), spec(999));
        let mut latch = latch;
        let mut plan = Plan::new();
        latch.power(&mut plan).expect("power must succeed");

        assert_eq!(latch.latche(), 0xFF);

        let last = *ops(&plan).last().unwrap();
        assert_eq!(last.0, 12);
        assert_eq!(last.1, crate::plan::HANDLER_LATCH_WRITE);
        assert_eq!((last.2, last.3), (0x6000, 0x7FFF));
    }

    #[test]
    fn a_write_after_power_keeps_the_boards_init_value_out_of_the_mapping() {
        let mut latch = Latch::with_profile(Board(&TEST_WINDOWED), spec(999));
        let mut plan = Plan::new();
        latch.power(&mut plan).expect("power must succeed");
        latch.write(0x6000, 0x12, 0x00, &mut plan).expect("write");
        assert_eq!(latch.latche(), 0x12);
        // No write window op is re-emitted: the mapping ops only.
        assert_eq!(op_kinds(&plan), vec![OpKind::SetPrg32 as u8]);
    }

    // -- ownership ----------------------------------------------------------

    #[test]
    fn the_latch_byte_pointer_is_stable() {
        let mut latch = Latch::new(spec(11)).unwrap();
        let a = latch.latche_ptr();
        let mut plan = Plan::new();
        latch.power(&mut plan).unwrap();
        let b = latch.latche_ptr();
        assert_eq!(a, b);
    }

    #[test]
    fn a_write_through_the_raw_pointer_is_visible_to_the_api() {
        let mut latch = Latch::new(spec(11)).unwrap();
        let p = latch.latche_ptr();
        // Simulate the savestate loader restoring the "LATC" ex-state.
        unsafe { *p = 0x21 };
        assert_eq!(latch.latche(), 0x21);
        let mut plan = Plan::new();
        latch.resync(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(4, 0, 0x8000, 1), (7, 0, 0, 2)],
            "the restored value drives the mapping"
        );
    }

    #[test]
    fn the_wram_pointer_is_null_when_there_is_no_wram() {
        let mut latch = Latch::new(spec(8)).unwrap();
        assert!(latch.wram_ptr().is_null());
        assert_eq!(latch.wram_len(), 0);

        let mut latch = Latch::new(spec(240)).unwrap();
        assert!(!latch.wram_ptr().is_null());
        assert_eq!(latch.wram_len(), WRAM_SIZE as u32);
    }

    // ---------------------------------------------------------------------
    // P3 mapping lock (2026-12-13)
    // ---------------------------------------------------------------------
    //
    // Why this exists. The C++ fingerprint's PRG dimension was blind: the
    // `dup_program` ROM builder filled every 16 KiB bank with the same bytes,
    // so a wrong `setprg16` / `setprg32` bank could not turn it red. Proved
    // on 2026-12-13 — mapper 86's `latch_init` 0xFF -> 0x00, which moves the
    // power-time PRG bank, left all 615 fingerprint assertions green.
    //
    // The fingerprint now fills each bank differently, but its expected
    // values had to be re-captured, and there is no legacy binary left to
    // capture from, so that capture is this implementation describing itself:
    // it guards against **future drift**, it does not prove the migration.
    //
    // This table is the other half, and it is the one that proves the
    // migration: every P3 board's mapping decisions, transcribed by hand from
    // the legacy `*Sync` bodies in `src/boards/datalatch.cpp` as of `0908283`
    // (the commit before P3 (1)). Read a row against that file line by line.
    // It is a transcription, not a recording, and it is deliberately written
    // out in full rather than derived from the profile table.
    //
    // Op encoding, as (kind, aux, a, b):
    //    2  setprg8r(aux = chip, a = addr, b = bank)
    //    3  setprg16(a, b)        4  setprg32(a, b)
    //    6  setchr4(a, b)         7  setchr8(a = 0, b = bank)
    //    8  setmirror(a = mode)  14  setchr8r(aux = chip, b = bank)
    //   11  install_read(aux, a..b)   12  install_write(handler, a..b)
    //   13  cheat_ram(a = KiB, b = 0x6000)
    type Op = (u8, u8, u32, u32);

    const LAST: u32 = !0u32; // legacy `~0`: the engine masks it against PRG size

    #[test]
    fn the_p3_boards_map_exactly_as_the_legacy_sync_bodies_do() {
        // (board, latch write window, wram, plan at power (latche = init),
        //  plan after one write of 0xA5)
        let table: [(u32, (u32, u32), bool, &[Op], &[Op]); 26] = [
            // M8Sync: setprg16(0x8000, latche >> 3); setprg16(0xc000, 1); setchr8(latche & 3)
            (8, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, 1), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 20), (3, 0, 0xC000, 1), (7, 0, 0, 1)]),
            // M11Sync: setprg32(0x8000, latche & 0xF); setchr8(latche >> 4)
            (11, (0x8000, 0xFFFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 5), (7, 0, 0, 10)]),
            // M29Sync: setprg16(0x8000, (latche & 0x1C) >> 2); setprg16(0xc000, ~0);
            //          setchr8r(0, latche & 3); setprg8r(0x10, 0x6000, 0)
            (29, (0x8000, 0xFFFF), true,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (14, 0, 0, 0), (2, 0x10, 0x6000, 0)],
             &[(3, 0, 0x8000, 1), (3, 0, 0xC000, LAST), (14, 0, 0, 1), (2, 0x10, 0x6000, 0)]),
            // M38Sync: setprg32(0x8000, latche & 3); setchr8(latche >> 2)
            (38, (0x7000, 0x7FFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 1), (7, 0, 0, 41)]),
            // MHROMSync: setprg32(0x8000, latche >> 4); setchr8(latche & 0xF)
            (66, (0x8000, 0xFFFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 10), (7, 0, 0, 5)]),
            // M70Sync: setprg16(0x8000, latche >> 4); setprg16(0xc000, ~0); setchr8(latche & 0xf)
            (70, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 10), (3, 0, 0xC000, LAST), (7, 0, 0, 5)]),
            // M78Sync (submapper 0 => MI_0 + bit):
            //   setprg16(0x8000, latche & 7); setprg16(0xc000, ~0);
            //   setchr8(latche >> 4); setmirror(MI_0 + ((latche >> 3) & 1))
            (78, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0), (8, 0, 2, 0)],
             &[(3, 0, 0x8000, 5), (3, 0, 0xC000, LAST), (7, 0, 0, 10), (8, 0, 2, 0)]),
            // M86Sync: setprg32(0x8000, (latche >> 4) & 3);
            //          setchr8((latche & 3) | ((latche >> 4) & 4))     [init = ~0]
            (86, (0x6000, 0x6FFF), false,
             &[(4, 0, 0x8000, 3), (7, 0, 0, 7)],
             &[(4, 0, 0x8000, 2), (7, 0, 0, 1)]),
            // M87Sync: setprg32(0x8000, 0); setchr8(((latche >> 1) & 1) | ((latche << 1) & 2))
            (87, (0x6000, 0xFFFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 3)],
             &[(4, 0, 0x8000, 0), (7, 0, 0, 2)]),
            // M89Sync: setprg16(0x8000, (latche >> 4) & 7); setprg16(0xc000, ~0);
            //          setchr8((latche & 7) | ((latche >> 4) & 8));
            //          setmirror(MI_0 + ((latche >> 3) & 1))
            (89, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0), (8, 0, 2, 0)],
             &[(3, 0, 0x8000, 2), (3, 0, 0xC000, LAST), (7, 0, 0, 13), (8, 0, 2, 0)]),
            // SSUNROMSync: setprg16(0x8000, latche >> 4); setprg16(0xc000, ~0); setchr8(0)
            (93, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 10), (3, 0, 0xC000, LAST), (7, 0, 0, 0)]),
            // M94Sync: setprg16(0x8000, latche >> 2); setprg16(0xc000, ~0); setchr8(0)
            (94, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 41), (3, 0, 0xC000, LAST), (7, 0, 0, 0)]),
            // M97Sync: setchr8(0); setprg16(0x8000, ~0); setprg16(0xc000, latche & 15);
            //          switch (latche >> 6) { 0: none, 1: MI_H, 2: MI_V, 3: none }
            //          setchr8(((latche >> 1) & 1) | ((latche << 1) & 2))
            //   init ~0 => latche >> 6 == 3, i.e. no mirror op at all
            (97, (0x8000, 0xFFFF), false,
             &[(7, 0, 0, 0), (3, 0, 0x8000, LAST), (3, 0, 0xC000, 15), (7, 0, 0, 3)],
             &[(7, 0, 0, 0), (3, 0, 0x8000, LAST), (3, 0, 0xC000, 5), (8, 0, 1, 0), (7, 0, 0, 2)]),
            // M101Sync: setprg32(0x8000, 0); setchr8(latche)          [init = ~0]
            (101, (0x6000, 0x7FFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0xFF)],
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0xA5)]),
            // M107Sync: setprg32(0x8000, (latche >> 1) & 3); setchr8(latche & 7)   [init = ~0]
            (107, (0x8000, 0xFFFF), false,
             &[(4, 0, 0x8000, 3), (7, 0, 0, 7)],
             &[(4, 0, 0x8000, 2), (7, 0, 0, 5)]),
            // M113Sync: setprg32(0x8000, (latche >> 3) & 7);
            //           setchr8(((latche >> 3) & 8) | (latche & 7));   (setmirror commented out)
            (113, (0x4100, 0x7FFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 4), (7, 0, 0, 5)]),
            // Mapper140 = MHROMSync with window 0x6000-0x7FFF
            (140, (0x6000, 0x7FFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 10), (7, 0, 0, 5)]),
            // Mapper144 = M11Sync with window 0x8001-0xFFFF
            (144, (0x8001, 0xFFFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(4, 0, 0x8000, 5), (7, 0, 0, 10)]),
            // M152Sync: setprg16(0x8000, (latche >> 4) & 7); setprg16(0xc000, ~0);
            //           setchr8(latche & 0xf); setmirror(MI_0 + ((latche >> 7) & 1))
            (152, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, LAST), (7, 0, 0, 0), (8, 0, 2, 0)],
             &[(3, 0, 0x8000, 2), (3, 0, 0xC000, LAST), (7, 0, 0, 5), (8, 0, 3, 0)]),
            // M180Sync: setprg16(0x8000, 0); setprg16(0xc000, latche); setchr8(0)
            //           (the latch byte is used unmasked, as legacy does)
            (180, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, 0), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, 0xA5), (7, 0, 0, 0)]),
            // M184Sync: setchr4(0x0000, latche); setchr4(0x1000, latche >> 4); setprg32(0x8000, 0)
            (184, (0x6000, 0x7FFF), false,
             &[(6, 0, 0x0000, 0), (6, 0, 0x1000, 0), (4, 0, 0x8000, 0)],
             &[(6, 0, 0x0000, 0xA5), (6, 0, 0x1000, 10), (4, 0, 0x8000, 0)]),
            // M203Sync: setprg16(0x8000, (latche >> 2) & 3); setprg16(0xC000, (latche >> 2) & 3);
            //           setchr8(latche & 3)  -- both PRG windows follow the same bank
            (203, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, 0), (7, 0, 0, 0)],
             &[(3, 0, 0x8000, 1), (3, 0, 0xC000, 1), (7, 0, 0, 1)]),
            // M240Sync: setprg8r(0x10, 0x6000, 0); setprg32(0x8000, latche >> 4);
            //           setchr8(latche & 0xF)
            (240, (0x4020, 0x5FFF), true,
             &[(2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0), (7, 0, 0, 0)],
             &[(2, 0x10, 0x6000, 0), (4, 0, 0x8000, 10), (7, 0, 0, 5)]),
            // M241Sync: setchr8(0); setprg8r(0x10, 0x6000, 0);
            //           latche & 0x80 ? setprg32(0x8000, latche | 8) : setprg32(0x8000, latche)
            (241, (0x8000, 0xFFFF), true,
             &[(7, 0, 0, 0), (2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0)],
             &[(7, 0, 0, 0), (2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0xAD)]),
            // BMCA65ASSync, 0xA5 has bit 6 clear (0xA5 = 1010_0101) so it takes
            // the two 16 KiB windows:
            //   setprg16(0x8000, ((latche & 0x30) >> 1) | (latche & 7));
            //   setprg16(0xC000, ((latche & 0x30) >> 1) | 7); setchr8(0);
            //   latche & 0x80 ? setmirror(MI_0 + ((latche >> 5) & 1))
            //                 : setmirror(((latche >> 3) & 1) ^ 1)
            (300, (0x8000, 0xFFFF), false,
             &[(3, 0, 0x8000, 0), (3, 0, 0xC000, 7), (7, 0, 0, 0), (8, 0, 1, 0)],
             &[(3, 0, 0x8000, 21), (3, 0, 0xC000, 23), (7, 0, 0, 0), (8, 0, 3, 0)]),
            // BMC11160Sync: bank = (latche >> 4) & 7; setprg32(0x8000, bank);
            //               setchr8((bank << 2) | (latche & 3)); setmirror((latche >> 7) & 1)
            (301, (0x8000, 0xFFFF), false,
             &[(4, 0, 0x8000, 0), (7, 0, 0, 0), (8, 0, 0, 0)],
             &[(4, 0, 0x8000, 2), (7, 0, 0, 9), (8, 0, 1, 0)]),
        ];

        for (code, (adr0, adr1), wram, at_power, after_write) in table {
            let mut latch = Latch::new(spec(code)).expect("known board");
            assert_eq!(latch.has_wram(), wram, "board {code}: wram window");

            // LatchPower: sync first, then the read/write windows, then the
            // latch write window (datalatch.cpp:47-58).
            let mut expected: Vec<Op> = at_power.to_vec();
            if wram {
                expected.extend_from_slice(&[
                    (11, 0, 0x6000, 0xFFFF),
                    (12, 0, 0x6000, 0x7FFF),
                    (13, 0, 8, 0x6000),
                ]);
            } else {
                expected.push((11, 0, 0x8000, 0xFFFF));
            }
            expected.push((12, 1, adr0, adr1));

            let mut plan = Plan::new();
            latch.power(&mut plan).unwrap();
            assert_eq!(ops(&plan), expected, "board {code}: power plan");

            let mut plan = Plan::new();
            latch.write(0x0000, 0xA5, 0, &mut plan).unwrap();
            assert_eq!(
                ops(&plan),
                after_write.to_vec(),
                "board {code}: plan after writing 0xA5"
            );
        }
    }

    /// The four boards whose `*Sync` has a real branch, at the branch the
    /// 0xA5 row above does not reach. Same legacy source as the table.
    #[test]
    fn the_conditional_sync_branches_follow_legacy() {
        // M78Sync: `submapper == 3` passes the raw bit, everything else adds MI_0.
        for (submapper, mode) in [(0u8, 3u32), (3, 1)] {
            let mut sp = spec(78);
            sp.submapper = submapper;
            let mut latch = Latch::new(sp).expect("board 78");
            let mut plan = Plan::new();
            latch.write(0x0000, 0x08, 0, &mut plan).unwrap();
            assert_eq!(
                ops(&plan),
                vec![
                    (3, 0, 0x8000, 0),
                    (3, 0, 0xC000, LAST),
                    (7, 0, 0, 0),
                    (8, 0, mode, 0)
                ],
                "board 78, submapper {submapper}"
            );
        }

        // M97Sync: `latche >> 6 == 1` is MI_H (mode 0), 2 is MI_V, 3 emits nothing.
        let mut latch = Latch::new(spec(97)).expect("board 97");
        let mut plan = Plan::new();
        latch.write(0x0000, 0x45, 0, &mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![
                (7, 0, 0, 0),
                (3, 0, 0x8000, LAST),
                (3, 0, 0xC000, 5),
                (8, 0, 0, 0),
                (7, 0, 0, 2)
            ],
            "board 97: latche >> 6 == 1 is MI_H"
        );

        // M241Sync: a latch byte with bit 7 set maps `latche | 8`.
        let mut latch = Latch::new(spec(241)).expect("board 241");
        let mut plan = Plan::new();
        latch.write(0x0000, 0x85, 0, &mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(7, 0, 0, 0), (2, 0x10, 0x6000, 0), (4, 0, 0x8000, 0x8D)],
            "board 241: latche & 0x80 maps latche | 8"
        );

        // BMCA65ASSync: bit 6 set (0x45) takes the 32 KiB branch instead.
        let mut latch = Latch::new(spec(300)).expect("board 300");
        let mut plan = Plan::new();
        latch.write(0x0000, 0x45, 0, &mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(4, 0, 0x8000, 2), (7, 0, 0, 0), (8, 0, 1, 0)],
            "board 300: bit 6 set takes the 32 KiB branch"
        );
    }
}
