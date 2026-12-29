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
// mapper_p3b_rust.cpp -- P3 batch 2 worker B: origF11 (current generator F09)
// on the Rust backend.
//
// This file is the one translation unit that calls the mapper C ABI for the
// origF11 boards.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f11.rs; this bridge only:
//
//   * registers the legacy-order ex-state cells through register_cells and
//     remembers the cell addresses the C++ read handlers need;
//   * forwards every write window to fceux11_mapper_write through the
//     pre-allocated handler ids 186..=199;
//   * serves the four legacy read handlers from the Rust-owned cells
//     (22211 low read, 216 $5000 read, 225 low read, 228 RAM read);
//   * exposes the Power / Reset / StateRestore phase thunks (Reset is wired
//     only for 28 / 225 / 255 / 228, matching legacy info->Reset).
//
// Handler id allocation (global, frozen, origF11 block 186..=199):
//   186 F11_M28_WRITE_EXP     187 F11_M28_WRITE_PRG
//   188 F11_M22211_WRITE_LO   189 F11_M22211_WRITE_HI  190 F11_M22211_READ_LO
//   191 F11_M216_WRITE_5000   192 F11_M216_WRITE_HI    193 F11_M216_READ_5000
//   194 F11_M225_WRITE_LO     195 F11_M225_WRITE       196 F11_M225_READ_LO
//   197 F11_M228_WRITE_RAM    198 F11_M228_READ_RAM    199 F11_M228_WRITE
// The $8000-$FFFF CartBR windows use the shared read id 0 and the $6000-$7FFF
// WRAM window uses the shared CartBW write id 0.

#include "mapper_p3b_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "bus.h"                  // fceu11::g_bus (prg_size)
#include "cpu.h"                  // g_cpu (native_layout().DB)
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_f11_state;
Plan g_f11_plan{};

// The origF11 read handlers read Rust-owned cells directly.  Slots follow the
// layout documented in boards/f11.rs (unused slots stay null):
//   M28:       c0 REG, c1 CHR, c2 PRG, c3 MODE, c4 OUTR
//   M132/2/3:  c0 REGS(4), c1 CMD
//   M216:      c0 PREG, c1 CREG
//   M225/255:  c0 PROT(4), c1 PRG, c2 CHR, c3 MODE, c4 MIRR
//   M228:      c0 MRAM(4), c1 AREG(2), c2 VREG
uint8_t* g_f11_c0 = nullptr;
uint8_t* g_f11_c1 = nullptr;
uint8_t* g_f11_c2 = nullptr;
uint8_t* g_f11_c3 = nullptr;
uint8_t* g_f11_c4 = nullptr;
bool g_f11_is173 = false;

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
void F11M28WriteExp(uint32_t A, uint8_t V);
void F11M28WritePrg(uint32_t A, uint8_t V);
void F11M22211WriteLo(uint32_t A, uint8_t V);
void F11M22211WriteHi(uint32_t A, uint8_t V);
void F11M216Write5000(uint32_t A, uint8_t V);
void F11M216WriteHi(uint32_t A, uint8_t V);
void F11M225WriteLo(uint32_t A, uint8_t V);
void F11M225Write(uint32_t A, uint8_t V);
void F11M228WriteRam(uint32_t A, uint8_t V);
void F11M228Write(uint32_t A, uint8_t V);

uint8_t F11M22211ReadLo(uint32_t A);
uint8_t F11M216Read5000(uint32_t A);
uint8_t F11M225LoRead(uint32_t A);
uint8_t F11M228RamRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kF11Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO, F11M22211ReadLo},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000, F11M216Read5000},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO, F11M225LoRead},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM, F11M228RamRead},
};

const fceu11::mapper_exec::WriteHandlerEntry kF11Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP, F11M28WriteExp},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG, F11M28WritePrg},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO, F11M22211WriteLo},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI, F11M22211WriteHi},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000, F11M216Write5000},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI, F11M216WriteHi},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO, F11M225WriteLo},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE, F11M225Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM, F11M228WriteRam},
    {FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE, F11M228Write},
};

fceu11::mapper_exec::Env make_env_f11() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f11_state, "mapper p3b f11 rust", kF11Reads,
        sizeof(kF11Reads) / sizeof(kF11Reads[0]), kF11Writes,
        sizeof(kF11Writes) / sizeof(kF11Writes[0]));
}

void forward_write_f11(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f11_state.ctx) {
        FCEU_PrintError("mapper p3b f11 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_f11_state.ctx, A, V, 0, &g_f11_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3b f11 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f11_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f11_plan, make_env_f11());
}

void F11M28WriteExp(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP);
}
void F11M28WritePrg(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG);
}
void F11M22211WriteLo(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO);
}
void F11M22211WriteHi(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI);
}
void F11M216Write5000(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000);
}
void F11M216WriteHi(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI);
}
void F11M225WriteLo(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO);
}
void F11M225Write(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE);
}
void F11M228WriteRam(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM);
}
void F11M228Write(uint32_t A, uint8_t V) {
    forward_write_f11(A, V, FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE);
}

// Legacy UNL22211ReadLo: (reg[1] ^ reg[2]) | (is173 ? 0x01 : 0x40).
uint8_t F11M22211ReadLo(uint32_t A) {
    (void)A;
    if (!g_f11_c0) return g_f11_is173 ? 0x01 : 0x40;
    const uint8_t r1 = g_f11_c0[1];
    const uint8_t r2 = g_f11_c0[2];
    return static_cast<uint8_t>((r1 ^ r2) | (g_f11_is173 ? 0x01 : 0x40));
}

// Legacy M216Read5000: returns 0.
uint8_t F11M216Read5000(uint32_t A) {
    (void)A;
    return 0;
}

// Legacy M225LoRead: $5000-$5FFF with bit 0x800 set returns extraRAM[A & 3],
// otherwise the CPU data bus byte.
uint8_t F11M225LoRead(uint32_t A) {
    if (A & 0x800) {
        return g_f11_c0 ? g_f11_c0[A & 3] : 0x00;
    }
    return g_cpu.native_layout().DB;
}

// Legacy M228RamRead: mram[A & 3].
uint8_t F11M228RamRead(uint32_t A) {
    return g_f11_c0 ? g_f11_c0[A & 3] : 0x00;
}

}  // namespace

void fceu11::F11RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f11_state);
    g_f11_c0 = nullptr;
    g_f11_c1 = nullptr;
    g_f11_c2 = nullptr;
    g_f11_c3 = nullptr;
    g_f11_c4 = nullptr;
    g_f11_is173 = (board == 173);

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Legacy 28 reads PRGsize[0] (bytes) for prg_mask_16k; the spec carries
    // KiB and Rust reconstructs the exact byte mask.
    spec.prg_kb = fceu11::g_bus.prg_size()[0] / 1024u;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f11_state, spec,
                                       "mapper p3b f11 rust", &init)) {
        return;
    }

    mapper_bridge::register_cells(init);

    if (board == 28) {
        g_f11_c0 = find_cell(init, "REG");
        g_f11_c1 = find_cell(init, "CHR");
        g_f11_c2 = find_cell(init, "PRG");
        g_f11_c3 = find_cell(init, "MODE");
        g_f11_c4 = find_cell(init, "OUTR");
    } else if (board == 132 || board == 172 || board == 173) {
        g_f11_c0 = find_cell(init, "REGS");
        g_f11_c1 = find_cell(init, "CMD");
    } else if (board == 216) {
        g_f11_c0 = find_cell(init, "PREG");
        g_f11_c1 = find_cell(init, "CREG");
    } else if (board == 225 || board == 255) {
        g_f11_c0 = find_cell(init, "PROT");
        g_f11_c1 = find_cell(init, "PRG");
        g_f11_c2 = find_cell(init, "CHR");
        g_f11_c3 = find_cell(init, "MODE");
        g_f11_c4 = find_cell(init, "MIRR");
    } else if (board == 228) {
        g_f11_c0 = find_cell(init, "MRAM");
        g_f11_c1 = find_cell(init, "AREG");
        g_f11_c2 = find_cell(init, "VREG");
    }

    if (info) {
        info->Power = F11RustPower;
        // Legacy only installs Reset on 28 / 225 / 255 / 228.
        if (board == 28 || board == 225 || board == 255 || board == 228) {
            info->Reset = F11RustReset;
        }
    }
    GameStateRestore = F11RustStateRestore;
}

void fceu11::F11RustPower(void) {
    mapper_bridge::apply_power(g_f11_state, "mapper p3b f11 rust", make_env_f11());
}

void fceu11::F11RustReset(void) {
    mapper_bridge::apply_reset(g_f11_state, "mapper p3b f11 rust", make_env_f11());
}

void fceu11::F11RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f11_state, "mapper p3b f11 rust", make_env_f11());
}
