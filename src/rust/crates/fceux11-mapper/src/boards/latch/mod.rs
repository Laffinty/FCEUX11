//! The datalatch family (mappers 2 / 3 / 7 / 13) as one shared core plus four
//! independent board modules.
//!
//! This mirrors the legacy C++ in `src/boards/datalatch.cpp` op for op:
//! `UNROMSync` / `CNROMSync` / `ANROMSync` / `CPROMSync` plus the shared
//! `Latch_Init` / `LatchPower` / `LatchWrite` / `StateRestore` machinery.
//!
//! # Why one core and four modules
//!
//! The four boards share **exactly** the parts that legacy also shares
//! (`Latch_Init`, `LatchPower`, `LatchWrite`, one `latche` byte), and differ
//! only in what their `sync` does. So the core owns the shared parts and each
//! board owns its own behaviour in its own file:
//!
//! * [`uxrom`], [`cnrom`], [`axrom`], [`cprom`] — one board each.
//! * The core keeps **no global state**: every [`Latch`] owns its own latch
//!   byte, its own WRAM and its own bus-conflict flag. Two boards can never
//!   see each other's state, which is exactly the coupling the legacy
//!   file-scope statics had.
//!
//! The four `sync` sequences are *structurally* different (different op kinds
//! in a different order), so they are **not** table-driven: a table would hide
//! each board's behaviour inside fields, which is the opposite of what the
//! plan's architecture decision (§2.3) asks for.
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

use crate::plan::{OpKind, Plan, PlanFull, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};

pub mod axrom;
pub mod cnrom;
pub mod cprom;
pub mod uxrom;

/// WRAM size the latch boards allocate when they have WRAM at all.
pub const WRAM_SIZE: usize = 8192;
/// The PRG chip index the WRAM is mapped through (`setprg8r(0x10, ...)`).
pub const WRAM_CHIP: u8 = 0x10;
/// Length of the latch family's mapper-state body, in bytes.
pub const STATE_LEN: usize = 17;
/// `MI_0` — `fceu11::MirrorMode::Mode0` — the single-screen-low mirror mode.
/// ANROM's mirror op is `MI_0 + ((latche >> 4) & 1)`.
pub const MIRROR_MODE_0: u32 = 2;

/// Which of the four boards a [`Latch`] is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Board {
    Uxrom,
    Cnrom,
    Axrom,
    Cprom,
}

impl Board {
    /// The board code used in [`LatchSpec::board`].
    pub const fn code(self) -> u32 {
        match self {
            Board::Uxrom => 2,
            Board::Cnrom => 3,
            Board::Axrom => 7,
            Board::Cprom => 13,
        }
    }

    /// Resolve a board code.
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            2 => Some(Board::Uxrom),
            3 => Some(Board::Cnrom),
            7 => Some(Board::Axrom),
            13 => Some(Board::Cprom),
            _ => None,
        }
    }

    /// The board's own behaviour, as a trait object.
    pub fn instance(self) -> Box<dyn LatchBoard> {
        match self {
            Board::Uxrom => Box::new(uxrom::Uxrom),
            Board::Cnrom => Box::new(cnrom::Cnrom),
            Board::Axrom => Box::new(axrom::Axrom),
            Board::Cprom => Box::new(cprom::Cprom),
        }
    }
}

/// One board's behaviour.
///
/// The four implementations live in their own modules; this trait is the only
/// thing the core knows about them.
pub trait LatchBoard {
    /// The mapper number the state body carries in its first byte.
    fn mapper_number(&self) -> u32;

    /// The byte the state body carries in its "mirror" slot.
    ///
    /// Only UNROM derives it from the header mirror; CNROM and CPROM pin it to
    /// `0x00` and ANROM pins it to `0xFF`, because the mapper overrides the
    /// mirroring itself.
    fn state_mirror_byte(&self, mirror_raw: u32) -> u8;

    /// The two header bytes the state body carries in slots 2 and 3.
    ///
    /// Only UNROM reports the header's WRAM sizes; the other three pin both to
    /// zero.
    fn state_wram_bytes(&self, spec: &LatchSpec) -> (u8, u8);

    /// Whether the board has WRAM when the header says nothing.
    fn default_wram(&self) -> bool;

    /// Whether the board supports the bus-conflict behaviour at all.
    fn supports_bus_conflict(&self) -> bool;

    /// The window the board's own write handler is installed on — legacy
    /// `Latch_Init`'s `adr0` / `adr1`.
    ///
    /// The four migrated boards all use `$8000-$FFFF`, which is why the core
    /// used to hardcode it. The rest of the family does not: the remaining 26
    /// `Latch_Init` calls use nine different windows (`0x8000-0xFFFF`,
    /// `0x8001-0xFFFF`, `0x7000-0x7FFF`, `0x6000-0x6FFF`, `0x6000-0xFFFF`,
    /// `0x6000-0x7FFF`, `0x4100-0x7FFF`, `0x4020-0x5FFF`), so the core reads
    /// the profile instead.
    fn write_window(&self) -> (u32, u32);

    /// The value the latch byte resets to at power — legacy `Latch_Init`'s
    /// `init` parameter. Every board migrated so far passes 0; five of the
    /// remaining 26 pass `~0`.
    fn latch_init(&self) -> u8;

    /// Emit the mapping ops for `latche`.
    fn sync(&self, latche: u8, plan: &mut Plan) -> Result<(), PlanFull>;
}

/// Everything the state machine needs to know about the cartridge.
///
/// This is the family's own view of the cartridge. The struct that crosses the
/// C ABI is [`crate::core::MapperSpec`]; [`crate::core::MapperSpec::latch`]
/// projects it onto this one, so nothing here is ABI any more and the layout
/// is Rust's own.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LatchSpec {
    /// Which board: 2, 3, 7 or 13 (see [`Board::from_code`]).
    pub board: u32,
    /// `CartInfo::mirror` verbatim — the header's mirroring value.
    ///
    /// ⚠️ **This is NOT `Cart::mirror_raw()`**, which is what the legacy state
    /// body read.  The two differ on the iNES path: `Cart::set_mirror()` is
    /// only ever called from `src/unif.cpp`, so for an iNES cartridge
    /// `mirror_raw()` stays at its default 0 while this field carries the
    /// header value.  Harmless today — UNROM's state mirror byte is pinned to
    /// `0x00` (see `uxrom::Uxrom::state_mirror_byte`, R20) — but if that
    /// legacy dead code is ever "fixed", the two sources would produce
    /// different bytes.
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

/// A latch cartridge: one board's behaviour plus the state it owns.
pub struct Latch {
    board: Box<dyn LatchBoard>,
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
        Ok(Self::with_instance(board.instance(), spec))
    }

    /// Build the cartridge around a board instance.
    ///
    /// Split out of [`Latch::new`] so a test can drive the core with a board
    /// the crate does not ship — that is what proves the core really reads the
    /// board profile instead of a constant it happens to share with all four
    /// shipped boards.
    fn with_instance(instance: Box<dyn LatchBoard>, spec: LatchSpec) -> Self {
        // Latch_Init:78-80 — a NES 2.0 cart whose header declares PRG-(NV)RAM
        // gets WRAM whatever the board's own default says.
        let mut wram_enabled = instance.default_wram();
        if spec.ines2 != 0 && (spec.bat_wram_hdr + spec.wram_size_hdr) > 0 {
            wram_enabled = true;
        }

        // UNROM and CNROM are the two boards whose legacy Init passes
        // `busc = info->ines2 && info->submapper == 2`; ANROM and CPROM pass 0.
        let bus_conflict =
            instance.supports_bus_conflict() && spec.ines2 != 0 && spec.submapper == 2;

        let wram = if wram_enabled {
            Some(Box::new([0u8; WRAM_SIZE]))
        } else {
            None
        };

        // Legacy `Latch_Init`'s `init` parameter, read from the board profile.
        // Read before the struct literal moves `instance` into `board`.
        let latch_init = instance.latch_init();

        Self {
            board: instance,
            spec,
            latche: Box::new(0),
            latche_init: latch_init,
            bus_conflict,
            wram,
        }
    }

    /// Test-only constructor around a board the crate does not ship.
    #[cfg(test)]
    pub(crate) fn with_test_board(instance: Box<dyn LatchBoard>, spec: LatchSpec) -> Self {
        Self::with_instance(instance, spec)
    }

    pub fn spec(&self) -> &LatchSpec {
        &self.spec
    }

    /// The board's behaviour.
    pub fn board(&self) -> &dyn LatchBoard {
        self.board.as_ref()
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
        self.board.sync(self.latche(), plan)?;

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
        // `Latch_Init`'s `adr0` / `adr1`). The four migrated boards all report
        // `$8000-$FFFF`; the rest of the family does not.
        let (adr0, adr1) = self.board.write_window();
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
        self.board.sync(self.latche(), plan)?;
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
        self.board.sync(self.latche(), plan)?;
        Ok(())
    }

    /// Encode the 17-byte state body. Returns bytes written, or an error if
    /// `dst` is too short.
    pub fn snapshot(&self, dst: &mut [u8]) -> Result<usize, LatchError> {
        if dst.len() < STATE_LEN {
            return Err(LatchError::BadState);
        }
        let (wram_byte, bat_wram_byte) = self.board.state_wram_bytes(&self.spec);
        dst[0] = self.board.mapper_number() as u8;
        dst[1] = self.board.state_mirror_byte(self.spec.mirror);
        dst[2] = wram_byte;
        dst[3] = bat_wram_byte;
        dst[4..8].fill(0);
        dst[8] = self.latche();
        dst[9..STATE_LEN].fill(0);
        Ok(STATE_LEN)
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

    // -- board profile ------------------------------------------------------

    /// The four shipped boards' profiles are pinned here, because the frozen
    /// fingerprint depends on every op the core emits for them.
    #[test]
    fn every_shipped_board_reports_the_window_and_init_legacy_passes() {
        for board in [Board::Uxrom, Board::Cnrom, Board::Axrom, Board::Cprom] {
            let b = board.instance();
            assert_eq!(b.write_window(), (0x8000, 0xFFFF), "{board:?} window");
            assert_eq!(b.latch_init(), 0, "{board:?} init");
        }
    }

    /// A board the crate does not ship, with a window and an init value none of
    /// the four real boards uses. It exists so the core's use of the profile
    /// is observable: if `power()` ever went back to hardcoding `$8000-$FFFF`
    /// or `init = 0`, this test goes red.
    struct WindowedBoard;

    impl LatchBoard for WindowedBoard {
        fn mapper_number(&self) -> u32 {
            240
        }

        fn state_mirror_byte(&self, _mirror_raw: u32) -> u8 {
            0x00
        }

        fn state_wram_bytes(&self, _spec: &LatchSpec) -> (u8, u8) {
            (0, 0)
        }

        fn default_wram(&self) -> bool {
            false
        }

        fn supports_bus_conflict(&self) -> bool {
            false
        }

        fn write_window(&self) -> (u32, u32) {
            (0x6000, 0x7FFF)
        }

        fn latch_init(&self) -> u8 {
            0xFF
        }

        fn sync(&self, _latche: u8, plan: &mut Plan) -> Result<(), PlanFull> {
            plan.push(PlanOp::new(OpKind::SetPrg32, 0, 0x8000, 0))?;
            Ok(())
        }
    }

    #[test]
    fn the_core_honours_the_board_write_window_and_init_value() {
        let mut latch = Latch::with_test_board(Box::new(WindowedBoard), spec(0));
        let mut plan = Plan::new();
        latch.power(&mut plan).expect("power must succeed");

        // The latch byte resets to the board's own init value.
        assert_eq!(latch.latche(), 0xFF);

        // The last op installs the latch write handler on the board's window.
        let last = plan.as_slice()[plan.len as usize - 1];
        assert_eq!(last.kind, OpKind::InstallWrite as u8);
        assert_eq!(last.aux, crate::plan::HANDLER_LATCH_WRITE);
        assert_eq!((last.a, last.b), (0x6000, 0x7FFF));
    }

    /// The write path keeps the profile's window too: a write through the
    /// handler re-applies the board's own mapping, and the window itself is
    /// installed once, at power.
    #[test]
    fn a_write_after_power_keeps_the_boards_init_value_out_of_the_mapping() {
        let mut latch = Latch::with_test_board(Box::new(WindowedBoard), spec(0));
        let mut plan = Plan::new();
        latch.power(&mut plan).expect("power must succeed");
        latch.write(0x6000, 0x12, 0x00, &mut plan).expect("write");
        assert_eq!(latch.latche(), 0x12);
        // No write window op is re-emitted: the mapping ops only.
        assert_eq!(op_kinds(&plan), vec![OpKind::SetPrg32 as u8]);
    }

    // -- board resolution ---------------------------------------------------

    #[test]
    fn board_codes_round_trip() {
        for b in [Board::Uxrom, Board::Cnrom, Board::Axrom, Board::Cprom] {
            assert_eq!(Board::from_code(b.code()), Some(b));
        }
        assert_eq!(Board::from_code(0), None);
        assert_eq!(Board::from_code(4), None);
        assert_eq!(Board::from_code(255), None);
    }

    #[test]
    fn new_rejects_an_unknown_board() {
        assert_eq!(Latch::new(spec(4)).err(), Some(LatchError::BadSpec));
    }

    // -- the iNES 2.0 WRAM rule (Latch_Init:78-80) --------------------------

    #[test]
    fn a_nes2_header_with_ram_forces_wram_on_a_board_that_defaults_off() {
        // UNROM's own default is "no WRAM"; a NES 2.0 header that declares
        // PRG-RAM turns it on anyway.
        let mut s = spec(2);
        s.ines2 = 1;
        s.wram_size_hdr = 1;
        assert!(Latch::new(s).unwrap().has_wram());

        let mut s = spec(2);
        s.ines2 = 1;
        s.wram_size_hdr = 0;
        s.bat_wram_hdr = 0;
        assert!(!Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn the_nes2_rule_needs_both_the_flag_and_a_declared_size() {
        // iNES 1.0: the header carries no sizes at all, so the rule cannot
        // fire even if a size field were non-zero.
        let mut s = spec(2);
        s.ines2 = 0;
        s.wram_size_hdr = 128;
        assert!(!Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn a_battery_nvram_header_also_forces_wram() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.bat_wram_hdr = 8192;
        assert!(Latch::new(s).unwrap().has_wram());
    }

    #[test]
    fn the_board_default_decides_when_the_header_says_nothing() {
        assert!(!Latch::new(spec(2)).unwrap().has_wram()); // UNROM
        assert!(Latch::new(spec(3)).unwrap().has_wram()); // CNROM
        assert!(Latch::new(spec(7)).unwrap().has_wram()); // ANROM
        assert!(!Latch::new(spec(13)).unwrap().has_wram()); // CPROM
    }

    // -- bus conflict -------------------------------------------------------

    #[test]
    fn bus_conflict_needs_nes2_submapper_2_and_a_capable_board() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        assert!(Latch::new(s).unwrap().bus_conflict());

        let mut s = spec(3);
        s.ines2 = 1;
        s.submapper = 2;
        assert!(Latch::new(s).unwrap().bus_conflict());

        // ANROM and CPROM pass `busc = 0` in legacy, whatever the header says.
        let mut s = spec(7);
        s.ines2 = 1;
        s.submapper = 2;
        assert!(!Latch::new(s).unwrap().bus_conflict());
        let mut s = spec(13);
        s.ines2 = 1;
        s.submapper = 2;
        assert!(!Latch::new(s).unwrap().bus_conflict());

        // The wrong submapper.
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 1;
        assert!(!Latch::new(s).unwrap().bus_conflict());

        // iNES 1.0 has no submapper.
        let mut s = spec(2);
        s.submapper = 2;
        assert!(!Latch::new(s).unwrap().bus_conflict());
    }

    #[test]
    fn a_conflicting_write_masks_the_value_with_the_bus_byte() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        let mut l = Latch::new(s).unwrap();
        let mut plan = Plan::new();
        l.write(0x8000, 0xA5, 0x03, &mut plan).unwrap();
        assert_eq!(l.latche(), 0xA5 & 0x03);
    }

    #[test]
    fn a_non_conflicting_write_ignores_the_bus_byte() {
        let mut l = Latch::new(spec(2)).unwrap();
        let mut plan = Plan::new();
        l.write(0x8000, 0xA5, 0x03, &mut plan).unwrap();
        assert_eq!(l.latche(), 0xA5);
    }

    #[test]
    fn the_conflict_truth_table_holds_for_every_bus_byte() {
        let mut s = spec(2);
        s.ines2 = 1;
        s.submapper = 2;
        let mut l = Latch::new(s).unwrap();
        let mut plan = Plan::new();
        for bus in 0u8..=0xFF {
            for val in [0x00u8, 0x01, 0x03, 0x55, 0xA5, 0xFF] {
                l.write(0x8000, val, bus, &mut plan).unwrap();
                assert_eq!(l.latche(), val & bus, "val={val:#04x} bus={bus:#04x}");
            }
        }
    }

    // -- power / write / resync --------------------------------------------

    #[test]
    fn power_resets_the_latch_byte_but_resync_does_not() {
        let mut l = Latch::new(spec(2)).unwrap();
        let mut plan = Plan::new();
        l.write(0x8000, 0x42, 0x00, &mut plan).unwrap();
        assert_eq!(l.latche(), 0x42);

        l.power(&mut plan).unwrap();
        assert_eq!(l.latche(), 0, "power resets the latch byte");

        l.write(0x8000, 0x42, 0x00, &mut plan).unwrap();
        l.resync(&mut plan).unwrap();
        assert_eq!(l.latche(), 0x42, "resync must not reset the latch byte");
    }

    #[test]
    fn resync_emits_the_same_ops_as_a_write_with_the_same_latch_value() {
        let mut l = Latch::new(spec(7)).unwrap();
        let mut plan = Plan::new();
        l.write(0x8000, 0x21, 0x00, &mut plan).unwrap();
        let after_write = plan.as_slice().to_vec();
        l.resync(&mut plan).unwrap();
        assert_eq!(plan.as_slice(), after_write.as_slice());
    }

    #[test]
    fn the_power_plan_of_a_wram_board_starts_with_the_board_sync() {
        // CNROM: setchr8(latche), setprg32(0x8000, 0), setprg8r(0x10,0x6000,0)
        let mut l = Latch::new(spec(3)).unwrap();
        let mut plan = Plan::new();
        l.power(&mut plan).unwrap();
        assert_eq!(
            op_kinds(&plan)[..3],
            [OpKind::SetChr8 as u8, OpKind::SetPrg32 as u8, OpKind::SetPrg8r as u8]
        );
    }

    #[test]
    fn the_power_plan_of_a_board_without_wram_installs_the_prg_read_window() {
        let mut l = Latch::new(spec(2)).unwrap();
        let mut plan = Plan::new();
        l.power(&mut plan).unwrap();
        // sync (3) + read window $8000-$FFFF (1) + latch write window (1)
        assert_eq!(plan.len, 5);
        let last = plan.as_slice()[plan.len as usize - 1];
        assert_eq!(last.kind, OpKind::InstallWrite as u8);
        assert_eq!(last.a, 0x8000);
        assert_eq!(last.b, 0xFFFF);
    }

    #[test]
    fn a_wram_board_gets_the_cheat_ram_op() {
        let mut l = Latch::new(spec(3)).unwrap();
        let mut plan = Plan::new();
        l.power(&mut plan).unwrap();
        let cheat = plan
            .as_slice()
            .iter()
            .find(|o| o.kind == OpKind::CheatRam as u8)
            .expect("a WRAM board registers cheat RAM");
        assert_eq!(cheat.a, 8); // 8192 >> 10
        assert_eq!(cheat.b, 0x6000);
    }

    #[test]
    fn a_board_without_wram_never_gets_a_cheat_ram_op() {
        let mut l = Latch::new(spec(2)).unwrap();
        let mut plan = Plan::new();
        l.power(&mut plan).unwrap();
        assert!(plan.as_slice().iter().all(|o| o.kind != OpKind::CheatRam as u8));
    }

    // -- init phase ---------------------------------------------------------

    #[test]
    fn the_init_phase_touches_the_bus_only_on_nes2() {
        let l = Latch::new(spec(3)).unwrap();
        let mut plan = Plan::new();
        l.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "iNES 1.0 has no init-phase bus effect");

        let mut s = spec(3);
        s.ines2 = 1;
        let l = Latch::new(s).unwrap();
        l.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 3);
        assert_eq!(
            op_kinds(&plan),
            [
                OpKind::InstallRead as u8,
                OpKind::InstallWrite as u8,
                OpKind::SetPrg8r as u8
            ]
        );
    }

    #[test]
    fn the_init_phase_is_silent_when_a_nes2_board_has_no_wram() {
        // UNROM without a declared PRG-RAM: the board's own default is "no
        // WRAM", so the iNES 2.0 branch never runs.
        let mut s = spec(2);
        s.ines2 = 1;
        let l = Latch::new(s).unwrap();
        let mut plan = Plan::new();
        l.begin(&mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    // -- state body ---------------------------------------------------------

    #[test]
    fn the_state_body_is_seventeen_bytes() {
        for b in [2u32, 3, 7, 13] {
            let l = Latch::new(spec(b)).unwrap();
            let mut dst = [0xAAu8; 17];
            assert_eq!(l.snapshot(&mut dst).unwrap(), STATE_LEN);
        }
    }

    #[test]
    fn a_short_destination_is_refused_rather_than_truncated() {
        let l = Latch::new(spec(2)).unwrap();
        let mut dst = [0u8; 16];
        assert_eq!(l.snapshot(&mut dst).err(), Some(LatchError::BadState));
    }

    #[test]
    fn the_state_body_carries_the_latch_byte_at_offset_8() {
        let mut l = Latch::new(spec(2)).unwrap();
        let mut plan = Plan::new();
        l.write(0x8000, 0x5A, 0x00, &mut plan).unwrap();
        let mut dst = [0u8; STATE_LEN];
        l.snapshot(&mut dst).unwrap();
        assert_eq!(dst[8], 0x5A);
        assert!(dst[4..8].iter().all(|b| *b == 0));
        assert!(dst[9..STATE_LEN].iter().all(|b| *b == 0));
    }

    #[test]
    fn the_unrom_state_body_carries_the_header_wram_sizes() {
        let mut s = spec(2);
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let l = Latch::new(s).unwrap();
        let mut dst = [0u8; STATE_LEN];
        l.snapshot(&mut dst).unwrap();
        assert_eq!(dst[2], (128u32 & 0xFF) as u8);
        assert_eq!(dst[3], (8192u32 & 0xFF) as u8);
    }

    #[test]
    fn the_other_three_bodies_pin_the_header_wram_bytes_to_zero() {
        for b in [3u32, 7, 13] {
            let mut s = spec(b);
            s.wram_size_hdr = 128;
            s.bat_wram_hdr = 8192;
            let l = Latch::new(s).unwrap();
            let mut dst = [0u8; STATE_LEN];
            l.snapshot(&mut dst).unwrap();
            assert_eq!(dst[2], 0);
            assert_eq!(dst[3], 0);
        }
    }

    #[test]
    fn the_unrom_mirror_byte_is_pinned_to_zero() {
        // The legacy derivation is dead code (see uxrom::Uxrom::state_mirror_byte),
        // so UNROM's mirror byte is 0x00 for every header.  This test pins THAT
        // -- not the derivation the legacy code meant to write.
        for raw in [0u32, 1, 2, 3] {
            let mut s = spec(2);
            s.mirror = raw;
            let l = Latch::new(s).unwrap();
            let mut dst = [0u8; STATE_LEN];
            l.snapshot(&mut dst).unwrap();
            assert_eq!(dst[1], 0x00, "mirror_raw={raw}");
        }
    }

    #[test]
    fn the_other_three_mirror_bytes_are_pinned() {
        for (b, want) in [(3u32, 0x00u8), (7, 0xFF), (13, 0x00)] {
            let mut s = spec(b);
            s.mirror = 1;
            let l = Latch::new(s).unwrap();
            let mut dst = [0u8; STATE_LEN];
            l.snapshot(&mut dst).unwrap();
            assert_eq!(dst[1], want);
        }
    }

    #[test]
    fn the_state_body_carries_the_board_mapper_number() {
        for (b, want) in [(2u32, 0x02u8), (3, 0x03), (7, 0x07), (13, 0x0D)] {
            let l = Latch::new(spec(b)).unwrap();
            let mut dst = [0u8; STATE_LEN];
            l.snapshot(&mut dst).unwrap();
            assert_eq!(dst[0], want);
        }
    }

    // -- plan capacity -----------------------------------------------------

    #[test]
    fn every_board_fits_the_plan_in_every_configuration() {
        // The plan is a fixed 16-slot value; a plan that overflows would be
        // silently truncated by an older executor, so the headroom is pinned
        // here for all four boards x WRAM on/off x NES 2.0 on/off.
        for board in [2u32, 3, 7, 13] {
            for ines2 in [0u8, 1] {
                for declared_ram in [0i32, 128] {
                    let mut s = spec(board);
                    s.ines2 = ines2;
                    s.wram_size_hdr = declared_ram;
                    let mut l = Latch::new(s).unwrap();
                    let mut plan = Plan::new();
                    l.power(&mut plan).unwrap();
                    assert!(
                        plan.len as usize <= crate::plan::MAX_PLAN_OPS,
                        "board {board} ines2 {ines2} ram {declared_ram}: {} ops",
                        plan.len
                    );
                    // The init phase is three ops at most, the write path is
                    // the board's own sync (three ops at most).
                    let mut plan = Plan::new();
                    l.begin(&mut plan).unwrap();
                    assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);
                    let mut plan = Plan::new();
                    l.write(0x8000, 0x5A, 0x00, &mut plan).unwrap();
                    assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);
                }
            }
        }
    }

    // -- ownership ----------------------------------------------------------

    #[test]
    fn the_latch_byte_pointer_is_stable() {
        let mut l = Latch::new(spec(2)).unwrap();
        let p = l.latche_ptr();
        assert!(!p.is_null());
        l.write(0x8000, 0x33, 0x00, &mut Plan::new()).unwrap();
        assert_eq!(unsafe { *p }, 0x33, "the pointer sees the live byte");
    }

    #[test]
    fn a_write_through_the_raw_pointer_is_visible_to_the_api() {
        // This is what the C++ savestate loader does: it writes the restored
        // byte straight into the registered "LATC" buffer, and the mapper
        // must then re-apply the mapping for THAT value.
        let mut l = Latch::new(spec(7)).unwrap();
        let p = l.latche_ptr();
        unsafe { *p = 0x2A };
        assert_eq!(l.latche(), 0x2A, "the API sees the externally written byte");

        let mut plan = Plan::new();
        l.resync(&mut plan).unwrap();
        // ANROM: PRG bank = latche & 0x0F = 0x0A, mirror = MI_0 + (latche>>4)&1
        let ops = plan.as_slice();
        assert_eq!(ops[0].b, 0x0A);
        assert_eq!(ops[1].a, MIRROR_MODE_0 + ((0x2A >> 4) & 1));
    }

    #[test]
    fn the_wram_pointer_is_null_when_there_is_no_wram() {
        let mut l = Latch::new(spec(2)).unwrap();
        assert!(l.wram_ptr().is_null());
        assert_eq!(l.wram_len(), 0);
        assert!(l.wram().is_none());

        let mut l = Latch::new(spec(3)).unwrap();
        assert!(!l.wram_ptr().is_null());
        assert_eq!(l.wram_len(), WRAM_SIZE as u32);
        assert_eq!(l.wram().map(|w| w.len()), Some(WRAM_SIZE));
    }
}
