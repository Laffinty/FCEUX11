/* FCE Ultra - NES/Famicom Emulator
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 2 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program; if not, write to the Free Software
 * Foundation, Inc., 51 Franklin Street, Fifth Floor, Boston, MA  02110-1301  USA
 */
// mapper_rust_bridge.h — shared C++ side of the Rust mapper bridges.
//
// MMC3 framework expansion P1 (rev 5) extracted the ~60% of the three family
// bridges (mapper 0, datalatch, addrlatch) that was the same template into
// this file: live-context lifetime, MapperSpec fill, create failure handling
// + the init-failure probe, the executor Env, phase thunks, snapshot
// wrapping, and the generic ex-state cells registration helper.
//
// Each family bridge keeps its own static BridgeState and its own handler
// tables / engine registration order; only the template lives here.
#ifndef FCEUX11_MAPPER_RUST_BRIDGE_H
#define FCEUX11_MAPPER_RUST_BRIDGE_H

#include <cstddef>
#include <cstdint>
#include <vector>

#include "rust/fceux11_rust.h"
#include "mapper_rust_exec.h"
#include "expansion_audio.h"    // ExpansionAudio (rev 6 audio adapter)

struct CartInfo;

namespace fceu11 {
namespace mapper_bridge {

// One bridge's live Rust context and the fields it hands to the engine.
// A family bridge owns one static instance; its lifetime mirrors legacy
// (the previous context is released at the next init of the SAME family).
struct BridgeState {
    MapperCtx* ctx = nullptr;
    uint8_t* wram = nullptr;
    uint32_t wram_len = 0;
    uint8_t* latche = nullptr;
    uint32_t latche_len = 0;
    uint8_t* dipswitch = nullptr;
    // P1-4: the context's state-cell table, so make_env can hand it to the
    // executor (memory source ids 1+k name cell k).  Borrowed from the
    // context; cleared by release().
    const MapperCell* cells = nullptr;
    uint32_t cell_count = 0;
    bool bus_conflict = false;
    // Diagnostics read by mapper_last_plan_len() / mapper_last_plan_errors().
    // Deliberately not cleared by release(), matching the legacy statics.
    int last_plan_len = 0;
    int last_plan_errors = 0;
};

// Fill the fields every existing family bridge fills from CartInfo. The
// caller sets any family-specific fields (NROM's bank counts) afterwards.
MapperSpec make_spec(uint32_t board, const CartInfo* info) noexcept;

// Release the live context and reset the per-context fields. Does not free
// the context at Close time — that is the legacy parity decision; the next
// init releases the previous context here.
void release(BridgeState& s) noexcept;

// Run the init-failure probe, call fceux11_mapper_create, and copy the
// context hand-off into s. Returns false (and sets the shared failure flag)
// on failure; *out_init is zeroed before the call.
bool create_context(BridgeState& s, const MapperSpec& spec, const char* log_name,
                    MapperInit* out_init) noexcept;

// Build the shared executor Env for one call.
mapper_exec::Env make_env(BridgeState& s, const char* tag,
                          const mapper_exec::ReadHandlerEntry* reads, size_t n_reads,
                          const mapper_exec::WriteHandlerEntry* writes,
                          size_t n_writes) noexcept;

// Phase thunks shared by every bridge. A missing context or a non-zero ABI
// return sets the shared init-failure flag (never silently continues).
void apply_power(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept;
void apply_reset(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept;
void apply_resync(BridgeState& s, const char* log_name,
                  const mapper_exec::Env& env) noexcept;
// Returns false when the begin phase failed (the caller aborts its init).
bool apply_begin(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept;

// Snapshot wrappers. exact refuses any length other than `len`; up_to
// accepts 0 < n <= cap (the datalatch family's 16/17-byte shapes). An empty
// body (not a short one) is returned on failure.
std::vector<uint8_t> snapshot_exact(BridgeState& s, const char* log_name,
                                    uint32_t len) noexcept;
std::vector<uint8_t> snapshot_up_to(BridgeState& s, const char* log_name,
                                    uint32_t cap) noexcept;

// Register the per-context cells (P1-b) as ex-state chunks, in array order:
// `AddExState(cell.ptr, cell.len, 0, cell.tag)`. Null cells register
// nothing; a cell_count above FCEUX11_MAPPER_MAX_CELLS is a hard error that
// sets the shared failure flag.
void register_cells(const MapperInit& init) noexcept;

// Owner of the engine's timer / PPU hook slots (P1-d). The Rust side never
// installs or calls hooks: C++ installs the forwarding thunk here and nulls
// the slot on close.
struct HookHolder {
    void (*hb)(void) = nullptr;
    void (*hb2)(void) = nullptr;   // P1-3: the second per-scanline slot (GameHBIRQHook2)
    void (*ppu)(uint32_t) = nullptr;

    void install_hb(void (*fn)(void)) noexcept;
    // P1-3: the second per-scanline hook slot.  Only mapper 90's SLWrap uses
    // GameHBIRQHook2; it is a separate slot and must not be merged into hb.
    void install_hb2(void (*fn)(void)) noexcept;
    void install_ppu(void (*fn)(uint32_t)) noexcept;
    // Null every slot this holder installed and forget the pointers.
    void release() noexcept;
};

// Per-instruction CPU tick (ABI rev 6, P1-1).  Calls the Rust tick entry with
// the live context and executes the IRQ decision -- Rust decides, C++ executes
// (invariant 1).  Pure by construction: the only effect is the conditional
// X6502_IRQBegin(FCEU_IQEXT); no plan, no allocation, no bus access, no
// callback (guard G13).  Returns the raw tick result:
//   FCEUX11_MAPPER_TICK_RESULT_NO_IRQ (0)          -> nothing to do
//   FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL (1)    -> the IRQ line was asserted
//   negative                                       -> hard error, caller decides
// A bridge with no live context returns 0 (nothing to tick).
int tick(BridgeState& s, uint32_t cycles) noexcept;

// Thin C++ adapter for the six rev-6 expansion-audio entries (P1-2).  It
// implements the engine's ExpansionAudio surface by forwarding to the Rust
// entries with the engine's own frame buffers (the symbol names below are
// spelled without a call parenthesis on purpose: the rev-6 call-site guard
// scans the C++ tree for calls to these entries).
//
//   fill(count)      -> fceux11_mapper_audio_fill    args: ctx, end, Wave
//   hi_fill()        -> fceux11_mapper_audio_hi_fill args: ctx, SOUNDTS, WaveHi
//   neo_fill(w, c)   -> fceux11_mapper_audio_neo_fill args: ctx, c, w
//   hi_sync(ts)      -> fceux11_mapper_audio_hi_sync args: ctx, ts
//   region_changed() -> fceux11_mapper_audio_region_changed args: ctx
//   kill()           -> fceux11_mapper_audio_kill    args: ctx
//
// Both buffer entries FIRST forward the engine's two time bases through the
// additive rev-7 clock entry (fceux11_mapper_audio_set_clock, args: ctx,
// soundtsinc, nesincsize).  It has to happen here and not in
// region_changed(): sound.cpp's SetSoundVariables calls
// FCEU11_ExpRegionChanged BEFORE it computes soundtsinc / nesincsize
// (sound.cpp:1749-1762), so a region_changed call could only ever see the
// previous numbers.
//
// LQ: end = (SOUNDTS << 16) / soundtsinc -- the frame's 16.16 sample-end
// position the legacy chips compute from the globals themselves.  The Rust
// board cannot read globals, so the adapter computes it and passes it as
// count (the slice length).  The legacy fill(count) argument (the 4-bit
// sub-sample residual, end & 0xF) is ignored here: the Rust board derives
// the residual from the slice length itself (P2-0 D1 ruling).
//
// HQ: the domain is cycles.  hi_fill() passes SOUNDTS -- the legacy
// do_sqv_hq / do_sawv_hq loop bound and cvbc end value -- NOT end; hi_sync
// passes ts ((=) left) verbatim, also in the cycle domain.
//
// With no live context every method is a no-op.
class RustExpansionAudio final : public ExpansionAudio {
public:
    explicit RustExpansionAudio(BridgeState& s) noexcept : s_(s) {}
    void fill(int32_t count) override;
    void hi_fill() override;
    void hi_sync(int32_t ts) override;
    void region_changed() override;
    void kill() override;
    void neo_fill(int32_t* wave, int32_t count) override;

private:
    BridgeState& s_;
};

// Post-write audio refresh (P2-2, vrc6): an audio board's write-handler
// thunk calls this after forwarding a write to an audio register, replicating
// legacy VRC6SW -> run_sfun (synthesise up to the current position right
// away).  It uses the same LQ/HQ entry the frame-end adapter uses: LQ fills
// to engine_audio_end() into Wave, HQ fills to SOUNDTS into WaveHi.  No-op
// with no live context or when FSettings.SndRate == 0 (legacy ran no sfun
// while the sound was off).  The clock is refreshed first, like fill().
void audio_flush_after_write(BridgeState& s) noexcept;

// Execute the IRQ decision of one tick result (invariant 1: Rust decides,
// C++ executes).  Exposed so the P1-1 test can drive the asserting leg before
// the first real tick board exists; tick() calls it for every result.
void apply_tick_result(int rc) noexcept;

}  // namespace mapper_bridge
}  // namespace fceu11

#endif  // FCEUX11_MAPPER_RUST_BRIDGE_H
