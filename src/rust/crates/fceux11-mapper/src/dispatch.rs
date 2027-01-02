//! MMC3 framework expansion P1-e — additive, table-driven family dispatch.
//!
//! Before rev 5 every ABI entry point matched on an `enum Board` and every
//! new family meant touching each arm (create, begin, power, write, resync,
//! reset, event, snapshot). Rev 5 collapses that into a trait plus a
//! registration table: a family provides a state machine implementing
//! [`MapperBoard`] and one [`Family`] row in [`FAMILIES`]. Adding a family is
//! a new module plus one table row — no match arm to edit in `ffi.rs`.
//!
//! The table order is preserved: NROM owns board 0, the datalatch family owns
//! its board codes, and the addrlatch family owns its own. A board code no
//! family claims is refused with [`MapperError::BadSpec`].

use crate::boards::addrlatch::AddrLatch;
use crate::boards::f01::F01;
use crate::boards::f02::F02;
use crate::boards::f03::F03;
use crate::boards::f04::F04;
use crate::boards::f05::F05;
use crate::boards::f06::F06;
use crate::boards::f07::F07;
use crate::boards::f11::F11;
use crate::boards::f12::F12;
use crate::boards::f14::F14;
use crate::boards::f15::F15;
use crate::boards::f19::F19;
use crate::boards::f20::F20;
use crate::boards::f21::F21;
use crate::boards::f40::F40;
use crate::boards::f41::F41;
use crate::boards::f43::F43;
use crate::boards::f44::F44;
use crate::boards::f45::F45;
use crate::boards::f46::F46;
use crate::boards::f47::F47;
use crate::boards::f48::F48;
use crate::boards::f49::F49;
use crate::boards::h01::H01;
use crate::boards::h02::H02;
use crate::boards::h03::H03;
use crate::boards::h04::H04;
use crate::boards::h05::H05;
use crate::boards::h11::H11;
use crate::boards::h12::H12;
use crate::boards::h06::H06;
use crate::boards::h07::H07;
use crate::boards::h08::H08;
use crate::boards::h09::H09;
use crate::boards::h10::H10;
use crate::boards::latch::Latch;
use crate::boards::m90::M90;
use crate::boards::mmc3::Mmc3;
use crate::boards::nrom::Nrom;
use crate::boards::vrc6::Vrc6;
use crate::core::{MapperError, MapperSpec};
use crate::plan::Plan;
use crate::state_cells::StateCells;

/// Board metadata the C ABI's `MapperInit` reports at `create` time.
pub struct BoardMeta {
    pub wram: *mut u8,
    pub wram_len: u32,
    pub wram_enabled: bool,
    pub battery: bool,
    pub mapper_number: u32,
    pub latche_ptr: *mut u8,
    pub latche_len: u32,
    pub dipswitch_ptr: *mut u8,
    pub bus_conflict: bool,
}

/// One cartridge state machine behind a Rust-evidenced board.
pub trait MapperBoard {
    /// Init-phase bus effects (legacy NES 2.0 latch branch). Families with no
    /// init phase keep the default.
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError>;

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError>;

    /// Side effects of a board read handler (P3d-1, BMW8544): C++ supplies
    /// the bus byte the handler latched and Rust returns the mapping plan.
    fn read(&mut self, _addr: u32, _bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Re-apply the mapping for the current latch/register state.
    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Timer / PPU event entry (P1-d). Families with no timed behaviour keep
    /// the default empty plan; the ABI still validates the event kind.
    fn event(&mut self, _kind: u32, _a: u32, _b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Per-instruction CPU tick (ABI rev 6, P1-1).  Called once per executed
    /// instruction with that instruction's cycle count, exactly like the
    /// legacy g_cpu.set_map_irq_hook hook.  Returns true when the board wants
    /// the external IRQ line asserted (X6502_IRQBegin(FCEU_IQEXT)); C++
    /// executes the decision.
    ///
    /// Purity (guard G13): count and IRQ mask only.  The signature takes no
    /// plan, no bus and no allocator, and the source-scan test
    /// tick_impls_stay_pure in ffi.rs keeps future implementations honest.
    fn tick(&mut self, _cycles: u32) -> bool {
        false
    }

    /// Expansion audio (ABI rev 6, P1-2).  The six entries mirror the
    /// EXPSOUND / ExpansionAudio surface 1:1.  Rust owns the chip state and
    /// the synthesis and only writes into the caller's buffer (guard G14):
    /// no callback, no plan, no allocation.
    ///
    /// The slice holds the output *slots* the caller owns; the frame's
    /// sample end arrives separately as `end_v` because an LQ board writes
    /// out[v >> 4] for v in [its cursor, end_v) and needs the v-domain end
    /// (the legacy (SOUNDTS << 16) / soundtsinc value) to know where to stop,
    /// not the slot count.  An HQ board writes out[v] and needs no end.
    fn audio_fill(&mut self, _out: &mut [i32], _end_v: i32) {}

    /// VRC7-style LQ path (EXPSOUND::NeoFill / ExpansionAudio::neo_fill).
    /// Same contract as audio_fill.
    fn audio_neo_fill(&mut self, _out: &mut [i32], _end_v: i32) {}

    /// High-quality mix path (EXPSOUND::HiFill / ExpansionAudio::hi_fill).
    fn audio_hi_fill(&mut self, _out: &mut [i32]) {}

    /// HQ resync after the filter (EXPSOUND::HiSync / hi_sync).
    fn audio_hi_sync(&mut self, _ts: i32) {}

    /// Region / sample-rate change (EXPSOUND::RChange / region_changed).
    fn audio_region_changed(&mut self) {}

    /// Cleanup (EXPSOUND::Kill / kill).
    fn audio_kill(&mut self) {}

    /// Read-only audio clock update (ABI rev 7, P2-2).
    ///
    /// C++ calls it before every `audio_fill` / `audio_hi_fill` with the
    /// engine's two time bases: `soundtsinc` (the 16.16 LQ sample-end divisor
    /// `(SOUNDTS << 16) / soundtsinc`) and `nesincsize` (the LQ pulse / saw
    /// phase-accumulator step).  The board only stores them in its own clock
    /// fields: it takes no buffer, no plan and no callback, so guard G14 still
    /// has exactly the six buffer-taking entries to police.
    fn audio_set_clock(&mut self, _soundtsinc: u32, _nesincsize: i32) {}

    /// Length of the mapper-state snapshot body in bytes.
    fn state_len(&self) -> usize;

    /// Write the mapper-state snapshot body.
    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError>;

    /// Fill `MapperInit`'s ownership/metadata fields.
    fn meta(&mut self) -> BoardMeta;

    /// Optional per-context state cells (P1-b). Families with extra ex-state
    /// blocks return their table; the existing three families report none.
    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        None
    }

    /// Runtime-only board byte (never part of any savestate): MMC3 t-227-1's
    /// reset flag, read by its C++ read handler. Families without one return 0.
    fn runtime_reset_flag(&self) -> u8 {
        0
    }

    /// Set an MMC3 board parameter that is not part of the saved state: fk23c's
    /// PRG mask from the game database. Families that have none ignore it.
    fn set_mmc3_prg_mask(&mut self, _mask: u8) {}
}

/// One registered family row.
pub struct Family {
    /// Stable name (diagnostics / tests).
    pub name: &'static str,
    /// Whether this family owns `board`.
    pub owns: fn(u32) -> bool,
    /// Construct the family's state machine for `spec`.
    pub create: fn(&MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError>,
}

// ---------------------------------------------------------------------------
// Trait implementations for the three existing families. Each is a thin
// adapter over the existing state-machine methods; behaviour is unchanged.
// ---------------------------------------------------------------------------

impl MapperBoard for Nrom {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        Nrom::power(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        Nrom::write(self, addr, val, plan)
    }

    fn state_len(&self) -> usize {
        crate::state::SNAPSHOT_LEN
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        Nrom::snapshot(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: self.wram_ptr(),
            wram_len: crate::boards::nrom::WRAM_SIZE as u32,
            wram_enabled: true,
            battery: self.has_battery(),
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }
}

impl MapperBoard for Latch {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        Latch::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        Latch::power(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        Latch::write(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        Latch::resync(self, plan)
    }

    fn state_len(&self) -> usize {
        Latch::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        Latch::snapshot(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        let has_wram = self.has_wram();
        BoardMeta {
            wram: self.wram_ptr(),
            wram_len: if has_wram {
                crate::boards::latch::WRAM_SIZE as u32
            } else {
                0
            },
            wram_enabled: has_wram,
            battery: self.has_battery(),
            mapper_number: self.board().mapper_number(),
            latche_ptr: self.latche_ptr(),
            latche_len: 1,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: self.bus_conflict(),
        }
    }
}

impl MapperBoard for AddrLatch {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        AddrLatch::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        AddrLatch::power(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        AddrLatch::write(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        AddrLatch::resync(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        AddrLatch::reset(self, plan)
    }

    fn state_len(&self) -> usize {
        AddrLatch::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        AddrLatch::snapshot(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        let wram_len = self.wram_len();
        BoardMeta {
            wram: self.wram_ptr(),
            wram_len,
            wram_enabled: self.has_wram(),
            battery: self.has_battery(),
            mapper_number: self.board().mapper_number(),
            latche_ptr: self.latche_ptr(),
            latche_len: 2,
            dipswitch_ptr: self.dipswitch_ptr(),
            bus_conflict: false,
        }
    }
}

impl MapperBoard for Mmc3 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        self.power_into(plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        self.write_into(addr, val, bus_value, plan)
    }

    fn read(&mut self, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        self.read_into(addr, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        self.resync_into(plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        self.reset_into(plan)
    }

    fn event(&mut self, kind: u32, a: u32, b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        self.event_into(kind, a, b, plan)
    }

    fn state_len(&self) -> usize {
        Mmc3::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        self.snapshot_into(dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: self.wram_ptr(),
            wram_len: self.wram_len(),
            wram_enabled: self.wram_enabled(),
            battery: self.has_battery(),
            mapper_number: self.mapper_number(),
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(self.state_cells_mut())
    }

    fn runtime_reset_flag(&self) -> u8 {
        Mmc3::runtime_reset_flag(self)
    }

    fn set_mmc3_prg_mask(&mut self, mask: u8) {
        Mmc3::set_prg_mask(self, mask);
    }
}

impl MapperBoard for M90 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        M90::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        M90::write_into(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        M90::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        M90::reset_into(self, plan)
    }

    fn event(
        &mut self,
        kind: u32,
        a: u32,
        b: u32,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        M90::event_into(self, kind, a, b, plan)
    }

    fn tick(&mut self, cycles: u32) -> bool {
        M90::tick(self, cycles)
    }

    fn state_len(&self) -> usize {
        M90::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        M90::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(M90::state_cells_mut(self))
    }
}

impl MapperBoard for Vrc6 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        Vrc6::power(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        Vrc6::write(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        Vrc6::resync(self, plan)
    }

    fn tick(&mut self, cycles: u32) -> bool {
        Vrc6::tick(self, cycles)
    }

    fn audio_fill(&mut self, out: &mut [i32], end_v: i32) {
        Vrc6::audio_fill(self, out, end_v)
    }

    fn audio_hi_fill(&mut self, out: &mut [i32]) {
        Vrc6::audio_hi_fill(self, out)
    }

    fn audio_hi_sync(&mut self, ts: i32) {
        Vrc6::audio_hi_sync(self, ts)
    }

    fn audio_region_changed(&mut self) {
        Vrc6::audio_region_changed(self)
    }

    fn audio_kill(&mut self) {
        Vrc6::audio_kill(self)
    }

    fn audio_set_clock(&mut self, soundtsinc: u32, nesincsize: i32) {
        Vrc6::audio_set_clock(self, soundtsinc, nesincsize)
    }

    fn state_len(&self) -> usize {
        Vrc6::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        Vrc6::snapshot(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: false,
            mapper_number: 24,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(Vrc6::state_cells_mut(self))
    }
}

impl MapperBoard for F01 {
	fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
		F01::power_into(self, plan)
	}

	fn write(
		&mut self,
		addr: u32,
		val: u8,
		_bus_value: u8,
		plan: &mut Plan,
	) -> Result<(), MapperError> {
		F01::write_into(self, addr, val, plan)
	}

	fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
		F01::resync_into(self, plan)
	}

	fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
		F01::reset_into(self, plan)
	}

	fn state_len(&self) -> usize {
		F01::state_len(self)
	}

	fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
		F01::snapshot_into(self, dst)
	}

	fn meta(&mut self) -> BoardMeta {
		BoardMeta {
			wram: core::ptr::null_mut(),
			wram_len: 0,
			wram_enabled: false,
			battery: self.spec().battery != 0,
			mapper_number: self.spec().mapper_number,
			latche_ptr: core::ptr::null_mut(),
			latche_len: 0,
			dipswitch_ptr: core::ptr::null_mut(),
			bus_conflict: false,
		}
	}

	fn cells_mut(&mut self) -> Option<&mut StateCells> {
		Some(F01::state_cells_mut(self))
	}
}

impl MapperBoard for F05 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F05::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F05::write_into(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F05::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F05::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F05::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F05::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F05::state_cells_mut(self))
    }
}

impl MapperBoard for F15 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F15::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F15::write_into(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F15::resync_into(self, plan)
    }

    fn event(&mut self, kind: u32, a: u32, b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        F15::event_into(self, kind, a, b, plan)
    }

    fn state_len(&self) -> usize {
        F15::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F15::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F15::state_cells_mut(self))
    }
}

impl MapperBoard for F47 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F47::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F47::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F47::write_into(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F47::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F47::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F47::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F47::state_cells_mut(self))
    }
}

impl MapperBoard for F48 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F48::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F48::write_into(self, addr, val, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F48::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F48::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F48::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F48::state_cells_mut(self))
    }
}

impl MapperBoard for F40 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F40::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F40::write_into(self, addr, val, bus_value, plan)
    }

    fn event(&mut self, kind: u32, _a: u32, _b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        F40::event_into(self, kind, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F40::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F40::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F40::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F40::state_cells_mut(self))
    }
}

impl MapperBoard for F41 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F41::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F41::write_into(self, addr, val, 0, plan)
    }

    fn event(&mut self, kind: u32, _a: u32, _b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        F41::event_into(self, kind, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F41::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F41::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F41::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F41::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F41::state_cells_mut(self))
    }
}

impl MapperBoard for F11 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F11::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F11::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F11::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F11::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F11::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F11::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F11::state_cells_mut(self))
    }
}

impl MapperBoard for F12 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F12::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F12::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F12::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F12::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F12::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F12::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F12::state_cells_mut(self))
    }
}

impl MapperBoard for F14 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F14::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F14::write_into(self, addr, val, bus_value, plan)
    }

    fn event(&mut self, kind: u32, _a: u32, _b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        F14::event_into(self, kind, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F14::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F14::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F14::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F14::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F14::state_cells_mut(self))
    }
}

impl MapperBoard for F02 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F02::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F02::write_into(self, addr, val, bus_value, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F02::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F02::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F02::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F02::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F02::state_cells_mut(self))
    }
}

impl MapperBoard for F06 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F06::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F06::write_into(self, addr, val, bus_value, plan)
    }

    fn read(&mut self, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        F06::read_into(self, addr, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F06::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F06::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F06::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F06::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F06::state_cells_mut(self))
    }
}

impl MapperBoard for F07 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F07::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F07::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F07::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F07::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F07::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F07::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F07::state_cells_mut(self))
    }
}

impl MapperBoard for F03 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F03::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F03::write_into(self, addr, val, 0, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F03::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F03::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F03::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F03::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F03::state_cells_mut(self))
    }
}

impl MapperBoard for F04 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F04::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F04::write_into(self, addr, val, 0, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F04::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F04::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F04::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F04::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F04::state_cells_mut(self))
    }
}

impl MapperBoard for F19 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F19::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F19::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F19::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F19::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F19::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F19::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        let dummy_len = self.dummy_len();
        BoardMeta {
            wram: self.dummy_ptr(),
            wram_len: dummy_len as u32,
            wram_enabled: dummy_len != 0,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F19::state_cells_mut(self))
    }
}

impl MapperBoard for F20 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F20::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F20::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F20::write_into(self, addr, val, bus_value, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F20::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F20::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F20::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F20::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F20::state_cells_mut(self))
    }
}

impl MapperBoard for F21 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F21::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F21::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F21::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F21::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F21::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F21::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F21::state_cells_mut(self))
    }
}

impl MapperBoard for F43 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F43::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F43::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F43::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F43::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F43::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F43::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F43::state_cells_mut(self))
    }
}

impl MapperBoard for F44 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F44::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F44::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F44::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F44::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F44::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F44::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F44::state_cells_mut(self))
    }
}

impl MapperBoard for F45 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F45::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F45::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F45::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F45::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F45::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F45::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F45::state_cells_mut(self))
    }
}

impl MapperBoard for F46 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F46::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F46::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F46::write_into(self, addr, val, bus_value, plan)
    }

    fn state_len(&self) -> usize {
        F46::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F46::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F46::state_cells_mut(self))
    }
}

impl MapperBoard for F49 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F49::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F49::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        F49::write_into(self, addr, val, bus_value, plan)
    }

    fn read(&mut self, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        F49::read_into(self, addr, bus_value, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        F49::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        F49::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        F49::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        F49::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(F49::state_cells_mut(self))
    }
}

// P3 batch 3 worker A (origH01): iNES 34 / 82 / 99 / 125 / 156 / 177 / 246 and
// UNIF KS7012 (board code 630).
impl MapperBoard for H01 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H01::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H01::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H01::write_into(self, addr, val, 0, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H01::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H01::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H01::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H01::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H01::state_cells_mut(self))
    }
}
impl MapperBoard for H11 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H11::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H11::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H11::write_into(self, addr, val, bus_value, plan)
    }

    fn read(&mut self, addr: u32, bus_value: u8, plan: &mut Plan) -> Result<(), MapperError> {
        H11::read_into(self, addr, bus_value, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H11::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H11::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H11::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H11::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H11::state_cells_mut(self))
    }
}

impl MapperBoard for H12 {
    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H12::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H12::write_into(self, addr, val, bus_value, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H12::reset_into(self, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H12::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H12::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H12::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H12::state_cells_mut(self))
    }
}


impl MapperBoard for H02 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H02::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H02::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H02::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H02::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H02::reset_into(self, plan)
    }

    fn event(&mut self, kind: u32, a: u32, b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        H02::event_into(self, kind, a, b, plan)
    }

    fn state_len(&self) -> usize {
        H02::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H02::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H02::state_cells_mut(self))
    }
}

impl MapperBoard for H03 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H03::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H03::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H03::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H03::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H03::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H03::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H03::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H03::state_cells_mut(self))
    }
}

impl MapperBoard for H04 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H04::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H04::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H04::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H04::resync_into(self, plan)
    }

    fn event(&mut self, kind: u32, a: u32, b: u32, plan: &mut Plan) -> Result<(), MapperError> {
        H04::event_into(self, kind, a, b, plan)
    }

    fn state_len(&self) -> usize {
        H04::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H04::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H04::state_cells_mut(self))
    }
}

impl MapperBoard for H05 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H05::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H05::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H05::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H05::resync_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H05::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H05::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H05::state_cells_mut(self))
    }
}


impl MapperBoard for H06 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H06::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H06::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H06::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H06::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H06::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H06::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H06::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H06::state_cells_mut(self))
    }
}

impl MapperBoard for H07 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H07::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H07::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H07::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H07::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H07::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H07::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H07::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H07::state_cells_mut(self))
    }
}

impl MapperBoard for H08 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H08::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H08::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H08::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H08::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H08::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H08::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H08::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H08::state_cells_mut(self))
    }
}

impl MapperBoard for H09 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H09::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H09::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H09::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H09::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H09::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H09::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H09::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H09::state_cells_mut(self))
    }
}

impl MapperBoard for H10 {
    fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H10::begin(self, plan)
    }

    fn power(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H10::power_into(self, plan)
    }

    fn write(
        &mut self,
        addr: u32,
        val: u8,
        bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        H10::write_into(self, addr, val, bus_value, plan)
    }

    fn resync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        H10::resync_into(self, plan)
    }

    fn reset(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        H10::reset_into(self, plan)
    }

    fn state_len(&self) -> usize {
        H10::state_len(self)
    }

    fn snapshot(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        H10::snapshot_into(self, dst)
    }

    fn meta(&mut self) -> BoardMeta {
        BoardMeta {
            wram: core::ptr::null_mut(),
            wram_len: 0,
            wram_enabled: false,
            battery: self.spec().battery != 0,
            mapper_number: self.spec().mapper_number,
            latche_ptr: core::ptr::null_mut(),
            latche_len: 0,
            dipswitch_ptr: core::ptr::null_mut(),
            bus_conflict: false,
        }
    }

    fn cells_mut(&mut self) -> Option<&mut StateCells> {
        Some(H10::state_cells_mut(self))
    }
}


// ---------------------------------------------------------------------------
// The registration table
// ---------------------------------------------------------------------------
fn nrom_owns(board: u32) -> bool {
    board == 0
}

fn create_nrom(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(Nrom::new(spec.nrom())?))
}

fn latch_owns(board: u32) -> bool {
    crate::boards::latch::Board::from_code(board).is_some()
}

fn create_latch(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(Latch::new(spec.latch())?))
}

fn addrlatch_owns(board: u32) -> bool {
    crate::boards::addrlatch::Board::from_code(board).is_some()
}

fn create_addrlatch(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(AddrLatch::new(spec.addrlatch())?))
}

fn create_mmc3(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(Mmc3::new(spec.mmc3())?))
}

fn create_m90(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(M90::new(*spec)?))
}

/// P2-2 (vrc6 pilot): only mapper 24 is owned by the Rust board.  Mapper 26
/// shares the legacy file with 24 but stays on the legacy path (its
/// `is26` scramble / WRAM chip / save buffer are out of scope this round).
fn vrc6_owns(board: u32) -> bool {
    board == 24
}

fn create_vrc6(_spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(Vrc6::new()))
}

/// P3 batch 1 (family F01): boards 62 / 71 / 72 / 75 / 79 / 88+154 / 108 / 120.
fn f01_owns(board: u32) -> bool {
    crate::boards::f01::owns_board(board)
}

fn create_f01(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F01::new(*spec)?))
}

/// P3 batch 1 (F05): mappers 27 / 36 / 41 / 46 / 51 / 53 / 57 / 170.
fn create_f05(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F05::new(*spec)?))
}


/// P3 batch 1 (F15): boards 33 / 48 / 91 / 116 (116 also serves UNIF SL12).
fn f15_owns(board: u32) -> bool {
    crate::boards::f15::owns_board(board)
}

fn create_f15(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F15::new(*spec)?))
}


/// P3 batch 1 F47: mapper 168 only.
fn create_f47(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F47::new(*spec)?))
}


/// P3 batch 1 (F48): mapper 188 (karaoke) is a single-board family.
fn f48_owns(board: u32) -> bool {
    crate::boards::f48::owns_board(board)
}

fn create_f48(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F48::new(*spec)?))
}


/// P3 batch 2 pilot (origF40): mapper 222 is a single-board family.
fn create_f40(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F40::new(*spec)?))
}

/// P3 batch 2 pilot (origF41): mapper 471 is a single-board family.
fn create_f41(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F41::new(*spec)?))
}

/// P3 batch 2 worker B (origF11): boards 28 / 132 / 172 / 173 / 216 / 225 /
/// 255 / 228 (UNIF 22211 reuses the 132 board code).
fn create_f11(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F11::new(*spec)?))
}

/// P3 batch 2 worker B (origF12): boards 31 / 235; UNIF 8157 -> 605,
/// 70in1 -> 606, 70in1B -> 607.
fn create_f12(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F12::new(*spec)?))
}

/// P3 batch 2 worker B (origF14): boards 117 / 183; UNIF TF1201 -> 608.
fn create_f14(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F14::new(*spec)?))
}

/// P3 batch 2 worker A (origF02): boards 151/166/167/206/226/233/230/244/354/600.
fn f02_owns(board: u32) -> bool {
    crate::boards::f02::owns_board(board)
}

fn create_f02(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F02::new(*spec)?))
}

/// P3 batch 2 worker A (origF06): boards 175/193/221/232/234 + UNIF 601/602/603.
fn f06_owns(board: u32) -> bool {
    crate::boards::f06::owns_board(board)
}

fn create_f06(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F06::new(*spec)?))
}

/// P3 batch 2 worker A (origF07): UNIF KS7013B sentinel 604 only.
fn f07_owns(board: u32) -> bool {
    crate::boards::f07::owns_board(board)
}

fn create_f07(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F07::new(*spec)?))
}

/// P3 batch 2 worker D (origF03): eight UNIF-only sentinel boards 617..=624.
fn create_f03(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F03::new(*spec)?))
}

/// P3 batch 2 worker D (origF04): five UNIF-only sentinel boards 625..=629.
fn create_f04(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F04::new(*spec)?))
}

/// P3 batch 2 worker C (origF19): iNES 181 / 185 and UNIF 13in1JY110
/// (board code 609).
fn create_f19(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F19::new(*spec)?))
}

/// P3 batch 2 worker C (origF20): iNES 77 and UNIF Ghostbusters63in1 (board
/// code 610).
fn create_f20(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F20::new(*spec)?))
}

/// P3 batch 2 worker C (origF21): iNES 103 and UNIF KS7030 (board code 611).
fn create_f21(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F21::new(*spec)?))
}

/// P3 batch 2 worker C (origF43): UNIF-only RT-01 (board code 612).
fn create_f43(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F43::new(*spec)?))
}

/// P3 batch 2 worker C (origF44): UNIF-only DREAMTECH01 (board code 613).
fn create_f44(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F44::new(*spec)?))
}

/// P3 batch 2 worker C (origF45): UNIF-only NovelDiamond9999999in1 (board code 614).
fn create_f45(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F45::new(*spec)?))
}

/// P3 batch 2 worker C (origF46): UNIF-only MARIO1-MALEE2 (board code 615).
fn create_f46(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F46::new(*spec)?))
}

/// P3 batch 2 worker C (origF49): UNIF-only SB-2000 (board code 616).
fn create_f49(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(F49::new(*spec)?))
}

/// P3 batch 3 worker A (origH01): iNES 34 / 82 / 99 / 125 / 156 / 177 / 246 and
/// UNIF-only KS7012 (board code 630).
fn create_h01(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H01::new(*spec)?))
}
/// P3 batch 3 worker D (origH11): iNES 68 / UNIF NTBROM (Sunsoft mapper #4).
fn create_h11(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H11::new(*spec)?))
}

/// P3 batch 3 worker D (origH12): the 15 sachen iNES faces (136/149/148/160/
/// 146/145/133/143/150/243/141/138/139/137/147).
fn create_h12(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H12::new(*spec)?))
}

/// P3 batch 3 worker B (origH02): iNES 35 and UNIF SSS-NROM-256 (board code
/// 631).
fn create_h02(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H02::new(*spec)?))
}

/// P3 batch 3 worker B (origH03): iNES 15 and UNIF EDU2000 (board code 632).
fn create_h03(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H03::new(*spec)?))
}

/// P3 batch 3 worker B (origH04): iNES 162 / 163 / 164 (UNIF FS304 shares
/// UNLFS304_Init with 162).
fn create_h04(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H04::new(*spec)?))
}

/// P3 batch 3 worker B (origH05): iNES 112.
fn create_h05(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H05::new(*spec)?))
}


/// P3 batch 3 worker C (origH06): UNIF-only KS7037 / LH10 sentinels 633 / 634.
fn create_h06(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H06::new(*spec)?))
}

/// P3 batch 3 worker C (origH07): iNES 257 (PEC-586).
fn create_h07(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H07::new(*spec)?))
}

/// P3 batch 3 worker C (origH08): iNES 190.
fn create_h08(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H08::new(*spec)?))
}

/// P3 batch 3 worker C (origH09): iNES 32.
fn create_h09(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H09::new(*spec)?))
}

/// P3 batch 3 worker C (origH10): iNES 186.
fn create_h10(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    Ok(Box::new(H10::new(*spec)?))
}



/// The one registration table. Adding a family is one row here.


/// The one registration table. Adding a family is one row here.
pub const FAMILIES: &[Family] = &[
    Family {
        name: "nrom",
        owns: nrom_owns,
        create: create_nrom,
    },
    Family {
        name: "datalatch",
        owns: latch_owns,
        create: create_latch,
    },
    Family {
        name: "addrlatch",
        owns: addrlatch_owns,
        create: create_addrlatch,
    },
    Family {
        name: "mmc3",
        owns: crate::boards::mmc3::owns_board,
        create: create_mmc3,
    },
    Family {
        name: "m90",
        owns: crate::boards::m90::owns_board,
        create: create_m90,
    },
    Family {
        name: "vrc6",
        owns: vrc6_owns,
        create: create_vrc6,
    },
    Family {
        name: "f01",
        owns: f01_owns,
        create: create_f01,
    },
    Family {
        name: "f05",
        owns: crate::boards::f05::owns_board,
        create: create_f05,
    },
    Family {
        name: "f15",
        owns: f15_owns,
        create: create_f15,
    },
    Family {
        name: "f47",
        owns: crate::boards::f47::owns_board,
        create: create_f47,
    },
    Family {
        name: "f48",
        owns: f48_owns,
        create: create_f48,
    },
    Family {
        name: "f40",
        owns: crate::boards::f40::owns_board,
        create: create_f40,
    },
    Family {
        name: "f41",
        owns: crate::boards::f41::owns_board,
        create: create_f41,
    },
    Family {
        name: "f11",
        owns: crate::boards::f11::owns_board,
        create: create_f11,
    },
    Family {
        name: "f12",
        owns: crate::boards::f12::owns_board,
        create: create_f12,
    },
    Family {
        name: "f14",
        owns: crate::boards::f14::owns_board,
        create: create_f14,
    },
    Family {
        name: "f02",
        owns: f02_owns,
        create: create_f02,
    },
    Family {
        name: "f06",
        owns: f06_owns,
        create: create_f06,
    },
    Family {
        name: "f07",
        owns: f07_owns,
        create: create_f07,
    },
    Family {
        name: "f03",
        owns: crate::boards::f03::owns_board,
        create: create_f03,
    },
    Family {
        name: "f04",
        owns: crate::boards::f04::owns_board,
        create: create_f04,
    },
    Family {
        name: "f19",
        owns: crate::boards::f19::owns_board,
        create: create_f19,
    },
    Family {
        name: "f20",
        owns: crate::boards::f20::owns_board,
        create: create_f20,
    },
    Family {
        name: "f21",
        owns: crate::boards::f21::owns_board,
        create: create_f21,
    },
    Family {
        name: "f43",
        owns: crate::boards::f43::owns_board,
        create: create_f43,
    },
    Family {
        name: "f44",
        owns: crate::boards::f44::owns_board,
        create: create_f44,
    },
    Family {
        name: "f45",
        owns: crate::boards::f45::owns_board,
        create: create_f45,
    },
    Family {
        name: "f46",
        owns: crate::boards::f46::owns_board,
        create: create_f46,
    },
    Family {
        name: "f49",
        owns: crate::boards::f49::owns_board,
        create: create_f49,
    },
    Family {
        name: "h01",
        owns: crate::boards::h01::owns_board,
        create: create_h01,
    },
    Family {
        name: "h02",
        owns: crate::boards::h02::owns_board,
        create: create_h02,
    },
    Family {
        name: "h03",
        owns: crate::boards::h03::owns_board,
        create: create_h03,
    },
    Family {
        name: "h04",
        owns: crate::boards::h04::owns_board,
        create: create_h04,
    },
    Family {
        name: "h05",
        owns: crate::boards::h05::owns_board,
        create: create_h05,
    },
    Family {
        name: "h06",
        owns: crate::boards::h06::owns_board,
        create: create_h06,
    },
    Family {
        name: "h07",
        owns: crate::boards::h07::owns_board,
        create: create_h07,
    },
    Family {
        name: "h08",
        owns: crate::boards::h08::owns_board,
        create: create_h08,
    },
    Family {
        name: "h09",
        owns: crate::boards::h09::owns_board,
        create: create_h09,
    },
    Family {
        name: "h10",
        owns: crate::boards::h10::owns_board,
        create: create_h10,
    },
    Family {
        name: "h11",
        owns: crate::boards::h11::owns_board,
        create: create_h11,
    },
    Family {
        name: "h12",
        owns: crate::boards::h12::owns_board,
        create: create_h12,
    },
];

/// Resolve `spec.board` through the table and construct its state machine.
pub fn create_board(spec: &MapperSpec) -> Result<Box<dyn MapperBoard>, MapperError> {
    for family in FAMILIES {
        if (family.owns)(spec.board) {
            return (family.create)(spec);
        }
    }
    Err(MapperError::BadSpec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 2,
            chr_banks_8k: 1,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 0,
            chr_kb: 0,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    #[test]
    fn the_table_registers_the_families_in_order() {
        let names: Vec<&str> = FAMILIES.iter().map(|f| f.name).collect();
        assert_eq!(
            names,
            vec!["nrom", "datalatch", "addrlatch", "mmc3", "m90", "vrc6", "f01", "f05", "f15", "f47", "f48", "f40", "f41", "f11", "f12", "f14", "f02", "f06", "f07", "f03", "f04", "f19", "f20", "f21", "f43", "f44", "f45", "f46", "f49", "h01", "h02", "h03", "h04", "h05", "h06", "h07", "h08", "h09", "h10", "h11", "h12"]
        );
        // P3 batch 3 worker A: h01 owns iNES 34 / 82 / 99 / 125 / 156 / 177 /
        // 246 and the UNIF KS7012 sentinel 630.  Looked up by name so the
        // check does not depend on the table position.
        let h01 = FAMILIES
            .iter()
            .find(|f| f.name == "h01")
            .expect("the family table must register h01");
        for board in [34u32, 82, 99, 125, 156, 177, 246, 630] {
            assert!((h01.owns)(board), "h01 must own board {board}");
        }
        for board in [0u32, 2, 26, 33, 58, 629, 631] {
            assert!(!(h01.owns)(board), "h01 must not own board {board}");
        }
        // P3 batch 3 worker D: h11 owns iNES 68 / UNIF NTBROM (Sunsoft #4) and
        // h12 owns the 15 sachen iNES faces.  Looked up by name so the check
        // does not depend on the table position.
        let h11 = FAMILIES
            .iter()
            .find(|f| f.name == "h11")
            .expect("the family table must register h11");
        assert!((h11.owns)(68));
        for board in [0u32, 67, 69] {
            assert!(!(h11.owns)(board), "h11 must not own board {board}");
        }
        let h12 = FAMILIES
            .iter()
            .find(|f| f.name == "h12")
            .expect("the family table must register h12");
        for board in [133u32, 136, 137, 138, 139, 141, 143, 145, 146, 147, 148, 149, 150, 160, 243] {
            assert!((h12.owns)(board), "h12 must own board {board}");
        }
        for board in [0u32, 68, 132, 144] {
            assert!(!(h12.owns)(board), "h12 must not own board {board}");
        }
        assert!((FAMILIES[0].owns)(0));
        assert!(!(FAMILIES[0].owns)(2));
        assert!((FAMILIES[1].owns)(2));
        assert!(!(FAMILIES[1].owns)(0));
        assert!((FAMILIES[2].owns)(58));
        assert!(!(FAMILIES[2].owns)(2));
        assert!((FAMILIES[3].owns)(4));
        assert!((FAMILIES[3].owns)(165));
        assert!((FAMILIES[3].owns)(134));
        assert!(!(FAMILIES[3].owns)(58));
        assert!((FAMILIES[4].owns)(90));
        assert!(!(FAMILIES[4].owns)(58));
        assert!(!(FAMILIES[4].owns)(209));
        assert!(!(FAMILIES[4].owns)(211));
        // P2-2: vrc6 owns mapper 24 only; mapper 26 stays on the legacy path.
        assert!((FAMILIES[5].owns)(24));
        assert!(!(FAMILIES[5].owns)(26));
        assert!(!(FAMILIES[5].owns)(0));
        assert!(!(FAMILIES[5].owns)(58));
        // P3 batch 1: F01 owns 62 / 71 / 72 / 75 / 79 / 88+154 / 108 / 120.
        for board in [62u32, 71, 72, 75, 79, 88, 154, 108, 120] {
            assert!((FAMILIES[6].owns)(board), "F01 must own board {board}");
        }
        assert!(!(FAMILIES[6].owns)(0));
        assert!(!(FAMILIES[6].owns)(2));
        assert!(!(FAMILIES[6].owns)(58));
        assert!(!(FAMILIES[6].owns)(90));
        assert!(!(FAMILIES[6].owns)(121));
        // P3 batch 1: F05 owns 27 / 36 / 41 / 46 / 51 / 53 / 57 / 170.
        for b in [27u32, 36, 41, 46, 51, 53, 57, 170] {
            assert!((FAMILIES[7].owns)(b), "F05 must own board {b}");
        }
        assert!(!(FAMILIES[7].owns)(0));
        assert!(!(FAMILIES[7].owns)(24));
        assert!(!(FAMILIES[7].owns)(90));
        // P3 batch 1: F15 owns 33 / 48 / 91 / 116 only.
        for b in [33u32, 48, 91, 116] {
            assert!((FAMILIES[8].owns)(b));
        }
        assert!(!(FAMILIES[8].owns)(0));
        assert!(!(FAMILIES[8].owns)(58));
        assert!(!(FAMILIES[8].owns)(90));
        assert!(!(FAMILIES[8].owns)(117));
        // P3 batch 1 F47: mapper 168 only.
        assert!((FAMILIES[9].owns)(168));
        assert!(!(FAMILIES[9].owns)(167));
        assert!(!(FAMILIES[9].owns)(0));
        assert!(!(FAMILIES[9].owns)(90));
        // P3 batch 1 F48: mapper 188 only.
        assert!((FAMILIES[10].owns)(188));
        assert!(!(FAMILIES[10].owns)(0));
        assert!(!(FAMILIES[10].owns)(58));
        assert!(!(FAMILIES[10].owns)(90));
        assert!(!(FAMILIES[10].owns)(187));
        assert!(!(FAMILIES[10].owns)(189));
        // P3 batch 2 pilot (origF40): mapper 222 only.
        assert!((FAMILIES[11].owns)(222));
        assert!(!(FAMILIES[11].owns)(0));
        assert!(!(FAMILIES[11].owns)(221));
        assert!(!(FAMILIES[11].owns)(471));
        // P3 batch 2 pilot (origF41): mapper 471 only.
        assert!((FAMILIES[12].owns)(471));
        assert!(!(FAMILIES[12].owns)(0));
        assert!(!(FAMILIES[12].owns)(222));
        assert!(!(FAMILIES[12].owns)(470));
        // P3 batch 2 worker B (origF11): 28 / 132 / 172 / 173 / 216 / 225 /
        // 255 / 228.
        for board in [28u32, 132, 172, 173, 216, 225, 255, 228] {
            assert!((FAMILIES[13].owns)(board), "F11 must own board {board}");
        }
        assert!(!(FAMILIES[13].owns)(0));
        assert!(!(FAMILIES[13].owns)(31));
        assert!(!(FAMILIES[13].owns)(117));
        assert!(!(FAMILIES[13].owns)(471));
        // P3 batch 2 worker B (origF12): 31 / 235 / 605 / 606 / 607.
        for board in [31u32, 235, 605, 606, 607] {
            assert!((FAMILIES[14].owns)(board), "F12 must own board {board}");
        }
        assert!(!(FAMILIES[14].owns)(0));
        assert!(!(FAMILIES[14].owns)(28));
        assert!(!(FAMILIES[14].owns)(117));
        assert!(!(FAMILIES[14].owns)(222));
        // P3 batch 2 worker B (origF14): 117 / 183 / 608 (UNIF TF1201).
        for board in [117u32, 183, 608] {
            assert!((FAMILIES[15].owns)(board), "F14 must own board {board}");
        }
        assert!(!(FAMILIES[15].owns)(0));
        assert!(!(FAMILIES[15].owns)(31));
        assert!(!(FAMILIES[15].owns)(235));
        assert!(!(FAMILIES[15].owns)(222));
        assert!(!(FAMILIES[15].owns)(605));
        // P3 batch 2 worker A (origF02): boards 151/166/167/206/226/233/230/244/354/600.
        for b in [151u32, 166, 167, 206, 226, 233, 230, 244, 354, 600] {
            assert!((FAMILIES[16].owns)(b), "F02 must own board {b}");
        }
        assert!(!(FAMILIES[16].owns)(0));
        assert!(!(FAMILIES[16].owns)(150));
        assert!(!(FAMILIES[16].owns)(601));
        // P3 batch 2 worker A (origF06): boards 175/193/221/232/234 + UNIF 601/602/603.
        for b in [175u32, 193, 221, 232, 234, 601, 602, 603] {
            assert!((FAMILIES[17].owns)(b), "F06 must own board {b}");
        }
        assert!(!(FAMILIES[17].owns)(0));
        assert!(!(FAMILIES[17].owns)(174));
        assert!(!(FAMILIES[17].owns)(604));
        // P3 batch 2 worker A (origF07): UNIF KS7013B sentinel 604 only.
        assert!((FAMILIES[18].owns)(604));
        assert!(!(FAMILIES[18].owns)(0));
        assert!(!(FAMILIES[18].owns)(603));
        assert!(!(FAMILIES[18].owns)(605));
        // P3 batch 2 worker D (origF04): 625..=629 only.
        for b in 625u32..=629 {
            assert!((FAMILIES[20].owns)(b), "F04 must own board {b}");
        }
        assert!(!(FAMILIES[20].owns)(624));
        assert!(!(FAMILIES[20].owns)(0));
        assert!(!(FAMILIES[20].owns)(222));
        // P3 batch 2 worker C (origF19): iNES 181 / 185 + UNIF 13in1JY110 (609).
        for b in [181u32, 185, 609] {
            assert!((FAMILIES[21].owns)(b), "F19 must own board {b}");
        }
        assert!(!(FAMILIES[21].owns)(0));
        assert!(!(FAMILIES[21].owns)(180));
        assert!(!(FAMILIES[21].owns)(610));
        // P3 batch 2 worker C (origF20): iNES 77 + UNIF Ghostbusters63in1 (610).
        for b in [77u32, 610] {
            assert!((FAMILIES[22].owns)(b), "F20 must own board {b}");
        }
        assert!(!(FAMILIES[22].owns)(0));
        assert!(!(FAMILIES[22].owns)(78));
        assert!(!(FAMILIES[22].owns)(609));
        // P3 batch 2 worker C (origF21): iNES 103 + UNIF KS7030 (611).
        for b in [103u32, 611] {
            assert!((FAMILIES[23].owns)(b), "F21 must own board {b}");
        }
        assert!(!(FAMILIES[23].owns)(0));
        assert!(!(FAMILIES[23].owns)(102));
        assert!(!(FAMILIES[23].owns)(610));
        // P3 batch 2 worker C (origF43): UNIF-only RT-01 (612).
        assert!((FAMILIES[24].owns)(612));
        assert!(!(FAMILIES[24].owns)(0));
        assert!(!(FAMILIES[24].owns)(611));
        assert!(!(FAMILIES[24].owns)(613));
        // P3 batch 2 worker C (origF44): UNIF-only DREAMTECH01 (613).
        assert!((FAMILIES[25].owns)(613));
        assert!(!(FAMILIES[25].owns)(0));
        assert!(!(FAMILIES[25].owns)(612));
        assert!(!(FAMILIES[25].owns)(614));
        // P3 batch 2 worker C (origF45): UNIF-only NovelDiamond9999999in1 (614).
        assert!((FAMILIES[26].owns)(614));
        assert!(!(FAMILIES[26].owns)(0));
        assert!(!(FAMILIES[26].owns)(613));
        assert!(!(FAMILIES[26].owns)(615));
        // P3 batch 2 worker C (origF46): UNIF-only MARIO1-MALEE2 (615).
        assert!((FAMILIES[27].owns)(615));
        assert!(!(FAMILIES[27].owns)(0));
        assert!(!(FAMILIES[27].owns)(614));
        assert!(!(FAMILIES[27].owns)(616));
        // P3 batch 2 worker C (origF49): UNIF-only SB-2000 (616).
        assert!((FAMILIES[28].owns)(616));
        assert!(!(FAMILIES[28].owns)(0));
        assert!(!(FAMILIES[28].owns)(615));
        assert!(!(FAMILIES[28].owns)(617));

        // P3 batch 3 worker C (origH06..H10): look the rows up by name so
        // the assertions never depend on table indices.
        let row = |name: &str| FAMILIES
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("missing family row {name}"));
        // origH06: UNIF-only KS7037 (633) / LH10 (634).
        for b in [633u32, 634] {
            assert!((row("h06").owns)(b), "H06 must own board {b}");
        }
        assert!(!(row("h06").owns)(0));
        assert!(!(row("h06").owns)(632));
        assert!(!(row("h06").owns)(635));
        // origH07: iNES 257 (PEC-586).
        assert!((row("h07").owns)(257));
        assert!(!(row("h07").owns)(0));
        assert!(!(row("h07").owns)(256));
        assert!(!(row("h07").owns)(258));
        // origH08: iNES 190.
        assert!((row("h08").owns)(190));
        assert!(!(row("h08").owns)(0));
        assert!(!(row("h08").owns)(189));
        assert!(!(row("h08").owns)(191));
        // origH09: iNES 32.
        assert!((row("h09").owns)(32));
        assert!(!(row("h09").owns)(0));
        assert!(!(row("h09").owns)(31));
        assert!(!(row("h09").owns)(33));
        // origH10: iNES 186.
        assert!((row("h10").owns)(186));
        assert!(!(row("h10").owns)(0));
        assert!(!(row("h10").owns)(185));
        assert!(!(row("h10").owns)(187));

        // P3 batch 3 worker B (origH02..origH05): looked up by name so that
        // appending more rows never shifts these assertions.
        let by_name = |n: &str| FAMILIES.iter().find(|f| f.name == n).unwrap();
        for b in [35u32, 631] {
            assert!((by_name("h02").owns)(b), "H02 must own board {b}");
        }
        for b in [0u32, 15, 36, 630, 632] {
            assert!(!(by_name("h02").owns)(b), "H02 must not own board {b}");
        }
        for b in [15u32, 632] {
            assert!((by_name("h03").owns)(b), "H03 must own board {b}");
        }
        for b in [0u32, 14, 16, 35, 631, 633] {
            assert!(!(by_name("h03").owns)(b), "H03 must not own board {b}");
        }
        for b in [162u32, 163, 164] {
            assert!((by_name("h04").owns)(b), "H04 must own board {b}");
        }
        for b in [0u32, 161, 165, 631, 632] {
            assert!(!(by_name("h04").owns)(b), "H04 must not own board {b}");
        }
        assert!((by_name("h05").owns)(112));
        for b in [0u32, 111, 113, 15, 35] {
            assert!(!(by_name("h05").owns)(b), "H05 must not own board {b}");
        }
    }

    #[test]
    fn create_dispatches_each_family_through_the_table() {
        let nrom = create_board(&spec(0)).unwrap();
        assert_eq!(nrom.state_len(), crate::state::SNAPSHOT_LEN);
        let latch = create_board(&spec(2)).unwrap();
        assert_eq!(latch.state_len(), crate::boards::latch::STATE_LEN);
        let addr = create_board(&spec(58)).unwrap();
        assert_eq!(addr.state_len(), crate::boards::addrlatch::STATE_LEN);
        let m90 = create_board(&spec(90)).unwrap();
        assert_eq!(m90.state_len(), crate::boards::m90::STATE_LEN);
        let vrc6 = create_board(&spec(24)).unwrap();
        assert_eq!(vrc6.state_len(), crate::boards::vrc6::STATE_LEN);
        assert_eq!(vrc6.state_len(), 28);
        let mut f05 = create_board(&spec(53)).unwrap();
        assert_eq!(f05.state_len(), crate::boards::f05::STATE_LEN);
        assert_eq!(f05.state_len(), 16);
        assert!(f05.cells_mut().is_some());
        // mapper 26 is not claimed by any family (legacy keeps it).
        assert_eq!(create_board(&spec(26)).err(), Some(MapperError::BadSpec));
        for board in [62u32, 71, 72, 75, 79, 88, 154, 108, 120] {
            let f = create_board(&spec(board)).unwrap();
            assert_eq!(f.state_len(), crate::boards::f01::STATE_LEN, "board {board}");
        }
        for b in [33u32, 48, 91, 116] {
            let f15 = create_board(&spec(b)).unwrap();
            assert_eq!(f15.state_len(), crate::boards::f15::STATE_LEN);
        }
        let f47 = create_board(&spec(168)).unwrap();
        assert_eq!(f47.state_len(), crate::boards::f47::STATE_LEN);
        let f48 = create_board(&spec(188)).unwrap();
        assert_eq!(f48.state_len(), crate::boards::f48::STATE_LEN);
        assert_eq!(f48.state_len(), 16);
        let f40 = create_board(&spec(222)).unwrap();
        assert_eq!(f40.state_len(), crate::boards::f40::STATE_LEN);
        assert_eq!(f40.state_len(), 16);
        let mut f40 = f40;
        assert!(f40.cells_mut().is_some());
        let f41 = create_board(&spec(471)).unwrap();
        assert_eq!(f41.state_len(), crate::boards::f41::STATE_LEN);
        assert_eq!(f41.state_len(), 16);
        let mut f41 = f41;
        assert!(f41.cells_mut().is_some());
        for board in [28u32, 132, 172, 173, 216, 225, 255, 228] {
            let f11 = create_board(&spec(board)).unwrap();
            assert_eq!(f11.state_len(), crate::boards::f11::STATE_LEN, "board {board}");
            assert_eq!(f11.state_len(), 16);
            let mut f11 = f11;
            assert!(f11.cells_mut().is_some(), "board {board} cells");
        }
        for board in [31u32, 235, 605, 606, 607] {
            let f12 = create_board(&spec(board)).unwrap();
            assert_eq!(f12.state_len(), crate::boards::f12::STATE_LEN, "board {board}");
            assert_eq!(f12.state_len(), 16);
            let mut f12 = f12;
            assert!(f12.cells_mut().is_some(), "board {board} cells");
        }
        for board in [117u32, 183, 608] {
            let f14 = create_board(&spec(board)).unwrap();
            assert_eq!(f14.state_len(), crate::boards::f14::STATE_LEN, "board {board}");
            assert_eq!(f14.state_len(), 16);
            let mut f14 = f14;
            assert!(f14.cells_mut().is_some(), "board {board} cells");
        }
        for board in [151u32, 166, 167, 206, 226, 233, 230, 244, 354, 600] {
            let mut f02 = create_board(&spec(board)).unwrap();
            assert_eq!(
                f02.state_len(),
                crate::boards::f02::STATE_LEN,
                "board {board}"
            );
            assert_eq!(f02.state_len(), 16);
            assert!(f02.cells_mut().is_some());
        }
        for board in [175u32, 193, 221, 232, 234, 601, 602, 603] {
            let mut f06 = create_board(&spec(board)).unwrap();
            assert_eq!(
                f06.state_len(),
                crate::boards::f06::STATE_LEN,
                "board {board}"
            );
            assert_eq!(f06.state_len(), 16);
            assert!(f06.cells_mut().is_some());
        }
        let mut f07 = create_board(&spec(604)).unwrap();
        assert_eq!(f07.state_len(), crate::boards::f07::STATE_LEN);
        assert_eq!(f07.state_len(), 16);
        assert!(f07.cells_mut().is_some());
        for b in 625u32..=629 {
            let f04 = create_board(&spec(b)).unwrap();
            assert_eq!(f04.state_len(), crate::boards::f04::STATE_LEN, "board {b}");
        }

        for b in [181u32, 185, 609] {
            let f19 = create_board(&spec(b)).unwrap();
            assert_eq!(f19.state_len(), crate::boards::f19::STATE_LEN, "board {b}");
            assert_eq!(f19.state_len(), 16);
            let mut f19 = f19;
            assert!(f19.cells_mut().is_some());
        }
        for b in [77u32, 610] {
            let f20 = create_board(&spec(b)).unwrap();
            assert_eq!(f20.state_len(), crate::boards::f20::STATE_LEN, "board {b}");
            assert_eq!(f20.state_len(), 16);
            let mut f20 = f20;
            assert!(f20.cells_mut().is_some());
        }
        for b in [103u32, 611] {
            let f21 = create_board(&spec(b)).unwrap();
            assert_eq!(f21.state_len(), crate::boards::f21::STATE_LEN, "board {b}");
            assert_eq!(f21.state_len(), 16);
            let mut f21 = f21;
            assert!(f21.cells_mut().is_some());
        }
        let f43 = create_board(&spec(612)).unwrap();
        assert_eq!(f43.state_len(), crate::boards::f43::STATE_LEN);
        assert_eq!(f43.state_len(), 16);
        let mut f43 = f43;
        assert!(f43.cells_mut().is_some());
        let f44 = create_board(&spec(613)).unwrap();
        assert_eq!(f44.state_len(), crate::boards::f44::STATE_LEN);
        assert_eq!(f44.state_len(), 16);
        let mut f44 = f44;
        assert!(f44.cells_mut().is_some());
        let f45 = create_board(&spec(614)).unwrap();
        assert_eq!(f45.state_len(), crate::boards::f45::STATE_LEN);
        assert_eq!(f45.state_len(), 16);
        let mut f45 = f45;
        assert!(f45.cells_mut().is_some());
        let f46 = create_board(&spec(615)).unwrap();
        assert_eq!(f46.state_len(), crate::boards::f46::STATE_LEN);
        assert_eq!(f46.state_len(), 16);
        let mut f46 = f46;
        assert!(f46.cells_mut().is_some());
        let f49 = create_board(&spec(616)).unwrap();
        assert_eq!(f49.state_len(), crate::boards::f49::STATE_LEN);
        assert_eq!(f49.state_len(), 16);
        let mut f49 = f49;
        assert!(f49.cells_mut().is_some());
        // P3 batch 3 worker C (origH06): UNIF-only 633 / 634.
        for b in [633u32, 634] {
            let h06 = create_board(&spec(b)).unwrap();
            assert_eq!(h06.state_len(), crate::boards::h06::STATE_LEN, "board {b}");
            assert_eq!(h06.state_len(), 16);
            let mut h06 = h06;
            assert!(h06.cells_mut().is_some());
        }
        // P3 batch 3 worker C (origH07): iNES 257.
        let h07 = create_board(&spec(257)).unwrap();
        assert_eq!(h07.state_len(), crate::boards::h07::STATE_LEN);
        assert_eq!(h07.state_len(), 16);
        let mut h07 = h07;
        assert!(h07.cells_mut().is_some());
        // P3 batch 3 worker C (origH08): iNES 190.
        let h08 = create_board(&spec(190)).unwrap();
        assert_eq!(h08.state_len(), crate::boards::h08::STATE_LEN);
        assert_eq!(h08.state_len(), 16);
        let mut h08 = h08;
        assert!(h08.cells_mut().is_some());
        // P3 batch 3 worker C (origH09): iNES 32.
        let h09 = create_board(&spec(32)).unwrap();
        assert_eq!(h09.state_len(), crate::boards::h09::STATE_LEN);
        assert_eq!(h09.state_len(), 16);
        let mut h09 = h09;
        assert!(h09.cells_mut().is_some());
        // P3 batch 3 worker C (origH10): iNES 186.
        let h10 = create_board(&spec(186)).unwrap();
        assert_eq!(h10.state_len(), crate::boards::h10::STATE_LEN);
        assert_eq!(h10.state_len(), 16);
        let mut h10 = h10;
        assert!(h10.cells_mut().is_some());
        // P3 batch 3 worker B (origH02..origH05).
        for b in [35u32, 631] {
            let mut h = create_board(&spec(b)).unwrap();
            assert_eq!(h.state_len(), crate::boards::h02::STATE_LEN, "board {b}");
            assert!(h.cells_mut().is_some(), "board {b} cells");
        }
        for b in [15u32, 632] {
            let mut h = create_board(&spec(b)).unwrap();
            assert_eq!(h.state_len(), crate::boards::h03::STATE_LEN, "board {b}");
            assert!(h.cells_mut().is_some(), "board {b} cells");
        }
        for b in [162u32, 163, 164] {
            let mut h = create_board(&spec(b)).unwrap();
            assert_eq!(h.state_len(), crate::boards::h04::STATE_LEN, "board {b}");
            assert!(h.cells_mut().is_some(), "board {b} cells");
        }
        let mut h112 = create_board(&spec(112)).unwrap();
        assert_eq!(h112.state_len(), crate::boards::h05::STATE_LEN);
        assert!(h112.cells_mut().is_some());
    }

    #[test]
    fn an_unclaimed_board_is_a_bad_spec() {
        // Mapper 26 is not claimed by any family (legacy keeps it; see the
        // VRC6 split above).  Board 99 belongs to origH01 (h01) since the P3
        // batch 3 migration, so it cannot serve as the unclaimed board here.
        assert_eq!(create_board(&spec(26)).err(), Some(MapperError::BadSpec));
        // NROM still validates its own spec (zero PRG banks).
        let mut s = spec(0);
        s.prg_banks_16k = 0;
        assert_eq!(create_board(&s).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn default_event_and_begin_are_empty_plans() {
        for board in [0u32, 2, 58] {
            let mut b = create_board(&spec(board)).unwrap();
            let mut plan = Plan::new();
            plan.len = 3;
            b.event(crate::events::EVENT_HBLANK, 100, 100, &mut plan)
                .unwrap();
            assert_eq!(plan.len, 0, "board {board} event plan is empty");
            plan.len = 3;
            b.begin(&mut plan).unwrap();
            assert_eq!(plan.len, 0, "board {board} begin plan is empty");
        }
        // The default reset/resync are empty; the families that implement
        // them (addrlatch reset, latch/addrlatch resync) still emit plans.
        let mut nrom = create_board(&spec(0)).unwrap();
        let mut plan = Plan::new();
        plan.len = 2;
        nrom.reset(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "NROM reset plan is empty");
        plan.len = 2;
        nrom.resync(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "NROM resync plan is empty");
        let mut latch = create_board(&spec(2)).unwrap();
        plan.len = 2;
        latch.reset(&mut plan).unwrap();
        assert_eq!(plan.len, 0, "datalatch reset plan is empty");
    }

    #[test]
    fn meta_reports_the_existing_family_fields() {
        let mut n = create_board(&spec(0)).unwrap();
        let mn = n.meta();
        assert!(mn.wram_enabled);
        assert_eq!(mn.wram_len, 8192);
        assert_eq!(mn.latche_len, 0);
        assert!(mn.latche_ptr.is_null());
        assert!(!mn.bus_conflict);

        let mut l = create_board(&spec(2)).unwrap();
        let ml = l.meta();
        assert_eq!(ml.latche_len, 1);
        assert!(!ml.latche_ptr.is_null());
        assert_eq!(ml.mapper_number, 2);

        let mut a = create_board(&spec(58)).unwrap();
        let ma = a.meta();
        assert_eq!(ma.latche_len, 2);
        assert!(!ma.latche_ptr.is_null());
        assert_eq!(ma.mapper_number, 58);
    }

    #[test]
    fn no_existing_family_reports_cells() {
        for board in [0u32, 2, 58] {
            let mut b = create_board(&spec(board)).unwrap();
            assert!(b.cells_mut().is_none(), "board {board} has no cells");
        }
    }
}
