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
// mapper_f47_rust.cpp -- mapper 168 (F47, P3 batch 1) on the Rust backend.
//
// This is the one translation unit that calls the mapper C ABI for mapper
// 168.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f47.rs; this bridge only:
//
//   * installs handler id 143 ($B000 write) and id 144 (the shared dummy
//     write handler for $4020-$7FFF, $F000 and $F080);
//   * registers the 2 ex-state cells in legacy order (REGS then CRAM);
//   * replays legacy's FCEU_gmalloc fill pattern on the CRAM cell
//     (FCEU_MemoryRand(..., true)) so every RAMInitOption matches;
//   * runs the Init-phase begin plan (op 23 SetupChrMapping for CHR chip
//     0x10, which legacy performs inside Mapper168_Init, not Power);
//   * exposes the Power / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   143 F47_M168_WRITE   144 F47_M168_DUMMY
//
// Lifecycle notes:
//   * legacy Mapper168_Init sets info->Close = M168Close (which frees the
//     CHRRAM owner).  mapper 168 is a registered Cart board, so the iNES
//     loader overwrites Close with CartInfo_CloseForward; the legacy
//     CHRRAM_owner was in practice released when the next Mapper168_Init
//     reassigned it.  The Rust context owns the CRAM cell and is released
//     by the next F47RustInit (mapper_bridge::release), the same convention
//     as the mapper 90 / vrc6 bridges, so no Close thunk is installed.
//   * legacy does not install info->Reset; the bridge leaves it untouched.
//   * CRAM is never cleared by Power or a write, matching legacy (only the
//     next cartridge load re-allocates it).

#include "mapper_f47_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h
#include "fceu.h"                 // FCEU_MemoryRand
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;

// Reused plan buffer (single-threaded emulator path, same pattern as the
// other bridges).  Every Rust entry point resets plan.len at its start.
Plan g_plan{};

uint8_t* find_cell(const MapperInit& init, const char* tag, uint32_t* out_len) {
    if (!init.cells || init.cell_count == 0) return nullptr;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& c = init.cells[i];
        if (c.tag && std::strcmp(c.tag, tag) == 0) {
            if (out_len) *out_len = c.len;
            return c.ptr;
        }
    }
    return nullptr;
}

void F47RustWriteThunk(uint32_t A, uint8_t V);
void F47RustDummyThunk(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_F47_M168_WRITE, F47RustWriteThunk},
    {FCEUX11_MAPPER_HANDLER_F47_M168_DUMMY, F47RustDummyThunk},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper 168 rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, const char* who) {
    if (!g_state.ctx) {
        FCEU_PrintError("%s: write without a context", who);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("%s: write failed (%d, A=%04x)", who, rc,
                        static_cast<unsigned>(A));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void F47RustWriteThunk(uint32_t A, uint8_t V) {
    forward_write(A, V, "mapper 168 rust write");
}

void F47RustDummyThunk(uint32_t A, uint8_t V) {
    forward_write(A, V, "mapper 168 rust dummy");
}

}  // namespace

void fceu11::F47RustInit(CartInfo* info, uint32_t board) {
    // Release the previous context: the Rust path owns the CRAM cell and
    // frees it at the next init, the same timing legacy had when
    // Mapper168_Init reassigned its CHRRAM_owner.
    mapper_bridge::release(g_state);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper 168 rust",
                                       &init)) {
        return;
    }

    // Legacy Mapper168_Init allocates CHRRAM via FCEU_gmalloc, which calls
    // FCEU_MemoryRand(ptr, size, true).  The Rust cell starts zeroed;
    // replay the fill so RAMInitOption 1 (0xFF) / 3 (xoroshiro) match too.
    {
        uint32_t cram_len = 0;
        uint8_t* cram = find_cell(init, "CRAM", &cram_len);
        if (cram && cram_len == 65536u) {
            FCEU_MemoryRand(cram, cram_len, true);
        }
    }

    // Legacy registration order: AddExState(&StateRegs, ...) (REGS) then
    // AddExState(CHRRAM, 65536, 0, "CRAM").
    mapper_bridge::register_cells(init);

    // Legacy Mapper168_Init calls SetupCartCHRMapping(0x10, CHRRAM, 65536, 1)
    // at Init time; the Rust board emits op 23 in begin().
    if (!mapper_bridge::apply_begin(g_state, "mapper 168 rust", make_env())) {
        return;
    }

    if (info) {
        info->Power = F47RustPower;
        // Reset is deliberately not installed (legacy never sets it).
        // Close is deliberately not installed: see the file header.
    }
    GameStateRestore = F47RustStateRestore;
}

void fceu11::F47RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper 168 rust", make_env());
}

void fceu11::F47RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper 168 rust", make_env());
}
