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
// mapper_vrc6_rust.cpp — mapper 24 (Konami VRC6) on the Rust backend (P2-2).
//
// What lives in Rust (src/rust/crates/fceux11-mapper/src/boards/vrc6.rs):
// the bank registers / mirror / IRQ state (11 ex-state cells in legacy
// registration order), the write handler (VRC6Write + VRC6SW), the CPU tick
// (VRC6IRQHook), the two-pulse + saw synthesis in both the LQ and the HQ
// domains, and the 28-byte mapper-state body.
//
// What stays here: the engine registration (cells -> AddExState, the IRQ hook
// slot, the expansion-audio adapter) and the write thunk, because those are
// engine APIs Rust cannot call.
//
// Parity notes:
//   * The write thunk replicates legacy VRC6SW -> run_sfun: after an
//     audio-register write (raw address $9000-$B002, masked address in the
//     $9000-$9002 / $A000-$A002 / $B000-$B002 windows) the adapter refreshes
//     audio up to the current position with audio_flush_after_write().
//     Mapping writes ($8000, $B003, $C000, $D000-$E003, $F000-$F002) do NOT
//     refresh audio, exactly like legacy (no run_sfun there).
//   * The tick hook follows legacy VRC6IRQHook: per-instruction map IRQ hook,
//     Rust counts and decides, C++ executes X6502_IRQBegin(FCEU_IQEXT) in
//     mapper_bridge::tick (invariant 1).
//   * on_close() nulls the map IRQ hook, like legacy Vrc6Cart::on_close; the
//     Rust context is released at the next init (mapper_bridge::release),
//     mirroring legacy's static lifetime.

#include "mapper_vrc6_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "apu.h"                 // Apu::set_exp_sound
#include "cpu.h"                 // g_cpu (set_map_irq_hook)
#include "sound.h"               // EXPSOUND / GameExpSound / Wave / WaveHi
#include "rust/fceux11_rust.h"   // fceux11_mapper_*

namespace {

// The live Rust context and the fields the engine sees.  Owned here: Rust
// allocated it, we free it — at the NEXT init, mirroring legacy.
fceu11::mapper_bridge::BridgeState g_state;

// The one write handler this family adds (id 112 = VRC6Write).
void Vrc6RustWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_VRC6_WRITE, Vrc6RustWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper vrc6 rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

// The Rust expansion-audio adapter bound to this family's live context.
fceu11::mapper_bridge::RustExpansionAudio& vrc6_adapter() noexcept {
    static fceu11::mapper_bridge::RustExpansionAudio adapter(g_state);
    return adapter;
}

// Legacy VRC6IRQHook: per-instruction map IRQ hook.  Rust decides (tick),
// C++ executes the IRQ assertion inside mapper_bridge::tick.
void Vrc6TickThunk(int a) {
    const int rc = fceu11::mapper_bridge::tick(g_state, static_cast<uint32_t>(a));
    if (rc < 0) {
        FCEU_PrintError("mapper vrc6 rust: tick failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
    }
}

// Legacy VRC6Write: forwards the write to Rust (registers + mapping plan),
// applies the plan, and — for an audio-register write only — refreshes the
// expansion audio up to the current position (legacy VRC6SW -> run_sfun).
void Vrc6RustWrite(uint32_t A, uint8_t V) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper vrc6 rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_write(g_state.ctx, A, V, 0, &plan) != 0) {
        FCEU_PrintError("mapper vrc6 rust: write failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());

    // Legacy VRC6Write: raw A in $9000-$B002 -> VRC6SW; the masked address
    // (A & 0xF003) must then select a register window for run_sfun to fire.
    const uint32_t masked = A & 0xF003u;
    const bool audio_reg =
        A >= 0x9000u && A <= 0xB002u &&
        ((masked >= 0x9000u && masked <= 0x9002u) ||
         (masked >= 0xA000u && masked <= 0xA002u) ||
         (masked >= 0xB000u && masked <= 0xB002u));
    if (audio_reg) {
        fceu11::mapper_bridge::audio_flush_after_write(g_state);
    }
}

}  // namespace

namespace fceu11 {

void Vrc6RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper vrc6 rust", make_env());
}

void Vrc6RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper vrc6 rust", make_env());
}

void Vrc6RustInit(CartInfo* info, uint32_t board) {
    // Release the previous context: legacy kept the same statics for the
    // process lifetime and re-initialised them on the next load.
    mapper_bridge::release(g_state);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper vrc6 rust",
                                       &init)) {
        return;
    }

    // Legacy Mapper24_Init order: Power, IRQ hook, VRC6_ESI (GameExpSound
    // expansion + region_changed), GameStateRestore, AddExState(StateRegs).
    // The cell table carries PSG1, PSG2 first and then the nine StateRegs
    // chunks (legacy registered the audio chunks from region_changed first).
    info->Power = Vrc6RustPower;
    g_cpu.set_map_irq_hook(Vrc6TickThunk);

    // Legacy VRC6_ESI: clear the EXPSOUND function pointers and install the
    // expansion backend; then Vrc6Audio::region_changed clears the counters.
    std::memset(&GameExpSound, 0, sizeof(GameExpSound));
    GameExpSound.expansion = &vrc6_adapter();
    vrc6_adapter().region_changed();

    mapper_bridge::register_cells(init);

    GameStateRestore = Vrc6RustStateRestore;
}

// ---------------------------------------------------------------------------
// Vrc6RustCart (mapper 24 only; mapper 26 keeps Vrc6Cart)
// ---------------------------------------------------------------------------

void Vrc6RustCart::on_power() noexcept {
    Vrc6RustPower();
}

void Vrc6RustCart::on_close() noexcept {
    // legacy Vrc6Cart::on_close: drop the IRQ hook so a following non-VRC6
    // load does not receive stale IRQ callbacks.
    g_cpu.set_map_irq_hook(nullptr);
}

void Vrc6RustCart::install_expansion_audio(fceu11::Apu& apu) noexcept {
    EXPSOUND es = apu.exp_sound();
    es.expansion = &vrc6_adapter();
    apu.set_exp_sound(es);
    vrc6_adapter().region_changed();
}

std::vector<uint8_t> Vrc6RustCart::save_mapper_state() const noexcept {
    // 28 bytes: the legacy Vrc6Cart::save_mapper_state body, pinned by
    // tests/fixtures/golden_mapper/vrc6.bin.
    return mapper_bridge::snapshot_exact(g_state, "mapper vrc6 rust", 28);
}

}  // namespace fceu11
