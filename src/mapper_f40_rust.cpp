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
// mapper_f40_rust.cpp -- mapper 222 (origF40, current generator F37) on the
// Rust backend (P3 batch 2 pilot).
//
// This file is the one translation unit that calls the mapper C ABI for
// mapper 222.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f40.rs; this bridge only:
//
//   * registers the five ex-state cells in legacy StateRegs order through
//     the shared register_cells helper (IRQC, IRQA, PRG, CHR, MIRR);
//   * forwards the $8000-$FFFF write window to fceux11_mapper_write through
//     handler id 225, sampling the legacy scanline predicate
//     (g_cpu.scanline_ref() < 240) into the ABI's `bus_value` byte
//     (1 = < 240, 0 = >= 240); the -8 / +4 arithmetic still lives in Rust;
//   * installs the HBlank hook (GameHBIRQHook, legacy M222IRQ) and forwards
//     the event into fceux11_mapper_event;
//   * exposes the Power / StateRestore phase thunks (mapper 222 has no
//     Reset).
//
// Handler id allocation (global, frozen):
//   225 P3_F40_WRITE   $8000-$FFFF write (M222Write)
//   $8000-$FFFF read uses the shared CartBR id 0.

#include "mapper_f40_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "cpu.h"                  // fceu11::cpu_instance (scanline)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;

// Reused plan buffers (single-threaded emulator path).  Every Rust entry
// point resets plan.len at its start.
Plan g_plan{};
Plan g_event_plan{};

void F40RustWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F40_WRITE, F40RustWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper 222 rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper 222 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    // Legacy M222Write's $F000 branch: if (g_cpu.scanline_ref() < 240)
    // IRQCount -= 8; else IRQCount += 4.  The frozen ABI has no scanline
    // parameter, so the predicate travels in the existing bus_value byte
    // (1 = < 240, 0 = >= 240); Rust still owns the -8 / +4 arithmetic.
    const uint8_t scanline_lt_240 =
        (fceu11::cpu_instance().scanline_ref() < 240) ? 1 : 0;
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, scanline_lt_240,
                                        &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 222 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void F40RustWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F40_WRITE);
}

void forward_event(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 222 rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_event_plan, make_env());
}

// HBlank hook: legacy M222IRQ.
void F40RustHBlank(void) {
    const uint32_t sl = static_cast<uint32_t>(fceu11::cpu_instance().scanline());
    const uint32_t slref = static_cast<uint32_t>(fceu11::cpu_instance().scanline_ref());
    forward_event(FCEUX11_MAPPER_EVENT_HBLANK, sl, slref);
}

}  // namespace

void fceu11::F40RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_hooks.release();

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper 222 rust",
                                       &init)) {
        return;
    }

    // Legacy StateRegs order: IRQC(1), IRQA(1), PRG(2), CHR(8), MIRR(1).
    mapper_bridge::register_cells(init);

    // Legacy Init installs GameHBIRQHook = M222IRQ.
    g_hooks.install_hb(&F40RustHBlank);

    if (info) {
        info->Power = F40RustPower;
        // No Reset: legacy Mapper222_Init does not set one.
    }
    GameStateRestore = F40RustStateRestore;
}

void fceu11::F40RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper 222 rust", make_env());
}

void fceu11::F40RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper 222 rust", make_env());
}
