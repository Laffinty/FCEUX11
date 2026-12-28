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
// mapper_f05_rust.cpp -- the F05 family (27 / 36 / 41 / 46 / 51 / 53 / 57 /
// 170) on the Rust backend (P3 batch 1).
//
// This file is the one translation unit that calls the mapper C ABI for F05.
// Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f05.rs; this bridge only:
//
//   * fills the family-specific MapperSpec fields:
//       - chr_kb = g_bus.chr_size()[0] / 1024 (mapper 27's CHRsize[0] == 8192
//         branch);
//       - mapper 53's two legacy pre-load chip probes, carried in the frozen
//         reserved MapperSpec fields (no struct/layout change):
//           split_prg_chip = g_bus.prg_ptr()[1] != nullptr
//           _pad2          = g_bus.prg_ptr()[4] != nullptr
//   * registers the legacy-order ex-state cells through register_cells;
//   * forwards the 13 legacy write handlers (ids 121..123, 125..132, 134,
//     135) through one distinct C++ thunk each, so handler identity stays
//     observable;
//   * implements the 3 legacy read handlers:
//       124 M36Read = LATC cell
//       133 M57Read = DPSW cell
//       136 M170ProtR = REGS cell | (g_cpu.native_layout().DB & 0x7F)
//   * exposes the Power / Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen, F05 block 121..=136):
//   121 F05_M27_WRITE_A   122 F05_M27_WRITE_B   123 F05_M36_WRITE
//   124 F05_M36_READ      125 F05_M41_WRITE0    126 F05_M41_WRITE1
//   127 F05_M46_WRITE0    128 F05_M46_WRITE1    129 F05_M51_WRITE_MODE
//   130 F05_M51_WRITE_BANK 131 F05_M53_WRITE_LO 132 F05_M53_WRITE_HI
//   133 F05_M57_READ      134 F05_M57_WRITE     135 F05_M170_WRITE
//   136 F05_M170_READ
//
// Legacy parity notes:
//   * Legacy 36's mirr and 41's mirror are file-scope statics Power does not
//     reset; a fresh Rust context starts them at 0 (the fresh-process legacy
//     value).  Within one load the behaviour is identical.
//   * Only boards 46 / 51 / 53 / 57 set info->Reset in legacy; this bridge
//     does the same.  27 / 36 / 41 / 170 leave info->Reset untouched.
//   * 57's legacy M57Reset logs the new hrd_flag after advancing it; the
//     reset thunk reads the DPSW cell after apply_reset and prints the same
//     "Select Register = %02x" line.

#include "mapper_f05_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "bus.h"                  // fceu11::g_bus (chr_size / prg_ptr)
#include "cpu.h"                  // g_cpu (native_layout().DB for M170ProtR)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
Plan g_plan{};

uint8_t* g_latc = nullptr;   // mapper 36: LATC cell (1 byte)
uint8_t* g_dpsw = nullptr;   // mapper 57: DPSW cell (hrd_flag)
uint8_t* g_regs = nullptr;   // mapper 170: REGS cell (1 byte)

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

// Forward declarations: thunks referenced by the tables, defined below.
void F05M27WriteA(uint32_t A, uint8_t V);
void F05M27WriteB(uint32_t A, uint8_t V);
void F05M36Write(uint32_t A, uint8_t V);
void F05M41Write0(uint32_t A, uint8_t V);
void F05M41Write1(uint32_t A, uint8_t V);
void F05M46Write0(uint32_t A, uint8_t V);
void F05M46Write1(uint32_t A, uint8_t V);
void F05M51WriteMode(uint32_t A, uint8_t V);
void F05M51WriteBank(uint32_t A, uint8_t V);
void F05M53WriteLo(uint32_t A, uint8_t V);
void F05M53WriteHi(uint32_t A, uint8_t V);
void F05M57Write(uint32_t A, uint8_t V);
void F05M170Write(uint32_t A, uint8_t V);

uint8_t F05M36Read(uint32_t A);
uint8_t F05M57Read(uint32_t A);
uint8_t F05M170Read(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_F05_M36_READ, F05M36Read},
    {FCEUX11_MAPPER_HANDLER_F05_M57_READ, F05M57Read},
    {FCEUX11_MAPPER_HANDLER_F05_M170_READ, F05M170Read},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A, F05M27WriteA},
    {FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B, F05M27WriteB},
    {FCEUX11_MAPPER_HANDLER_F05_M36_WRITE, F05M36Write},
    {FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0, F05M41Write0},
    {FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1, F05M41Write1},
    {FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0, F05M46Write0},
    {FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1, F05M46Write1},
    {FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE, F05M51WriteMode},
    {FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK, F05M51WriteBank},
    {FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO, F05M53WriteLo},
    {FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI, F05M53WriteHi},
    {FCEUX11_MAPPER_HANDLER_F05_M57_WRITE, F05M57Write},
    {FCEUX11_MAPPER_HANDLER_F05_M170_WRITE, F05M170Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper f05 rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper f05 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper f05 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void F05M27WriteA(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A);
}
void F05M27WriteB(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B);
}
void F05M36Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M36_WRITE);
}
void F05M41Write0(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0);
}
void F05M41Write1(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1);
}
void F05M46Write0(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0);
}
void F05M46Write1(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1);
}
void F05M51WriteMode(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE);
}
void F05M51WriteBank(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK);
}
void F05M53WriteLo(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO);
}
void F05M53WriteHi(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI);
}
void F05M57Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M57_WRITE);
}
void F05M170Write(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_F05_M170_WRITE);
}

// Legacy M36Read: return the latch byte.
uint8_t F05M36Read(uint32_t A) {
    (void)A;
    return g_latc ? *g_latc : 0x00;
}

// Legacy M57Read: return the selected register (hrd_flag).
uint8_t F05M57Read(uint32_t A) {
    (void)A;
    return g_dpsw ? *g_dpsw : 0x00;
}

// Legacy M170ProtR: reg | (g_cpu.native_layout().DB & 0x7F).
uint8_t F05M170Read(uint32_t A) {
    (void)A;
    const uint8_t reg = g_regs ? *g_regs : 0x00;
    return static_cast<uint8_t>(reg | (g_cpu.native_layout().DB & 0x7F));
}

}  // namespace

void fceu11::F05RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_latc = nullptr;
    g_dpsw = nullptr;
    g_regs = nullptr;

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Mapper 27's Sync compares the legacy CHRsize[0] byte count against 8192;
    // the spec carries the size in KiB (8 == 8192 bytes).
    spec.chr_kb = fceu11::g_bus.chr_size()[0] / 1024u;
    if (board == 53) {
        // Legacy supervision Sync branches on whether PRG chips 1 / 4 were
        // mapped at load time.  The two booleans travel in the frozen
        // MapperSpec fields split_prg_chip and the reserved _pad2 byte (no
        // struct or layout change -- see the delivery note).
        spec.split_prg_chip = (fceu11::g_bus.prg_ptr()[1] != nullptr) ? 1 : 0;
        spec._pad2 = (fceu11::g_bus.prg_ptr()[4] != nullptr) ? 1 : 0;
    }

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper f05 rust",
                                       &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    if (board == 36) g_latc = find_cell(init, "LATC");
    if (board == 57) g_dpsw = find_cell(init, "DPSW");
    if (board == 170) g_regs = find_cell(init, "REGS");

    if (info) {
        info->Power = F05RustPower;
        // Legacy only installs Reset on 46 / 51 / 53 / 57.
        if (board == 46 || board == 51 || board == 53 || board == 57) {
            info->Reset = F05RustReset;
        }
    }
    GameStateRestore = F05RustStateRestore;
}

void fceu11::F05RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper f05 rust", make_env());
}

void fceu11::F05RustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper f05 rust", make_env());
    // Legacy M57Reset logs the newly selected register (only board 57 owns a
    // DPSW cell).
    if (g_dpsw) {
        FCEU_printf("Select Register = %02x\n", *g_dpsw);
    }
}

void fceu11::F05RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper f05 rust", make_env());
}
