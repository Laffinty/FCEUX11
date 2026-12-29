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
// mapper_f41_rust.cpp -- mapper 471 (origF41, current generator F38) on the
// Rust backend (P3 batch 2 pilot).
//
// This file is the one translation unit that calls the mapper C ABI for
// mapper 471.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f41.rs; this bridge only:
//
//   * registers the single 4-byte ex-state cell ("LATC", legacy
//     AddExState(&latch, 4, 0, "LATC")) through register_cells;
//   * forwards the $8000-$FFFF write window to fceux11_mapper_write through
//     handler id 226 (the address is the latch value; V is ignored);
//   * installs the HBlank hook (GameHBIRQHook, legacy HBHook) and forwards
//     the event into fceux11_mapper_event;
//   * exposes the Power / Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   226 P3_F41_WRITE   $8000-$FFFF write (legacy Write)
//   $8000-$FFFF read uses the shared CartBR id 0.

#include "mapper_f41_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;

// Reused plan buffers (single-threaded emulator path).  Every Rust entry
// point resets plan.len at its start.
Plan g_plan{};
Plan g_event_plan{};

void F41RustWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F41_WRITE, F41RustWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper 471 rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper 471 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 471 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void F41RustWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F41_WRITE);
}

void forward_event(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 471 rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_event_plan, make_env());
}

// HBlank hook: legacy HBHook (unconditional X6502_IRQBegin(FCEU_IQEXT); the
// legacy hook ignores the scanline, so zeroes are passed).
void F41RustHBlank(void) {
    forward_event(FCEUX11_MAPPER_EVENT_HBLANK, 0, 0);
}

}  // namespace

void fceu11::F41RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_hooks.release();

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper 471 rust",
                                       &init)) {
        return;
    }

    // Legacy AddExState(&latch, sizeof(latch), 0, "LATC"): one 4-byte cell.
    mapper_bridge::register_cells(init);

    // Legacy Init installs GameHBIRQHook = HBHook.
    g_hooks.install_hb(&F41RustHBlank);

    if (info) {
        info->Power = F41RustPower;
        info->Reset = F41RustReset;
    }
    GameStateRestore = F41RustStateRestore;
}

void fceu11::F41RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper 471 rust", make_env());
}

void fceu11::F41RustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper 471 rust", make_env());
}

void fceu11::F41RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper 471 rust", make_env());
}
