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
// mapper_p3e_rust.cpp -- P3 batch 3 worker A: origH01 (iNES 34 / 82 / 99 /
// 125 / 156 / 177 / 246 and UNIF KS7012 board code 630) on the Rust backend.
//
// This file is the one translation unit that calls the mapper C ABI for the
// eight origH01 boards.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/h01.rs; this bridge only
// registers the legacy ex-state cells, replays the legacy FCEU_MemoryRand
// fill on the Rust-owned WRAM cell, forwards each board's write window to
// fceux11_mapper_write and exposes the shared Power / Reset / Close /
// StateRestore phase thunks.
//
// Handler ids (bridge-local; the Rust side boards/h01.rs declares the same
// names and values and its lock test cross-checks the two):
//   232 H01_M34_WRITE_ID      233 H01_M82_WRITE_ID
//   234 H01_M99_WRITE_ID      235 H01_M125_WRITE_ID
//   236 H01_M156_WRITE_ID     237 H01_M177_WRITE_ID
//   238 H01_M246_WRITE_ID     239 H01_KS7012_WRITE_ID
//
// There is no family read handler: every read window of the eight boards goes
// through the engine's CartBR (handler id 0), so only kWrites[] exists.
//
// Parity notes:
//   * Legacy M99Power captures the write handler installed at $4016 before it
//     installs M99Write, and M99Write forwards every write to it after the
//     mapping update.  The capture happens in P3ERustPower before the plan is
//     applied (Sync() does not touch $4016, so the order is equivalent).
//   * Only 156 and KS7012 install info->Reset in legacy; 156's Reset does not
//     re-map anything (the Rust reset plan is empty).
//   * 82 / 177 / 246 hand their WRAM to addSaveGameBuf when info->battery is
//     set; the other five boards never do.

#include "mapper_p3e_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, state.h, CartBR / CartBW
#include "fceu.h"                 // FCEU_MemoryRand, GetWriteHandler
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// Handler id allocation (bridge-local; Rust side: boards/h01.rs).
constexpr uint8_t H01_M34_WRITE_ID = 232;
constexpr uint8_t H01_M82_WRITE_ID = 233;
constexpr uint8_t H01_M99_WRITE_ID = 234;
constexpr uint8_t H01_M125_WRITE_ID = 235;
constexpr uint8_t H01_M156_WRITE_ID = 236;
constexpr uint8_t H01_M177_WRITE_ID = 237;
constexpr uint8_t H01_M246_WRITE_ID = 238;
constexpr uint8_t H01_KS7012_WRITE_ID = 239;

// The live Rust context and the fields the engine sees.
fceu11::mapper_bridge::BridgeState g_state;

// Reused plan buffer (single-threaded emulator path).
Plan g_plan{};

// The board of the live context and 99's captured $4016 handler.
uint32_t g_board = 0;
writefunc g_old4016 = nullptr;

void H01M34Write(uint32_t A, uint8_t V);
void H01M82Write(uint32_t A, uint8_t V);
void H01M99Write(uint32_t A, uint8_t V);
void H01M125Write(uint32_t A, uint8_t V);
void H01M156Write(uint32_t A, uint8_t V);
void H01M177Write(uint32_t A, uint8_t V);
void H01M246Write(uint32_t A, uint8_t V);
void H01Ks7012Write(uint32_t A, uint8_t V);

// The family's write handlers.  The table MUST be spelled kWrites[] (and
// kReads[] when a family has read handlers) so the Rust guard
// every_bridge_handler_table_has_unique_non_reserved_ids scans it.
const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {H01_M34_WRITE_ID, H01M34Write},
    {H01_M82_WRITE_ID, H01M82Write},
    {H01_M99_WRITE_ID, H01M99Write},
    {H01_M125_WRITE_ID, H01M125Write},
    {H01_M156_WRITE_ID, H01M156Write},
    {H01_M177_WRITE_ID, H01M177Write},
    {H01_M246_WRITE_ID, H01M246Write},
    {H01_KS7012_WRITE_ID, H01Ks7012Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper p3e rust", nullptr, 0, kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3e rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3e rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void H01M34Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M34_WRITE_ID);
}
void H01M82Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M82_WRITE_ID);
}
// Legacy M99Write stores the latch, Sync()s, and then forwards to the handler
// that was installed at $4016 before M99Power (the engine's input handler).
void H01M99Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M99_WRITE_ID);
    if (g_old4016) {
        g_old4016(A, V);
    }
}
void H01M125Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M125_WRITE_ID);
}
void H01M156Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M156_WRITE_ID);
}
void H01M177Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M177_WRITE_ID);
}
void H01M246Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_M246_WRITE_ID);
}
void H01Ks7012Write(uint32_t A, uint8_t V) {
    forward_write(A, V, H01_KS7012_WRITE_ID);
}

}  // namespace

void fceu11::P3ERustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_board = board;
    g_old4016 = nullptr;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper p3e rust",
                                       &init)) {
        return;
    }

    // Ex-state cells in legacy registration order: WRAM (the chip 0x10
    // buffer) first, then the board's StateRegs entries.
    mapper_bridge::register_cells(init);

    uint8_t* wram = nullptr;
    uint32_t wram_len = 0;
    if (init.cells && init.cell_count > 0 && init.cells[0].tag &&
        std::strcmp(init.cells[0].tag, "WRAM") == 0) {
        wram = init.cells[0].ptr;
        wram_len = init.cells[0].len;
    }

    // Legacy every board allocates WRAM with FCEU_gmalloc_unique, which fills
    // it through FCEU_MemoryRand(ptr, size, true).  Replay that fill on the
    // Rust WRAM cell so every RAMInitOption matches legacy; the default
    // option (0) fills zero, which is also the Rust cell's initial state.
    if (wram && wram_len) {
        FCEU_MemoryRand(wram, wram_len, true);
    }

    // Legacy Init calls SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1); the
    // Rust board emits op 22 in begin().
    if (!mapper_bridge::apply_begin(g_state, "mapper p3e rust", make_env())) {
        return;
    }

    if (info) {
        // Legacy 82 / 177 / 246 hand the WRAM to addSaveGameBuf when the
        // header carries the battery flag; the other five never do.
        if (info->battery && wram && wram_len &&
            (board == 82u || board == 177u || board == 246u)) {
            info->addSaveGameBuf(wram, wram_len);
        }
        info->Power = P3ERustPower;
        // Legacy installs Reset only on 156 (M156Reset, no Sync) and KS7012.
        if (board == 156u || board == 630u) {
            info->Reset = P3ERustReset;
        }
        info->Close = P3ERustClose;
    }
    GameStateRestore = P3ERustStateRestore;
}

void fceu11::P3ERustPower(void) {
    // Legacy M99Power captures the $4016 handler before installing M99Write.
    if (g_board == 99u) {
        g_old4016 = GetWriteHandler(0x4016);
    }
    mapper_bridge::apply_power(g_state, "mapper p3e rust", make_env());
}

void fceu11::P3ERustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper p3e rust", make_env());
}

void fceu11::P3ERustClose(void) {
    // Deliberately a no-op (same parity decision as LatchRustClose): with a
    // cart object installed the loader overwrites info->Close with
    // CartInfo_CloseForward, so legacy *Close never ran on the cart path
    // either, and the Rust context (which owns the WRAM cell) is released by
    // the next P3ERustInit, exactly like legacy reassigned WRAM_owner.
}

void fceu11::P3ERustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper p3e rust", make_env());
}
