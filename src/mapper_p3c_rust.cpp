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
// mapper_p3c_rust.cpp -- P3 batch 2 worker C family bridges (origF19 / origF20
// / origF21 / origF43 / origF44 / origF45 / origF46 / origF49) on the Rust
// backend.
//
// This file is the one translation unit that calls the mapper C ABI for the
// eight worker C families.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/{f19,f20,f21,f43,f44,f45,f46,f49}.rs;
// each family below keeps its own BridgeState, its own handler table and its
// own reused plan buffer.
//
// Handler id allocation (global, frozen, per-family):
//   210 P3_F19_WRITE          $8000-$FFFF write (MWrite / BMC13in1JY110Write)
//   $8000-$FFFF read uses the shared CartBR id 0.

#include "mapper_p3c_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "cpu.h"                  // g_cpu (native_layout().DB for the ghost read thunk)
#include "fceu.h"                 // FCEU_MemoryRand
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

// Legacy rt-01.cpp declares this global (defined in fceu.cpp).
extern u64 xoroshiro128plus_next();  // deterministic random

namespace {

// ---------------------------------------------------------------------------
// origF19 (iNES 181 / 185 + UNIF 13in1JY110 board 609)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f19;

// Reused plan buffer (single-threaded emulator path).  Every Rust entry point
// resets plan.len at its start.
Plan g_plan_f19{};

void F19RustWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF19Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F19_WRITE, F19RustWrite},
};

fceu11::mapper_exec::Env make_env_f19() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f19, "mapper p3c f19 rust", nullptr, 0, kF19Writes,
        sizeof(kF19Writes) / sizeof(kF19Writes[0]));
}

void forward_write_f19(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state_f19.ctx) {
        FCEU_PrintError("mapper p3c f19 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f19.ctx, A, V, 0, &g_plan_f19);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f19 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f19.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f19, make_env_f19());
}

void F19RustWrite(uint32_t A, uint8_t V) {
    forward_write_f19(A, V, FCEUX11_MAPPER_HANDLER_P3_F19_WRITE);
}

// ---------------------------------------------------------------------------
// origF20 (iNES 77 + UNIF Ghostbusters63in1 board 610)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f20;
Plan g_plan_f20{};

// 610 read thunk: legacy BMCGhostbusters63in1Read checks the BANK cell.
// Resolved from the registered ex-state cells at init time.
uint8_t* g_f20_bank = nullptr;

void F20M77Write(uint32_t A, uint8_t V);
void F20GhostWrite(uint32_t A, uint8_t V);
uint8_t F20GhostRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kF20Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ, F20GhostRead},
};

const fceu11::mapper_exec::WriteHandlerEntry kF20Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE, F20M77Write},
    {FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE, F20GhostWrite},
};

fceu11::mapper_exec::Env make_env_f20() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f20, "mapper p3c f20 rust", kF20Reads,
        sizeof(kF20Reads) / sizeof(kF20Reads[0]), kF20Writes,
        sizeof(kF20Writes) / sizeof(kF20Writes[0]));
}

// Legacy BMCGhostbusters63in1Read: bank == 1 returns the CPU data bus, every
// other bank falls through to CartBR.
uint8_t F20GhostRead(uint32_t A) {
    if (g_f20_bank && *g_f20_bank == 1) return g_cpu.native_layout().DB;
    return CartBR(A);
}

void forward_write_f20(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state_f20.ctx) {
        FCEU_PrintError("mapper p3c f20 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f20.ctx, A, V, 0, &g_plan_f20);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f20 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f20.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f20, make_env_f20());
}

void F20M77Write(uint32_t A, uint8_t V) {
    forward_write_f20(A, V, FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE);
}

void F20GhostWrite(uint32_t A, uint8_t V) {
    forward_write_f20(A, V, FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE);
}

// ---------------------------------------------------------------------------
// origF21 (iNES 103 + UNIF KS7030 board 611)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f21;
Plan g_plan_f21{};

// 103 / KS7030 WRAM cell (found by tag after register_cells).  The legacy RAM
// handlers write into and read from this buffer directly; the register
// handlers move bytes through the Rust state machine.
uint8_t* g_f21_wram = nullptr;
uint32_t g_f21_wram_len = 0;

void F21M103Write0(uint32_t A, uint8_t V);
void F21M103Write1(uint32_t A, uint8_t V);
void F21M103Write2(uint32_t A, uint8_t V);
void F21KsWrite0(uint32_t A, uint8_t V);
void F21KsWrite1(uint32_t A, uint8_t V);
void F21M103RamWrite0(uint32_t A, uint8_t V);
void F21M103RamWrite1(uint32_t A, uint8_t V);
void F21KsRamWrite0(uint32_t A, uint8_t V);
void F21KsRamWrite1(uint32_t A, uint8_t V);
uint8_t F21KsRamRead0(uint32_t A);
uint8_t F21KsRamRead1(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kF21Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0, F21KsRamRead0},
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1, F21KsRamRead1},
};

const fceu11::mapper_exec::WriteHandlerEntry kF21Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0, F21M103RamWrite0},
    {FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1, F21M103RamWrite1},
    {FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0, F21M103Write0},
    {FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1, F21M103Write1},
    {FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2, F21M103Write2},
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0, F21KsRamWrite0},
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1, F21KsRamWrite1},
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0, F21KsWrite0},
    {FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1, F21KsWrite1},
};

fceu11::mapper_exec::Env make_env_f21() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f21, "mapper p3c f21 rust", kF21Reads,
        sizeof(kF21Reads) / sizeof(kF21Reads[0]), kF21Writes,
        sizeof(kF21Writes) / sizeof(kF21Writes[0]));
}

// Legacy M103RamWrite0: WRAM[A & 0x1FFF] = V.
void F21M103RamWrite0(uint32_t A, uint8_t V) {
    if (!g_f21_wram) return;
    const uint32_t idx = A & 0x1FFF;
    if (idx < g_f21_wram_len) g_f21_wram[idx] = V;
}

// Legacy M103RamWrite1: WRAM[0x2000 + ((A - 0xB800) & 0x1FFF)] = V.
void F21M103RamWrite1(uint32_t A, uint8_t V) {
    if (!g_f21_wram) return;
    const uint32_t idx = 0x2000 + ((A - 0xB800) & 0x1FFF);
    if (idx < g_f21_wram_len) g_f21_wram[idx] = V;
}

// Legacy UNLKS7030RamWrite0: 6000-6BFF RAM, 6C00-6FFF -> CartBW(C800+),
// 7000-7FFF -> CartBW(B800+).
void F21KsRamWrite0(uint32_t A, uint8_t V) {
    if ((A >= 0x6000) && (A <= 0x6BFF)) {
        const uint32_t idx = A - 0x6000;
        if (g_f21_wram && idx < g_f21_wram_len) g_f21_wram[idx] = V;
    } else if ((A >= 0x6C00) && (A <= 0x6FFF)) {
        CartBW(0xC800 + (A - 0x6C00), V);
    } else if ((A >= 0x7000) && (A <= 0x7FFF)) {
        CartBW(0xB800 + (A - 0x7000), V);
    }
}

// Legacy UNLKS7030RamWrite1: B800-BFFF RAM, C000-CBFF -> CartBW(CC00+),
// CC00-D7FF RAM.
void F21KsRamWrite1(uint32_t A, uint8_t V) {
    if ((A >= 0xB800) && (A <= 0xBFFF)) {
        const uint32_t idx = 0x0C00 + (A - 0xB800);
        if (g_f21_wram && idx < g_f21_wram_len) g_f21_wram[idx] = V;
    } else if ((A >= 0xC000) && (A <= 0xCBFF)) {
        CartBW(0xCC00 + (A - 0xC000), V);
    } else if ((A >= 0xCC00) && (A <= 0xD7FF)) {
        const uint32_t idx = 0x1400 + (A - 0xCC00);
        if (g_f21_wram && idx < g_f21_wram_len) g_f21_wram[idx] = V;
    }
}

// Legacy UNLKS7030RamRead0.
uint8_t F21KsRamRead0(uint32_t A) {
    if ((A >= 0x6000) && (A <= 0x6BFF)) {
        const uint32_t idx = A - 0x6000;
        return (g_f21_wram && idx < g_f21_wram_len) ? g_f21_wram[idx] : 0;
    }
    if ((A >= 0x6C00) && (A <= 0x6FFF)) {
        return CartBR(0xC800 + (A - 0x6C00));
    }
    if ((A >= 0x7000) && (A <= 0x7FFF)) {
        return CartBR(0xB800 + (A - 0x7000));
    }
    return 0;
}

// Legacy UNLKS7030RamRead1.
uint8_t F21KsRamRead1(uint32_t A) {
    if ((A >= 0xB800) && (A <= 0xBFFF)) {
        const uint32_t idx = 0x0C00 + (A - 0xB800);
        return (g_f21_wram && idx < g_f21_wram_len) ? g_f21_wram[idx] : 0;
    }
    if ((A >= 0xC000) && (A <= 0xCBFF)) {
        return CartBR(0xCC00 + (A - 0xC000));
    }
    if ((A >= 0xCC00) && (A <= 0xD7FF)) {
        const uint32_t idx = 0x1400 + (A - 0xCC00);
        return (g_f21_wram && idx < g_f21_wram_len) ? g_f21_wram[idx] : 0;
    }
    return 0;
}

void forward_write_f21(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state_f21.ctx) {
        FCEU_PrintError("mapper p3c f21 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f21.ctx, A, V, 0, &g_plan_f21);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f21 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f21.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f21, make_env_f21());
}

void F21M103Write0(uint32_t A, uint8_t V) {
    forward_write_f21(A, V, FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0);
}

void F21M103Write1(uint32_t A, uint8_t V) {
    forward_write_f21(A, V, FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1);
}

void F21M103Write2(uint32_t A, uint8_t V) {
    forward_write_f21(A, V, FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2);
}

void F21KsWrite0(uint32_t A, uint8_t V) {
    forward_write_f21(A, V, FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0);
}

void F21KsWrite1(uint32_t A, uint8_t V) {
    forward_write_f21(A, V, FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1);
}

// ---------------------------------------------------------------------------
// origF43 (UNIF RT-01 board 612)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f43;
Plan g_plan_f43{};

uint8_t F43WeakRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kF43Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F43_READ, F43WeakRead},
};

fceu11::mapper_exec::Env make_env_f43() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f43, "mapper p3c f43 rust", kF43Reads,
        sizeof(kF43Reads) / sizeof(kF43Reads[0]), nullptr, 0);
}

// Legacy UNLRT01Read: "weak bits" in $CE80-$CEFF and $FE80-$FEFF, CartBR
// everywhere else.
uint8_t F43WeakRead(uint32_t A) {
    if (((A >= 0xCE80) && (A < 0xCF00)) ||
        ((A >= 0xFE80) && (A < 0xFF00))) {
        return static_cast<uint8_t>(0xF2 | (xoroshiro128plus_next() & 0x0D));
    }
    return CartBR(A);
}

// ---------------------------------------------------------------------------
// origF44 (UNIF DREAMTECH01 board 613)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f44;
Plan g_plan_f44{};

void F44Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF44Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F44_WRITE, F44Write},
};

fceu11::mapper_exec::Env make_env_f44() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f44, "mapper p3c f44 rust", nullptr, 0, kF44Writes,
        sizeof(kF44Writes) / sizeof(kF44Writes[0]));
}

void forward_write_f44(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state_f44.ctx) {
        FCEU_PrintError("mapper p3c f44 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f44.ctx, A, V, 0, &g_plan_f44);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f44 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f44.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f44, make_env_f44());
}

void F44Write(uint32_t A, uint8_t V) {
    forward_write_f44(A, V, FCEUX11_MAPPER_HANDLER_P3_F44_WRITE);
}

// ---------------------------------------------------------------------------
// origF45 (UNIF NovelDiamond9999999in1 board 614)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f45;
Plan g_plan_f45{};

void F45Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF45Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F45_WRITE, F45Write},
};

fceu11::mapper_exec::Env make_env_f45() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f45, "mapper p3c f45 rust", nullptr, 0, kF45Writes,
        sizeof(kF45Writes) / sizeof(kF45Writes[0]));
}

void forward_write_f45(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state_f45.ctx) {
        FCEU_PrintError("mapper p3c f45 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f45.ctx, A, V, 0, &g_plan_f45);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f45 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f45.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f45, make_env_f45());
}

void F45Write(uint32_t A, uint8_t V) {
    forward_write_f45(A, V, FCEUX11_MAPPER_HANDLER_P3_F45_WRITE);
}

// ---------------------------------------------------------------------------
// origF46 (UNIF MARIO1-MALEE2 board 615) -- no board write/read thunks; the
// family only installs CartBR / CartBW (shared ids 0).
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f46;

fceu11::mapper_exec::Env make_env_f46() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f46, "mapper p3c f46 rust", nullptr, 0, nullptr, 0);
}

// ---------------------------------------------------------------------------
// origF49 (UNIF SB-2000 board 616)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_state_f49;
Plan g_plan_f49{};

// SB-2000 WRAM cell (found by tag after register_cells): the legacy Init fills
// it with FCEU_MemoryRand and hands it to addSaveGameBuf when info->battery.
uint8_t* g_f49_wram = nullptr;
uint32_t g_f49_wram_len = 0;

uint8_t F49Read(uint32_t A);
void F49Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::ReadHandlerEntry kF49Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F49_READ, F49Read},
};

const fceu11::mapper_exec::WriteHandlerEntry kF49Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3_F49_WRITE, F49Write},
};

fceu11::mapper_exec::Env make_env_f49() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state_f49, "mapper p3c f49 rust", kF49Reads,
        sizeof(kF49Reads) / sizeof(kF49Reads[0]), kF49Writes,
        sizeof(kF49Writes) / sizeof(kF49Writes[0]));
}

// Legacy UNLSB2000Read.
uint8_t F49Read(uint32_t A) {
    switch (A) {
    case 0x4033:  // IRQ flags
        X6502_IRQEnd(FCEU_IQFCOUNT);
        return 0xFF;
    default:
        FCEU_printf("unk read: %04x\n", A);
        return 0xFF;
    }
}

// Legacy UNLSB2000Write: $4027 PCM writes hit the APU bus directly; every
// other address goes through the Rust state machine (handler 231).
void F49Write(uint32_t A, uint8_t V) {
    if (A == 0x4027) {  // PCM output
        fceu11::g_bus.write(0x4015, 0x10);
        fceu11::g_bus.write(0x4011, static_cast<uint8_t>(V >> 1));
        return;
    }
    if (!g_state_f49.ctx) {
        FCEU_PrintError("mapper p3c f49 rust: write without a context (handler %u)",
                        static_cast<unsigned>(FCEUX11_MAPPER_HANDLER_P3_F49_WRITE));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state_f49.ctx, A, V, 0, &g_plan_f49);
    if (rc != 0) {
        FCEU_PrintError("mapper p3c f49 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(FCEUX11_MAPPER_HANDLER_P3_F49_WRITE));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan_f49.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan_f49, make_env_f49());
}

}  // namespace

void fceu11::F19RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f19);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f19, spec, "mapper p3c f19 rust",
                                       &init)) {
        return;
    }

    // Ex-state cells in legacy registration order: DREG for 181/185;
    // BNM, BMV, PRGB for UNIF 13in1JY110.
    mapper_bridge::register_cells(init);

    // Legacy Init calls SetupCartCHRMapping(0x10, DummyCHR, 8192, 0) for
    // 181/185; the Rust board emits op 23 in begin().  UNIF 13in1JY110 has no
    // Init-phase mapping, so begin() is an empty plan there.
    if (!mapper_bridge::apply_begin(g_state_f19, "mapper p3c f19 rust",
                                    make_env_f19())) {
        return;
    }

    if (info) {
        info->Power = F19RustPower;
        // Legacy 185.cpp sets info->Close = MClose for iNES 181/185 only;
        // bmc13in1jy110.cpp sets Power + GameStateRestore and leaves Close
        // null, so board 609 must not install a Close hook.
        if (board != 609u) {
            info->Close = F19RustClose;
        }
        // No Reset: legacy 185.cpp / bmc13in1jy110.cpp set none.
    }
    GameStateRestore = F19RustStateRestore;
}

void fceu11::F19RustPower(void) {
    mapper_bridge::apply_power(g_state_f19, "mapper p3c f19 rust", make_env_f19());
}

void fceu11::F19RustClose(void) {
    // Deliberately a no-op (same parity decision as LatchRustClose):
    //   * with a cart object installed the loader overwrites info->Close with
    //     CartInfo_CloseForward, so legacy MClose (DummyCHR_owner.reset) did
    //     not run on the cart path either;
    //   * the Rust context owns the DummyCHR buffer and is released by the
    //     next F19RustInit (mapper_bridge::release), exactly like legacy when
    //     Mapper181_Init / Mapper185_Init reassigned DummyCHR_owner.
}

void fceu11::F19RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f19, "mapper p3c f19 rust",
                                make_env_f19());
}

void fceu11::F20RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f20);
    g_f20_bank = nullptr;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f20, spec, "mapper p3c f20 rust",
                                       &init)) {
        return;
    }

    // Ex-state cells in legacy registration order: 77 CRAM(6144), LATC(1);
    // 610 CROM(8192), REGS(2), BANK(1).
    mapper_bridge::register_cells(init);

    // Legacy Mapper77_Init / BMCGhostbusters63in1_Init allocate the chip
    // buffer with FCEU_gmalloc_unique, which fills it through
    // FCEU_MemoryRand(ptr, size, true).  Replay that fill on the Rust cell so
    // every RAMInitOption matches legacy (F47 precedent); the default option
    // (0) fills zero, which is also the Rust cell's initial state.
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (!init.cells || !init.cells[i].tag || !init.cells[i].ptr) {
            continue;
        }
        const bool is_chip = (board == 610u)
            ? (std::strcmp(init.cells[i].tag, "CROM") == 0)
            : (std::strcmp(init.cells[i].tag, "CRAM") == 0);
        if (is_chip) {
            FCEU_MemoryRand(init.cells[i].ptr, init.cells[i].len, true);
        }
        // Resolve the 610 BANK cell for the ghost read thunk.
        if (std::strcmp(init.cells[i].tag, "BANK") == 0) {
            g_f20_bank = init.cells[i].ptr;
        }
    }

    // Legacy Init calls SetupCartCHRMapping(0x10, CHRRAM, 6144, 1) for 77 and
    // SetupCartPRGMapping(0x10, CHRROM, 8192, 0) for 610; the Rust board emits
    // op 23 / op 22 in begin().
    if (!mapper_bridge::apply_begin(g_state_f20, "mapper p3c f20 rust",
                                    make_env_f20())) {
        return;
    }

    if (info) {
        info->Power = F20RustPower;
        info->Close = F20RustClose;
        // Only UNIF Ghostbusters63in1 installs a Reset hook (legacy
        // BMCGhostbusters63in1Reset); iNES 77 has none.
        if (board == 610u) {
            info->Reset = F20RustReset;
        }
    }
    GameStateRestore = F20RustStateRestore;
}

void fceu11::F20RustPower(void) {
    mapper_bridge::apply_power(g_state_f20, "mapper p3c f20 rust", make_env_f20());
}

void fceu11::F20RustReset(void) {
    mapper_bridge::apply_reset(g_state_f20, "mapper p3c f20 rust", make_env_f20());
}

void fceu11::F20RustClose(void) {
    // Deliberately a no-op (same parity decision as F19RustClose): the loader
    // overwrites info->Close when a cart object is installed and the Rust
    // context owns both dummy buffers, released at the next F20RustInit.
}

void fceu11::F20RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f20, "mapper p3c f20 rust",
                                make_env_f20());
}

void fceu11::F21RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f21);
    g_f21_wram = nullptr;
    g_f21_wram_len = 0;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f21, spec, "mapper p3c f21 rust",
                                       &init)) {
        return;
    }

    // Ex-state cells in legacy registration order: 103 WRAM(16384), REG0,
    // REG1, REG2; 611 WRAM(8192), REG0, REG1.
    mapper_bridge::register_cells(init);

    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (init.cells && init.cells[i].tag && init.cells[i].ptr &&
            std::strcmp(init.cells[i].tag, "WRAM") == 0) {
            g_f21_wram = init.cells[i].ptr;
            g_f21_wram_len = init.cells[i].len;
        }
    }

    // Legacy 103 / KS7030 allocate WRAM with FCEU_gmalloc_unique, which fills
    // it through FCEU_MemoryRand(ptr, size, true).  Replay the fill on the
    // Rust WRAM cell so every RAMInitOption matches legacy (F47 precedent);
    // the default option (0) fills zero, also the Rust cell's initial value.
    if (g_f21_wram && g_f21_wram_len) {
        FCEU_MemoryRand(g_f21_wram, g_f21_wram_len, true);
    }

    // Legacy 103 Init calls SetupCartPRGMapping(0x10, WRAM, 16384, 1); the Rust
    // board emits op 22 in begin().  UNIF KS7030 has no Init-phase mapping.
    if (!mapper_bridge::apply_begin(g_state_f21, "mapper p3c f21 rust",
                                    make_env_f21())) {
        return;
    }

    if (info) {
        info->Power = F21RustPower;
        info->Close = F21RustClose;
        // No Reset: legacy 103.cpp / ks7030.cpp set none.
    }
    GameStateRestore = F21RustStateRestore;
}

void fceu11::F21RustPower(void) {
    mapper_bridge::apply_power(g_state_f21, "mapper p3c f21 rust", make_env_f21());
}

void fceu11::F21RustClose(void) {
    // Deliberately a no-op (same parity decision as F19RustClose): the loader
    // overwrites info->Close when a cart object is installed and the Rust
    // context owns the WRAM cell, released at the next F21RustInit.
}

void fceu11::F21RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f21, "mapper p3c f21 rust",
                                make_env_f21());
}

void fceu11::F43RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f43);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f43, spec, "mapper p3c f43 rust",
                                       &init)) {
        return;
    }

    // No ex-state cells (legacy RT-01 registers none).
    mapper_bridge::register_cells(init);

    // Legacy UNLRT01_Init has no Init-phase mapping; the Rust begin is empty.
    if (!mapper_bridge::apply_begin(g_state_f43, "mapper p3c f43 rust",
                                    make_env_f43())) {
        return;
    }

    if (info) {
        info->Power = F43RustPower;
        // No Reset / Close / GameStateRestore: legacy UNLRT01_Init sets only
        // info->Power.
    }
}

void fceu11::F43RustPower(void) {
    mapper_bridge::apply_power(g_state_f43, "mapper p3c f43 rust", make_env_f43());
}

void fceu11::F44RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f44);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f44, spec, "mapper p3c f44 rust",
                                       &init)) {
        return;
    }

    // Ex-state cell: LATC(1), registered in legacy order.
    mapper_bridge::register_cells(init);

    // Legacy DreamTech01_Init has no Init-phase mapping; begin is empty.
    if (!mapper_bridge::apply_begin(g_state_f44, "mapper p3c f44 rust",
                                    make_env_f44())) {
        return;
    }

    if (info) {
        info->Power = F44RustPower;
        // No Reset / Close: legacy DreamTech01_Init sets neither.
    }
    GameStateRestore = F44RustStateRestore;
}

void fceu11::F44RustPower(void) {
    mapper_bridge::apply_power(g_state_f44, "mapper p3c f44 rust", make_env_f44());
}

void fceu11::F44RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f44, "mapper p3c f44 rust",
                                make_env_f44());
}

void fceu11::F45RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f45);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f45, spec, "mapper p3c f45 rust",
                                       &init)) {
        return;
    }

    // Ex-state cell: L1(1), registered in legacy order.
    mapper_bridge::register_cells(init);

    // Legacy Novel_Init has no Init-phase mapping; begin is empty.
    if (!mapper_bridge::apply_begin(g_state_f45, "mapper p3c f45 rust",
                                    make_env_f45())) {
        return;
    }

    if (info) {
        info->Power = F45RustPower;
        // No Reset / Close: legacy Novel_Init sets neither.
    }
    GameStateRestore = F45RustStateRestore;
}

void fceu11::F45RustPower(void) {
    mapper_bridge::apply_power(g_state_f45, "mapper p3c f45 rust", make_env_f45());
}

void fceu11::F45RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f45, "mapper p3c f45 rust",
                                make_env_f45());
}

void fceu11::F46RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f46);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f46, spec, "mapper p3c f46 rust",
                                       &init)) {
        return;
    }

    // Ex-state cell: WRAM(2048), registered in legacy order.
    mapper_bridge::register_cells(init);

    // Legacy MALEE_Init calls FCEU_MemoryRand(WRAM, sizeof(WRAM), true).
    // Replay the fill on the Rust WRAM cell so every RAMInitOption matches
    // legacy (F47 precedent); the default option (0) fills zero, also the
    // Rust cell's initial value.
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (init.cells && init.cells[i].tag && init.cells[i].ptr &&
            std::strcmp(init.cells[i].tag, "WRAM") == 0) {
            FCEU_MemoryRand(init.cells[i].ptr, init.cells[i].len, true);
        }
    }

    // Legacy MALEE_Init calls SetupCartPRGMapping(0x10, WRAM, 2048, 1); the
    // Rust board emits op 22 in begin().
    if (!mapper_bridge::apply_begin(g_state_f46, "mapper p3c f46 rust",
                                    make_env_f46())) {
        return;
    }

    if (info) {
        info->Power = F46RustPower;
        // No Reset / Close / GameStateRestore: legacy MALEE_Init sets only
        // info->Power.
    }
}

void fceu11::F46RustPower(void) {
    mapper_bridge::apply_power(g_state_f46, "mapper p3c f46 rust", make_env_f46());
}

void fceu11::F49RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state_f49);
    g_f49_wram = nullptr;
    g_f49_wram_len = 0;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state_f49, spec, "mapper p3c f49 rust",
                                       &init)) {
        return;
    }

    // Ex-state cells in legacy order: WRAM(524288), PREG(8), IRQA(1),
    // IRQC(2), IRQL(2).
    mapper_bridge::register_cells(init);

    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (init.cells && init.cells[i].tag && init.cells[i].ptr &&
            std::strcmp(init.cells[i].tag, "WRAM") == 0) {
            g_f49_wram = init.cells[i].ptr;
            g_f49_wram_len = init.cells[i].len;
        }
    }

    // Legacy UNLSB2000_Init allocates WRAM with FCEU_gmalloc_unique, which
    // fills it through FCEU_MemoryRand(ptr, size, true).  Replay the fill on
    // the Rust WRAM cell so every RAMInitOption matches legacy (F47
    // precedent); the default option (0) fills zero.
    if (g_f49_wram && g_f49_wram_len) {
        FCEU_MemoryRand(g_f49_wram, g_f49_wram_len, true);
    }

    // Legacy UNLSB2000_Init calls SetupCartPRGMapping(0x10, WRAM, 524288, 1);
    // the Rust board emits op 22 in begin().
    if (!mapper_bridge::apply_begin(g_state_f49, "mapper p3c f49 rust",
                                    make_env_f49())) {
        return;
    }

    if (info) {
        info->Reset = F49RustReset;
        info->Power = F49RustPower;
        info->Close = F49RustClose;
        // Legacy UNLSB2000_Init hands the WRAM buffer to the battery save
        // system when info->battery is set.
        if (info->battery && g_f49_wram && g_f49_wram_len) {
            info->addSaveGameBuf(g_f49_wram, g_f49_wram_len);
        }
    }
    GameStateRestore = F49RustStateRestore;
}

void fceu11::F49RustPower(void) {
    mapper_bridge::apply_power(g_state_f49, "mapper p3c f49 rust", make_env_f49());
}

void fceu11::F49RustReset(void) {
    mapper_bridge::apply_reset(g_state_f49, "mapper p3c f49 rust", make_env_f49());
}

void fceu11::F49RustClose(void) {
    // Deliberately a no-op (same parity decision as F19RustClose): the loader
    // overwrites info->Close when a cart object is installed and the Rust
    // context owns the WRAM cell, released at the next F49RustInit.
}

void fceu11::F49RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state_f49, "mapper p3c f49 rust",
                                make_env_f49());
}
