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
// mapper_p3a_rust.cpp -- P3 batch 2 worker A: origF02 / origF06 / origF07 on
// the Rust backend.
//
// This file is the one translation unit that calls the mapper C ABI for these
// three families.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/{f02,f06,f07}.rs; this bridge
// only registers the legacy ex-state cells, forwards the write / read windows
// through one distinct C++ thunk per handler id, and exposes the Power /
// Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   147 F02_M151_WRITE   148 F02_M166_WRITE   149 F02_M206_WRITE
//   150 F02_M226_WRITE   151 F02_M230_WRITE   152 F02_M244_WRITE
//   153 F02_M354_WRITE   154 F02_M12IN1_WRITE
//   169 F06_M175_READ    170 F06_M175_WRITE1  171 F06_M175_WRITE2
//   172 F06_M193_WRITE   173 F06_M221_WRITE_CMD  174 F06_M221_WRITE_BANK
//   175 F06_M232_WRITE_BANK  176 F06_M232_WRITE_PREG
//   177 F06_M234_READ_BANK   178 F06_M234_READ_PREG
//   179 F06_AC08_MIRR    180 F06_AC08_WRITE
//   181 F06_BMC64_WRITE_LO   182 F06_BMC64_WRITE_HI
//   183 F06_KS7010_WRITE
//   184 F07_KS7013B_LO_WRITE   185 F07_KS7013B_HI_WRITE

#include "mapper_p3a_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h
#include "bus.h"                  // fceu11::g_bus (chr_size)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// ---- origF02 --------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_f02_state;

// Reused plan buffer (single-threaded emulator path).  Every Rust entry point
// resets plan.len at its start.
Plan g_f02_plan{};

void F02M151Write(uint32_t A, uint8_t V);
void F02M166Write(uint32_t A, uint8_t V);
void F02M206Write(uint32_t A, uint8_t V);
void F02M226Write(uint32_t A, uint8_t V);
void F02M230Write(uint32_t A, uint8_t V);
void F02M244Write(uint32_t A, uint8_t V);
void F02M354Write(uint32_t A, uint8_t V);
void F02M12in1Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF02Writes[] = {
    {FCEUX11_MAPPER_HANDLER_F02_M151_WRITE, F02M151Write},
    {FCEUX11_MAPPER_HANDLER_F02_M166_WRITE, F02M166Write},
    {FCEUX11_MAPPER_HANDLER_F02_M206_WRITE, F02M206Write},
    {FCEUX11_MAPPER_HANDLER_F02_M226_WRITE, F02M226Write},
    {FCEUX11_MAPPER_HANDLER_F02_M230_WRITE, F02M230Write},
    {FCEUX11_MAPPER_HANDLER_F02_M244_WRITE, F02M244Write},
    {FCEUX11_MAPPER_HANDLER_F02_M354_WRITE, F02M354Write},
    {FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE, F02M12in1Write},
};

fceu11::mapper_exec::Env make_env_f02() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f02_state, "mapper origF02 rust", nullptr, 0, kF02Writes,
        sizeof(kF02Writes) / sizeof(kF02Writes[0]));
}

void forward_f02_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f02_state.ctx) {
        FCEU_PrintError("mapper origF02 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_f02_state.ctx, A, V, 0, &g_f02_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper origF02 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f02_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f02_plan, make_env_f02());
}

void F02M151Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M151_WRITE);
}
void F02M166Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M166_WRITE);
}
void F02M206Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M206_WRITE);
}
void F02M226Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M226_WRITE);
}
void F02M230Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M230_WRITE);
}
void F02M244Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M244_WRITE);
}
void F02M354Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M354_WRITE);
}
void F02M12in1Write(uint32_t A, uint8_t V) {
    forward_f02_write(A, V, FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE);
}

// ---- origF06 --------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_f06_state;

// Reused plan buffer (single-threaded emulator path).
Plan g_f06_plan{};

uint8_t F06M175Read(uint32_t A);
uint8_t F06M234ReadBank(uint32_t A);
uint8_t F06M234ReadPreg(uint32_t A);
void F06M175Write1(uint32_t A, uint8_t V);
void F06M175Write2(uint32_t A, uint8_t V);
void F06M193Write(uint32_t A, uint8_t V);
void F06M221WriteCmd(uint32_t A, uint8_t V);
void F06M221WriteBank(uint32_t A, uint8_t V);
void F06M232WriteBank(uint32_t A, uint8_t V);
void F06M232WritePreg(uint32_t A, uint8_t V);
void F06AC08Mirr(uint32_t A, uint8_t V);
void F06AC08Write(uint32_t A, uint8_t V);
void F06Bmc64WriteLo(uint32_t A, uint8_t V);
void F06Bmc64WriteHi(uint32_t A, uint8_t V);
void F06Ks7010Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::ReadHandlerEntry kF06Reads[] = {
    {FCEUX11_MAPPER_HANDLER_F06_M175_READ, F06M175Read},
    {FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK, F06M234ReadBank},
    {FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG, F06M234ReadPreg},
};

const fceu11::mapper_exec::WriteHandlerEntry kF06Writes[] = {
    {FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1, F06M175Write1},
    {FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2, F06M175Write2},
    {FCEUX11_MAPPER_HANDLER_F06_M193_WRITE, F06M193Write},
    {FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD, F06M221WriteCmd},
    {FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK, F06M221WriteBank},
    {FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK, F06M232WriteBank},
    {FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG, F06M232WritePreg},
    {FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR, F06AC08Mirr},
    {FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE, F06AC08Write},
    {FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO, F06Bmc64WriteLo},
    {FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI, F06Bmc64WriteHi},
    {FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE, F06Ks7010Write},
};

fceu11::mapper_exec::Env make_env_f06() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f06_state, "mapper origF06 rust", kF06Reads,
        sizeof(kF06Reads) / sizeof(kF06Reads[0]), kF06Writes,
        sizeof(kF06Writes) / sizeof(kF06Writes[0]));
}

void forward_f06_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f06_state.ctx) {
        FCEU_PrintError("mapper origF06 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_f06_state.ctx, A, V, 0, &g_f06_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper origF06 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f06_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f06_plan, make_env_f06());
}

void forward_f06_read(uint32_t A, uint8_t bus_value, uint8_t handler_id) {
    if (!g_f06_state.ctx) {
        FCEU_PrintError("mapper origF06 rust: read without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_read(g_f06_state.ctx, A, bus_value, &g_f06_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper origF06 rust: read failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f06_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f06_plan, make_env_f06());
}

void F06M175Write1(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1);
}
void F06M175Write2(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2);
}
void F06M193Write(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M193_WRITE);
}
void F06M221WriteCmd(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD);
}
void F06M221WriteBank(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK);
}
void F06M232WriteBank(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK);
}
void F06M232WritePreg(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG);
}
void F06AC08Mirr(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR);
}
void F06AC08Write(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE);
}
void F06Bmc64WriteLo(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO);
}
void F06Bmc64WriteHi(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI);
}
void F06Ks7010Write(uint32_t A, uint8_t V) {
    forward_f06_write(A, V, FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE);
}

// Legacy M175Read: clear delay and re-sync on A == $FFFC, then CartBR(A).
uint8_t F06M175Read(uint32_t A) {
    forward_f06_read(A, 0, FCEUX11_MAPPER_HANDLER_F06_M175_READ);
    return CartBR(A);
}
// Legacy M234ReadBank: sample CartBR(A) first, latch BANK while it is zero.
uint8_t F06M234ReadBank(uint32_t A) {
    const uint8_t r = CartBR(A);
    forward_f06_read(A, r, FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK);
    return r;
}
// Legacy M234ReadPreg: sample CartBR(A) first, then latch PREG unconditionally.
uint8_t F06M234ReadPreg(uint32_t A) {
    const uint8_t r = CartBR(A);
    forward_f06_read(A, r, FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG);
    return r;
}

// ---- origF07 --------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_f07_state;

// Reused plan buffer (single-threaded emulator path).
Plan g_f07_plan{};

void F07Ks7013BLoWrite(uint32_t A, uint8_t V);
void F07Ks7013BHiWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF07Writes[] = {
    {FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE, F07Ks7013BLoWrite},
    {FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE, F07Ks7013BHiWrite},
};

fceu11::mapper_exec::Env make_env_f07() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f07_state, "mapper origF07 rust", nullptr, 0, kF07Writes,
        sizeof(kF07Writes) / sizeof(kF07Writes[0]));
}

void forward_f07_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f07_state.ctx) {
        FCEU_PrintError("mapper origF07 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_f07_state.ctx, A, V, 0, &g_f07_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper origF07 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f07_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f07_plan, make_env_f07());
}

void F07Ks7013BLoWrite(uint32_t A, uint8_t V) {
    forward_f07_write(A, V, FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE);
}
void F07Ks7013BHiWrite(uint32_t A, uint8_t V) {
    forward_f07_write(A, V, FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE);
}

}  // namespace

void fceu11::F02RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f02_state);

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Mapper 354's Sync passes the engine CHRsize[0] to
    // SetupCartCHRMapping; the spec carries it in KiB (same precedent as
    // F05 / M90).
    spec.chr_kb = fceu11::g_bus.chr_size()[0] / 1024u;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f02_state, spec, "mapper origF02 rust",
                                       &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    if (info) {
        info->Power = F02RustPower;
        // Legacy installs Reset only on 233 / 230 / 354.
        if (board == 233 || board == 230 || board == 354) {
            info->Reset = F02RustReset;
        }
    }
    GameStateRestore = F02RustStateRestore;
}

void fceu11::F02RustPower(void) {
    mapper_bridge::apply_power(g_f02_state, "mapper origF02 rust", make_env_f02());
}

void fceu11::F02RustReset(void) {
    mapper_bridge::apply_reset(g_f02_state, "mapper origF02 rust", make_env_f02());
}

void fceu11::F02RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f02_state, "mapper origF02 rust", make_env_f02());
}

void fceu11::F06RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f06_state);

    MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f06_state, spec, "mapper origF06 rust",
                                       &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    if (info) {
        info->Power = F06RustPower;
        // Legacy installs Reset only on 193 / 221 / 234 / 603.
        if (board == 193 || board == 221 || board == 234 || board == 603) {
            info->Reset = F06RustReset;
        }
    }
    GameStateRestore = F06RustStateRestore;
}

void fceu11::F06RustPower(void) {
    mapper_bridge::apply_power(g_f06_state, "mapper origF06 rust", make_env_f06());
}

void fceu11::F06RustReset(void) {
    mapper_bridge::apply_reset(g_f06_state, "mapper origF06 rust", make_env_f06());
}

void fceu11::F06RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f06_state, "mapper origF06 rust", make_env_f06());
}

void fceu11::F07RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f07_state);

    MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f07_state, spec, "mapper origF07 rust",
                                       &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    if (info) {
        info->Power = F07RustPower;
        // Legacy UNLKS7013B_Init installs Reset unconditionally.
        info->Reset = F07RustReset;
    }
    GameStateRestore = F07RustStateRestore;
}

void fceu11::F07RustPower(void) {
    mapper_bridge::apply_power(g_f07_state, "mapper origF07 rust", make_env_f07());
}

void fceu11::F07RustReset(void) {
    mapper_bridge::apply_reset(g_f07_state, "mapper origF07 rust", make_env_f07());
}

void fceu11::F07RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f07_state, "mapper origF07 rust", make_env_f07());
}
