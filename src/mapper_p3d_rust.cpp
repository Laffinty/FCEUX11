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
// mapper_p3d_rust.cpp -- P3 batch 2 worker D Rust-backed UNIF-only families
// (origF03: boards 617..=624; origF04: boards 625..=629).
//
// This file is the one translation unit that calls the mapper C ABI for the
// thirteen origF03 / origF04 boards.  Everything that decides mapping state
// lives in src/rust/crates/fceux11-mapper/src/boards/f03.rs and f04.rs; this
// bridge only:
//
//   * registers the per-board ex-state cells in legacy StateRegs order;
//   * forwards each board's write window (handler ids 155..=168) to
//     fceux11_mapper_write;
//   * implements EH8813A's read handler (id 160) by reading the Rust-owned
//     ADRL/HWMO cells and calling CartBR on the redirected address;
//   * exposes the shared Power / Reset / StateRestore phase thunks.  Reset is
//     installed only for the boards whose legacy Init sets info->Reset, and
//     GameStateRestore only for the boards whose legacy Init installs one.
//
// Handler id allocation (global, pre-allocated 155..=168):
//   155 P3_F03_80013B_WRITE   156 P3_F03_AX5705_WRITE
//   157 P3_F03_BB_WRITE       158 P3_F03_BS5_WRITE
//   159 P3_F03_EH8813A_WRITE  160 P3_F03_EH8813A_READ
//   161 P3_F03_GS2004_WRITE   162 P3_F03_GS2013_WRITE
//   163 P3_F03_HP898F_WRITE
//   164 P3_F04_KS7016_WRITE   165 P3_F04_KS7031_WRITE
//   166 P3_F04_KS7057_WRITE   167 P3_F04_LE05_WRITE
//   168 P3_F04_T262_WRITE

#include "mapper_p3d_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, CartBR
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;

// Reused plan buffer (single-threaded emulator path).
Plan g_plan{};

// Handles to the Rust-owned cells EH8813A's read thunk needs.
uint8_t* g_adrl = nullptr;   // 2 bytes little-endian
uint8_t* g_hwmo = nullptr;   // 1 byte

uint8_t* find_cell(const MapperInit& init, const char* tag) {
    if (!init.cells || init.cell_count == 0) return nullptr;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& c = init.cells[i];
        if (c.tag && std::strcmp(c.tag, tag) == 0) {
            return c.ptr;
        }
    }
    return nullptr;
}

// Whether the legacy Init of this board installs info->Reset.
bool board_has_reset(uint32_t board) {
    switch (board) {
    case 617u:  // 80013-B
    case 620u:  // BS-5
    case 621u:  // EH8813A
    case 622u:  // GS-2004
    case 623u:  // GS-2013
    case 624u:  // HP898F
    case 627u:  // KS7057
    case 629u:  // T-262
        return true;
    default:
        return false;
    }
}

// Whether the legacy Init of this board installs GameStateRestore.
// Every origF03 board installs one; origF04 KS7057 / LE05 do not.
bool board_has_restore(uint32_t board) {
    switch (board) {
    case 627u:  // KS7057
    case 628u:  // LE05
        return false;
    default:
        return true;
    }
}

uint8_t P3DRustEh8813aRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ, P3DRustEh8813aRead},
};

void P3DRust80013bWrite(uint32_t A, uint8_t V);
void P3DRustAx5705Write(uint32_t A, uint8_t V);
void P3DRustBbWrite(uint32_t A, uint8_t V);
void P3DRustBs5Write(uint32_t A, uint8_t V);
void P3DRustEh8813aWrite(uint32_t A, uint8_t V);
void P3DRustGs2004Write(uint32_t A, uint8_t V);
void P3DRustGs2013Write(uint32_t A, uint8_t V);
void P3DRustHp898fWrite(uint32_t A, uint8_t V);
void P3DRustKs7016Write(uint32_t A, uint8_t V);
void P3DRustKs7031Write(uint32_t A, uint8_t V);
void P3DRustKs7057Write(uint32_t A, uint8_t V);
void P3DRustLe05Write(uint32_t A, uint8_t V);
void P3DRustT262Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE, P3DRust80013bWrite},
    {FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE, P3DRustAx5705Write},
    {FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE, P3DRustBbWrite},
    {FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE, P3DRustBs5Write},
    {FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE, P3DRustEh8813aWrite},
    {FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE, P3DRustGs2004Write},
    {FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE, P3DRustGs2013Write},
    {FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE, P3DRustHp898fWrite},
    {FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE, P3DRustKs7016Write},
    {FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE, P3DRustKs7031Write},
    {FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE, P3DRustKs7057Write},
    {FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE, P3DRustLe05Write},
    {FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE, P3DRustT262Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper p3d rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3d rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3d rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void P3DRust80013bWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE);
}
void P3DRustAx5705Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE);
}
void P3DRustBbWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE);
}
void P3DRustBs5Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE);
}
void P3DRustEh8813aWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE);
}
void P3DRustGs2004Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE);
}
void P3DRustGs2013Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE);
}
void P3DRustHp898fWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE);
}
void P3DRustKs7016Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE);
}
void P3DRustKs7031Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE);
}
void P3DRustKs7057Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE);
}
void P3DRustLe05Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE);
}
void P3DRustT262Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE);
}

// Legacy EH8813ARead:
//   if (addrlatch & 0x40) A = (A & 0xFFF0) + hw_mode;
//   return CartBR(A);
uint8_t P3DRustEh8813aRead(uint32_t A) {
    if (!g_adrl) return 0xFF;
    const uint16_t latch = static_cast<uint16_t>(g_adrl[0]) |
                           (static_cast<uint16_t>(g_adrl[1]) << 8);
    if ((latch & 0x40u) != 0) {
        const uint8_t hw = g_hwmo ? *g_hwmo : 0;
        A = (A & 0xFFF0u) + static_cast<uint32_t>(hw);
    }
    return CartBR(A);
}

}  // namespace

void fceu11::P3DRustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_adrl = nullptr;
    g_hwmo = nullptr;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper p3d rust",
                                       &init)) {
        return;
    }

    // Per-board legacy StateRegs order is created by boards/f03.rs / f04.rs;
    // register the cells in that order.
    mapper_bridge::register_cells(init);

    if (board == 621u) {
        g_adrl = find_cell(init, "ADRL");
        g_hwmo = find_cell(init, "HWMO");
    }

    if (info) {
        info->Power = P3DRustPower;
        if (board_has_reset(board)) {
            info->Reset = P3DRustReset;
        }
    }
    // Legacy only installs GameStateRestore for some of the origF04 boards;
    // keep the engine global untouched otherwise.
    if (board_has_restore(board)) {
        GameStateRestore = P3DRustStateRestore;
    }
}

void fceu11::P3DRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper p3d rust", make_env());
}

void fceu11::P3DRustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper p3d rust", make_env());
}

void fceu11::P3DRustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper p3d rust", make_env());
}
