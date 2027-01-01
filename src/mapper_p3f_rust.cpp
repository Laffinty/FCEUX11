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
// mapper_p3f_rust.cpp -- P3 batch 3 worker B Rust-backed families
// (origH02: 35 / 631; origH03: 15 / 632; origH04: 162 / 163 / 164;
//  origH05: 112).
//
// This file is the one translation unit that calls the mapper C ABI for the
// eight origH02..origH05 boards.  Everything that decides mapping state lives
// in src/rust/crates/fceux11-mapper/src/boards/h02.rs .. h05.rs; this bridge
// only:
//
//   * registers the per-board ex-state cells in legacy StateRegs order;
//   * replays the FCEU_gmalloc_unique -> FCEU_MemoryRand fill on the Rust WRAM
//     cell (all eight boards; SSS-NROM-256 replays legacy Power's second
//     FCEU_MemoryRand call too);
//   * forwards each board's write window to fceux11_mapper_write through one
//     distinct C++ thunk per handler id (ids 232..239);
//   * forwards the HBlank hook (35 / 631 / 163) to fceux11_mapper_event;
//   * implements the three read handlers (ids 240..242) by reading the
//     Rust-owned REGS / TRG cells exactly like the legacy bodies;
//   * exposes the shared Power / Reset / Close / StateRestore phase thunks.
//     Reset is installed only for the boards whose legacy Init sets
//     info->Reset (35 / 631 / 15), and GameStateRestore for every board.
//
// Handler id allocation (bridge-local constexpr, unique per table; the same
// names and values are pinned in boards/h02.rs .. h05.rs by a Rust lock test):
//   232 P3F_SC127_WRITE       233 P3F_SSSNROM_WRITE
//   234 P3F_M15_WRITE         235 P3F_EDU2000_WRITE
//   236 P3F_FS304_WRITE       237 P3F_M163_WRITE
//   238 P3F_M164_WRITE        239 P3F_M112_WRITE
//   240 P3F_SC127_PROT_READ   241 P3F_SSSNROM_READ
//   242 P3F_M163_READ

#include "mapper_p3f_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, CartBR
#include "cpu.h"                  // fceu11::cpu_instance (scanline_ref)
#include "fceu.h"                 // FCEU_MemoryRand
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;

// Reused plan buffers (single-threaded emulator path).  Every Rust entry
// point resets plan.len at its start.
Plan g_plan{};
Plan g_event_plan{};

// Active board code (set by P3FRustInit) and the Rust-owned cells the read
// thunks and the Power fill need.  Resolved by tag after register_cells.
uint32_t g_board = 0;
uint8_t* g_wram = nullptr;
uint32_t g_wram_len = 0;
uint8_t* g_regs = nullptr;   // 8 bytes: legacy reg[8] ("REGS" cell)
uint8_t* g_trg = nullptr;    // 1 byte: mapper 163 trigger ("TRG" cell)

// Bridge-local handler ids.  Pinned against the Rust constants by the
// cross-language lock test in boards/h02.rs .. h05.rs.
constexpr uint32_t P3F_SC127_WRITE = 232;
constexpr uint32_t P3F_SSSNROM_WRITE = 233;
constexpr uint32_t P3F_M15_WRITE = 234;
constexpr uint32_t P3F_EDU2000_WRITE = 235;
constexpr uint32_t P3F_FS304_WRITE = 236;
constexpr uint32_t P3F_M163_WRITE = 237;
constexpr uint32_t P3F_M164_WRITE = 238;
constexpr uint32_t P3F_M112_WRITE = 239;
constexpr uint32_t P3F_SC127_PROT_READ = 240;
constexpr uint32_t P3F_SSSNROM_READ = 241;
constexpr uint32_t P3F_M163_READ = 242;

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

uint32_t find_cell_len(const MapperInit& init, const char* tag) {
    if (!init.cells || init.cell_count == 0) return 0;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& c = init.cells[i];
        if (c.tag && std::strcmp(c.tag, tag) == 0) {
            return c.len;
        }
    }
    return 0;
}

// Whether the legacy Init of this board installs info->Reset.
bool board_has_reset(uint32_t board) {
    switch (board) {
    case 35u:   // sc-127.cpp (UNLSC127_Init)
    case 631u:  // famicombox.cpp (SSSNROM_Init)
    case 15u:   // 15.cpp (Mapper15_Init)
        return true;
    default:
        return false;
    }
}

// Whether the legacy Init of this board installs GameHBIRQHook.
bool board_has_hb(uint32_t board) {
    switch (board) {
    case 35u:   // GameHBIRQHook = UNLSC127IRQ
    case 631u:  // GameHBIRQHook = SSSNROMIRQHook (empty body)
    case 163u:  // GameHBIRQHook = M163HB
        return true;
    default:
        return false;
    }
}

// Whether the legacy Init hands the WRAM buffer to addSaveGameBuf when
// info->battery is set (15.cpp, edu2000.cpp, 164.cpp x3).
bool board_has_battery_save(uint32_t board) {
    switch (board) {
    case 15u:
    case 632u:
    case 162u:
    case 163u:
    case 164u:
        return true;
    default:
        return false;
    }
}

// Forward declarations: the thunks are defined below and referenced by the
// handler tables.
uint8_t P3fSc127ProtRead(uint32_t A);
uint8_t P3fSssnromRead(uint32_t A);
uint8_t P3fM163Read(uint32_t A);
void P3fSc127Write(uint32_t A, uint8_t V);
void P3fSssnromWrite(uint32_t A, uint8_t V);
void P3fM15Write(uint32_t A, uint8_t V);
void P3fEdu2000Write(uint32_t A, uint8_t V);
void P3fFs304Write(uint32_t A, uint8_t V);
void P3fM163Write(uint32_t A, uint8_t V);
void P3fM164Write(uint32_t A, uint8_t V);
void P3fM112Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {P3F_SC127_PROT_READ, P3fSc127ProtRead},
    {P3F_SSSNROM_READ, P3fSssnromRead},
    {P3F_M163_READ, P3fM163Read},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {P3F_SC127_WRITE, P3fSc127Write},
    {P3F_SSSNROM_WRITE, P3fSssnromWrite},
    {P3F_M15_WRITE, P3fM15Write},
    {P3F_EDU2000_WRITE, P3fEdu2000Write},
    {P3F_FS304_WRITE, P3fFs304Write},
    {P3F_M163_WRITE, P3fM163Write},
    {P3F_M164_WRITE, P3fM164Write},
    {P3F_M112_WRITE, P3fM112Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper p3f rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write_bus(uint32_t A, uint8_t V, uint8_t bus_value,
                       uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3f rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, bus_value, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3f rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    forward_write_bus(A, V, 0, handler_id);
}

void P3fSc127Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_SC127_WRITE);
}
void P3fSssnromWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_SSSNROM_WRITE);
}
void P3fM15Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_M15_WRITE);
}
void P3fEdu2000Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_EDU2000_WRITE);
}
void P3fFs304Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_FS304_WRITE);
}
// Legacy Write2 of mapper 163 tests g_cpu.scanline_ref() < 128; the ABI has
// no CPU access, so the bridge passes that boolean as the bus_value argument.
void P3fM163Write(uint32_t A, uint8_t V) {
    const uint8_t bus =
        (fceu11::cpu_instance().scanline_ref() < 128) ? 1u : 0u;
    forward_write_bus(A, V, bus, P3F_M163_WRITE);
}
void P3fM164Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_M164_WRITE);
}
void P3fM112Write(uint32_t A, uint8_t V) {
    forward_write(A, V, P3F_M112_WRITE);
}

// Legacy UNLSC127ProtRead: constant 0x20.
uint8_t P3fSc127ProtRead(uint32_t A) {
    (void)A;
    return 0x20;
}

// Legacy SSSNROMRead: the self-test / dip read of the famicombox board.  The
// A & 7 == 0 case clears the exception register (regs[0] = 0xff), so the
// thunk writes straight into the Rust-owned "REGS" cell.
uint8_t P3fSssnromRead(uint32_t A) {
    switch (A & 7u) {
    case 0:
        if (g_regs) g_regs[0] = 0xFF;  // clear all exceptions
        return 0xFF;
    case 2:
        return 0xC0;  // DIP selftest + freeplay
    case 3:
        return 0x00;  // 0, 1 - attract
    case 7:
        return 0x22;  // TV type, key not turned, relay B
    default:
        return 0;
    }
}

// Legacy ReadLow of mapper 163.  Reads the Rust-owned REGS (reg[0..7]) and
// TRG (trigger) cells:
//   A & 0x7700 == 0x5100: reg[2] | reg[0] | reg[1] | (reg[3] ^ 0xff)
//   A & 0x7700 == 0x5500: trigger ? (reg[2] | reg[1]) : 0
//   anything else: 4
uint8_t P3fM163Read(uint32_t A) {
    if (!g_regs) return 0xFF;
    switch (A & 0x7700u) {
    case 0x5100u:
        return static_cast<uint8_t>(g_regs[2] | g_regs[0] | g_regs[1] |
                                    static_cast<uint8_t>(g_regs[3] ^ 0xFF));
    case 0x5500u:
        if (g_trg && *g_trg) {
            return static_cast<uint8_t>(g_regs[2] | g_regs[1]);
        }
        return 0;
    default:
        return 4;
    }
}

void forward_event(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3f rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_event_plan, make_env());
}

// HBlank hook: legacy UNLSC127IRQ / SSSNROMIRQHook / M163HB.
void P3fHBlank(void) {
    const uint32_t sl = static_cast<uint32_t>(fceu11::cpu_instance().scanline());
    const uint32_t slref =
        static_cast<uint32_t>(fceu11::cpu_instance().scanline_ref());
    forward_event(FCEUX11_MAPPER_EVENT_HBLANK, sl, slref);
}

}  // namespace

void fceu11::P3FRustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_hooks.release();
    g_board = board;
    g_wram = nullptr;
    g_wram_len = 0;
    g_regs = nullptr;
    g_trg = nullptr;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper p3f rust",
                                       &init)) {
        return;
    }

    // Per-board legacy StateRegs order is created by boards/h02.rs .. h05.rs;
    // register the cells in that order.
    mapper_bridge::register_cells(init);

    g_wram = find_cell(init, "WRAM");
    g_wram_len = find_cell_len(init, "WRAM");
    g_regs = find_cell(init, "REGS");
    g_trg = find_cell(init, "TRG");

    // Legacy Init allocates WRAM with FCEU_gmalloc_unique, whose FCEU_gmalloc
    // fills the buffer through FCEU_MemoryRand(ptr, size, true).  Replay that
    // fill on the Rust WRAM cell so every RAMInitOption matches legacy (F47 /
    // p3c precedent); the default option (0) fills zero, which is also the
    // Rust cell's initial state.
    if (g_wram && g_wram_len) {
        FCEU_MemoryRand(g_wram, g_wram_len, true);
    }

    // Legacy Init calls SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1) on all
    // eight boards; the Rust boards emit op 22 in begin().
    if (!mapper_bridge::apply_begin(g_state, "mapper p3f rust", make_env())) {
        return;
    }

    // Legacy Init installs GameHBIRQHook for 35 / 631 / 163 only.
    if (board_has_hb(board)) {
        g_hooks.install_hb(&P3fHBlank);
    }

    if (info) {
        info->Power = P3FRustPower;
        info->Close = P3FRustClose;
        if (board_has_reset(board)) {
            info->Reset = P3FRustReset;
        }
        // Legacy 15.cpp / edu2000.cpp / 164.cpp hand the WRAM buffer to the
        // battery save system when info->battery is set.
        if (board_has_battery_save(board) && info->battery && g_wram &&
            g_wram_len) {
            info->addSaveGameBuf(g_wram, g_wram_len);
        }
    }
    GameStateRestore = P3FRustStateRestore;
}

void fceu11::P3FRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper p3f rust", make_env());
    // Legacy famicombox.cpp replays FCEU_MemoryRand(WRAM, WRAMSIZE, true)
    // inside SSSNROMPower (after Sync(), before installing its handlers).
    if (g_board == 631u && g_wram && g_wram_len) {
        FCEU_MemoryRand(g_wram, g_wram_len, true);
    }
}

void fceu11::P3FRustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper p3f rust", make_env());
}

void fceu11::P3FRustClose(void) {
    // Deliberately a no-op (same parity decision as F19RustClose / F49RustClose):
    // the loader overwrites info->Close when a cart object is installed and the
    // Rust context owns the WRAM cell, released at the next P3FRustInit.
}

void fceu11::P3FRustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper p3f rust", make_env());
}
