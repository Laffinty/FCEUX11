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
// mapper_f15_rust.cpp -- mapper family F15 (33 / 48 / 91 / 116 + UNIF SL12)
// on the Rust backend (P3 batch 1).
//
// This file is the one translation unit that calls the mapper C ABI for the
// F15 family.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f15.rs; this bridge only:
//
//   * installs the HBlank hook (GameHBIRQHook) for boards 48 / 91 / 116 and
//     forwards the event into fceux11_mapper_event (mapper 33 has no hook);
//   * forwards the six legacy write windows to fceux11_mapper_write through
//     one distinct C++ thunk per handler id (137..=142), so handler identity
//     stays observable;
//   * registers the ex-state cells in legacy order through the shared
//     register_cells helper;
//   * exposes the Power / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   137 F15_M33_WRITE         ($8000-$FFFF for 33; $8000-$BFFF for 48)
//   138 F15_M48_WRITE         ($C000-$FFFF for 48)
//   139 F15_M91_WRITE0        ($6000-$6FFF for 91)
//   140 F15_M91_WRITE1        ($7000-$7FFF for 91)
//   141 F15_SL12_MODE_WRITE   ($4100-$7FFF for 116)
//   142 F15_SL12_WRITE        ($8000-$FFFF for 116)
//
// Legacy parity notes:
//   * The hb hook is installed at Init time (legacy Init sets GameHBIRQHook),
//     and the HookHolder is released at the next F15 init.
//   * Close: MapperStrategyA / Mmc3BaseCart on_close call
//     release_mapper_resources(), which nulls GameHBIRQHook, so the 116
//     alternation test sees the hook cleared after CloseGame().

#include "mapper_f15_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h
#include "cpu.h"                  // fceu11::cpu_instance (scanline)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;

// Reused plan buffers (single-threaded emulator path).  Every Rust entry
// point resets plan.len at its start.
Plan g_plan{};
Plan g_event_plan{};

// Forward declarations: the thunks are defined below and referenced by the
// handler table.
void F15RustM33Write(uint32_t A, uint8_t V);
void F15RustM48Write(uint32_t A, uint8_t V);
void F15RustM91Write0(uint32_t A, uint8_t V);
void F15RustM91Write1(uint32_t A, uint8_t V);
void F15RustSl12ModeWrite(uint32_t A, uint8_t V);
void F15RustSl12Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_F15_M33_WRITE, F15RustM33Write},
    {FCEUX11_MAPPER_HANDLER_F15_M48_WRITE, F15RustM48Write},
    {FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0, F15RustM91Write0},
    {FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1, F15RustM91Write1},
    {FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE, F15RustSl12ModeWrite},
    {FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE, F15RustSl12Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper f15 rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper f15 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper f15 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void F15RustM33Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_M33_WRITE);
}
void F15RustM48Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_M48_WRITE);
}
void F15RustM91Write0(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0);
}
void F15RustM91Write1(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1);
}
void F15RustSl12ModeWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE);
}
void F15RustSl12Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE);
}

void forward_event(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper f15 rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_event_plan, make_env());
}

// HBlank hook: legacy M48IRQ / M91IRQHook / UNLSL12HBIRQ.
void F15RustHBlank(void) {
    const uint32_t sl = static_cast<uint32_t>(fceu11::cpu_instance().scanline());
    const uint32_t slref = static_cast<uint32_t>(fceu11::cpu_instance().scanline_ref());
    forward_event(FCEUX11_MAPPER_EVENT_HBLANK, sl, slref);
}

}  // namespace

void fceu11::F15RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_hooks.release();

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper f15 rust",
                                       &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    // Legacy Init installs GameHBIRQHook for 48 / 91 / 116; mapper 33 has no
    // HBlank hook.
    if (board != 33) {
        g_hooks.install_hb(&F15RustHBlank);
    }

    if (info) {
        info->Power = F15RustPower;
    }
    GameStateRestore = F15RustStateRestore;
}

void fceu11::F15RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper f15 rust", make_env());
}

void fceu11::F15RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper f15 rust", make_env());
}
