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
// mapper_f48_rust.cpp -- mapper 188 (karaoke, F48) on the Rust backend (P3
// batch 1).
//
// This file is the one translation unit that calls the mapper C ABI for
// mapper 188.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f48.rs; this bridge only:
//
//   * hands the legacy `ROM_size` (16 KiB bank count) to the Rust spec as
//     `prg_banks_16k` (legacy Sync uses `7 + (ROM_size >> 4)`);
//   * registers the 1-byte `LATC` cell in legacy order through the shared
//     register_cells helper;
//   * forwards the $8000-$FFFF write window to fceux11_mapper_write through
//     handler id 145;
//   * implements the $6000-$7FFF ExtDev read (handler id 146) as the legacy
//     constant 3 (no Rust call: legacy ExtDev does not read any state);
//   * exposes the Power / StateRestore phase thunks (mapper 188 has no
//     Reset).
//
// Handler id allocation (global, frozen):
//   145 F48_M188_WRITE         $8000-$FFFF write (M188Write)
//   146 F48_M188_EXTDEV_READ   $6000-$7FFF read  (ExtDev, returns 3)
//   $8000-$FFFF read uses the shared CartBR id 0.

#include "mapper_f48_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "ines.h"                 // ROM_size (legacy 16 KiB bank count)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
Plan g_plan{};

void M188RustWrite(uint32_t A, uint8_t V);
uint8_t M188RustExtDevRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ, M188RustExtDevRead},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_F48_M188_WRITE, M188RustWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper 188 rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

// Legacy ExtDev: returns the constant 3 (no mapper state involved).
uint8_t M188RustExtDevRead(uint32_t A) {
    (void)A;
    return 3;
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper 188 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 188 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void M188RustWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F48_M188_WRITE);
}

}  // namespace

void fceu11::F48RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Legacy Sync(): setprg16(0x8000, 7 + (ROM_size >> 4)); ROM_size is the
    // loader's 16 KiB bank count (ines_load.cpp sets it before board Init).
    spec.prg_banks_16k = ROM_size;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper 188 rust",
                                       &init)) {
        return;
    }

    // One 1-byte ex-state cell: legacy AddExState(&latche, 1, 0, "LATC").
    mapper_bridge::register_cells(init);

    if (info) {
        info->Power = F48RustPower;
        // No Reset: legacy Mapper188_Init does not set one.
    }
    GameStateRestore = F48RustStateRestore;
}

void fceu11::F48RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper 188 rust", make_env());
}

void fceu11::F48RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper 188 rust", make_env());
}
