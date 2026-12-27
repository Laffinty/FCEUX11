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
// mapper_90_rust.cpp -- mapper 90 (HUMMER/JY BOARD, UNIF TEK90) on the
// Rust backend (P2-1).
//
// This file is the one translation unit that calls the mapper C ABI for
// mapper 90.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/m90.rs; this bridge only:
//
//   * installs the engine hooks (CPU tick, GameHBIRQHook2, PPU_hook) and
//     forwards the events into fceux11_mapper_event;
//   * forwards the 8 legacy write windows to fceux11_mapper_write through
//     one distinct C++ thunk per handler id (102..=109), so handler identity
//     stays observable;
//   * implements M90TekRead (id 111) by reading the Rust-owned MUL / REGI /
//     TEKR cells, exactly like the legacy switch over A & 0x5C03;
//   * registers the 18 ex-state cells in legacy order through the shared
//     register_cells helper;
//   * exposes the Power / Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   102 M90TekWrite   103 M90PRGWrite    104 M90CHRlowWrite  105 M90CHRhiWrite
//   106 M90NTWrite    107 M90IRQWrite    108 M90ModeWrite    109 M90DummyWrite
//   110 reserved (not emitted; constant registered in plan.rs/build.rs)
//   111 M90TekRead
//
// Legacy parity notes:
//   * legacy M90Power does not reset the IRQ registers, chr[2] or lastread;
//     a Rust context starts them at zero.  Within one load the behaviour is
//     identical; the cross-load retention of legacy statics is the one
//     documented difference.
//   * legacy Mapper90_Init does not install a Close handler; the loader
//     replaces it with the Cart forwarder (MapperStrategyA::on_close).  The
//     context is released by the next M90RustInit, like the other bridges.

#include "mapper_90_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "bus.h"                  // fceu11::g_bus (chr_size)
#include "ppu.h"                  // PPU_hook, GameHBIRQHook2
#include "cpu.h"                  // fceu11::cpu_instance
#include "x6502.h"                // FCEU_IQEXT
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;

// Reused plan buffers (single-threaded emulator path, same pattern as the
// MMC3 bridge).  Every Rust entry point resets plan.len at its start.
Plan g_plan{};
Plan g_event_plan{};

// Handles to the Rust-owned cells the read handler and the reset logger use.
uint8_t* g_mul = nullptr;    // 2 bytes: mul[0], mul[1]
uint8_t* g_regi = nullptr;   // 1 byte
uint8_t* g_tekr = nullptr;   // 1 byte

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

// Forward declarations: the thunks are defined below and referenced by the
// handler tables.
void M90RustTekWrite(uint32_t A, uint8_t V);
void M90RustPrgWrite(uint32_t A, uint8_t V);
void M90RustChrlowWrite(uint32_t A, uint8_t V);
void M90RustChrhiWrite(uint32_t A, uint8_t V);
void M90RustNtWrite(uint32_t A, uint8_t V);
void M90RustIrqWrite(uint32_t A, uint8_t V);
void M90RustModeWrite(uint32_t A, uint8_t V);
void M90RustDummyWrite(uint32_t A, uint8_t V);
uint8_t M90RustTekRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_M90_TEK_READ, M90RustTekRead},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE, M90RustTekWrite},
    {FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE, M90RustPrgWrite},
    {FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE, M90RustChrlowWrite},
    {FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE, M90RustChrhiWrite},
    {FCEUX11_MAPPER_HANDLER_M90_NT_WRITE, M90RustNtWrite},
    {FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE, M90RustIrqWrite},
    {FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE, M90RustModeWrite},
    {FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE, M90RustDummyWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper 90 rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper 90 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 90 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void M90RustTekWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE);
}
void M90RustPrgWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE);
}
void M90RustChrlowWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE);
}
void M90RustChrhiWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE);
}
void M90RustNtWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_NT_WRITE);
}
void M90RustIrqWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE);
}
void M90RustModeWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE);
}
void M90RustDummyWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE);
}

// Legacy M90TekRead: the multiplier product / high byte, regie, or tekker.
uint8_t M90RustTekRead(uint32_t A) {
    switch (A & 0x5C03u) {
    case 0x5800: {
        if (!g_mul) return 0xFF;
        const unsigned prod =
            static_cast<unsigned>(g_mul[0]) * static_cast<unsigned>(g_mul[1]);
        return static_cast<uint8_t>(prod & 0xFFu);
    }
    case 0x5801: {
        if (!g_mul) return 0xFF;
        const unsigned prod =
            static_cast<unsigned>(g_mul[0]) * static_cast<unsigned>(g_mul[1]);
        return static_cast<uint8_t>((prod >> 8) & 0xFFu);
    }
    case 0x5803:
        return g_regi ? *g_regi : 0xFF;
    default:
        return g_tekr ? *g_tekr : 0x00;
    }
}

void forward_event(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 90 rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_event_plan, make_env());
}

// CPU tick hook: legacy CPUWrap.  mapper_bridge::tick executes the IRQ
// decision (X6502_IRQBegin(FCEU_IQEXT)) when Rust returns 1.
void M90TickThunk(int a) {
    const int rc = fceu11::mapper_bridge::tick(
        g_state, a > 0 ? static_cast<uint32_t>(a) : 0u);
    if (rc < 0) {
        fceu11::mapper_exec::set_init_failed();
    }
}

// Second scanline hook slot: legacy SLWrap.
void M90SLWrapThunk(void) {
    const uint32_t sl = static_cast<uint32_t>(fceu11::cpu_instance().scanline());
    forward_event(FCEUX11_MAPPER_EVENT_SCANLINE2, sl, sl);
}

// Full-address PPU hook: legacy M90PPU.
void M90PPUThunk(uint32_t A) {
    forward_event(FCEUX11_MAPPER_EVENT_PPU_FULL, A, 0);
}

}  // namespace

void fceu11::M90RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_hooks.release();
    g_mul = nullptr;
    g_regi = nullptr;
    g_tekr = nullptr;

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // CHRmask1[0] parity: legacy setup_chr_mapping uses (size >> 10) - 1
    // (clamped to 0 for size 0); the spec carries the size in KiB.
    spec.chr_kb = fceu11::g_bus.chr_size()[0] / 1024u;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper 90 rust",
                                       &init)) {
        return;
    }

    // 18 ex-state cells in legacy Tek_StateRegs order.
    mapper_bridge::register_cells(init);

    g_mul = find_cell(init, "MUL");
    g_regi = find_cell(init, "REGI");
    g_tekr = find_cell(init, "TEKR");

    g_hooks.install_hb2(&M90SLWrapThunk);
    g_hooks.install_ppu(&M90PPUThunk);
    fceu11::cpu_instance().set_map_irq_hook(&M90TickThunk);

    if (info) {
        info->Power = M90RustPower;
        info->Reset = M90RustReset;
    }
    GameStateRestore = M90RustStateRestore;
}

void fceu11::M90RustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper 90 rust", make_env());
}

void fceu11::M90RustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper 90 rust", make_env());
    // Legacy togglie() logs the new tekker value after advancing it.
    if (g_tekr) {
        FCEU_printf("tekker=%02x\n", *g_tekr);
    }
}

void fceu11::M90RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper 90 rust", make_env());
}
