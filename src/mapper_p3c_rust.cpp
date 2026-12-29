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
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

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
    // 610 CROM(8192), REGS(2), BANK(1).  All buffers are zero-initialised by
    // the Rust StateCells owner (the probe-captured legacy buffers were zero).
    mapper_bridge::register_cells(init);

    // Resolve the 610 BANK cell for the ghost read thunk.
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (init.cells && init.cells[i].tag && init.cells[i].ptr &&
            std::strcmp(init.cells[i].tag, "BANK") == 0) {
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
