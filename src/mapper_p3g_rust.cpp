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
// mapper_p3g_rust.cpp -- P3 batch 3 worker C family bridges (origH06:
// UNIF-only KS7037 633 / LH10 634; origH07: iNES 257; origH08: iNES 190;
// origH09: iNES 32; origH10: iNES 186) on the Rust backend.
//
// This file is the one translation unit that calls the mapper C ABI for the
// five worker C families.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/h06.rs .. h10.rs; this bridge:
//
//   * registers the per-family ex-state cells in legacy StateRegs order;
//   * replays FCEU_gmalloc_unique's FCEU_MemoryRand fill on the WRAM cell;
//   * forwards each family's write windows (handler ids 236..246) to
//     fceux11_mapper_write;
//   * implements the pec-586 $5000 read (DB + br_tbl[reg[4] >> 4]), the
//     512K $8000-$FFFF read, the 186 constant read and the 186 SWRAM
//     ($4400-$4FFF) direct read/write;
//   * keeps the process-global PEC586Hack in step with the REG cell after
//     each forwarded pec-586 write;
//   * exposes the shared Power / Close / StateRestore phase thunks.  None of
//     the five boards sets info->Reset, so no Reset thunk is installed.
//
// Handler id allocation (frozen, unique per table):
//   reads:  232 P3G_PEC586_READ   233 P3G_PEC586_READ_HI
//           234 P3G_M186_READ     235 P3G_M186_SWRAM_READ
//   writes: 236 P3G_KS7037_WRITE  237 P3G_PEC586_WRITE
//           238 P3G_M190_WRITE89  239 P3G_M190_WRITEAB
//           240 P3G_M190_WRITECD  241..244 P3G_M32_WRITE0..3
//           245 P3G_M186_WRITE    246 P3G_M186_SWRAM_WRITE

#include "mapper_p3g_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, CartBR/CartBW
#include "bus.h"                  // fceu11::g_bus (prg_size / prg_ptr)
#include "cpu.h"                  // g_cpu (native_layout().DB)
#include "fceu.h"                 // FCEU_MemoryRand, PEC586Hack
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// Handler ids: constexpr aliases local to this bridge; the Rust boards/h*.rs
// modules carry constants of the same names and values (checked by a Rust
// lock test).
constexpr uint8_t HANDLER_P3G_PEC586_READ = 232;
constexpr uint8_t HANDLER_P3G_PEC586_READ_HI = 233;
constexpr uint8_t HANDLER_P3G_M186_READ = 234;
constexpr uint8_t HANDLER_P3G_M186_SWRAM_READ = 235;
constexpr uint8_t HANDLER_P3G_KS7037_WRITE = 236;
constexpr uint8_t HANDLER_P3G_PEC586_WRITE = 237;
constexpr uint8_t HANDLER_P3G_M190_WRITE89 = 238;
constexpr uint8_t HANDLER_P3G_M190_WRITEAB = 239;
constexpr uint8_t HANDLER_P3G_M190_WRITECD = 240;
constexpr uint8_t HANDLER_P3G_M32_WRITE0 = 241;
constexpr uint8_t HANDLER_P3G_M32_WRITE1 = 242;
constexpr uint8_t HANDLER_P3G_M32_WRITE2 = 243;
constexpr uint8_t HANDLER_P3G_M32_WRITE3 = 244;
constexpr uint8_t HANDLER_P3G_M186_WRITE = 245;
constexpr uint8_t HANDLER_P3G_M186_SWRAM_WRITE = 246;

// Legacy pec-586.cpp br_tbl[16] (UNLPEC586Read).
const uint8_t kPec586BrTbl[16] = {
    0x00, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20,
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02,
};

fceu11::mapper_bridge::BridgeState g_state;

// Reused plan buffer (single-threaded emulator path).  Every Rust entry point
// resets plan.len at its start.
Plan g_plan{};

// Handles to the Rust-owned cells the thunks address directly.
uint8_t* g_reg = nullptr;     // pec-586 REG (exposed 2, capacity 8)
uint8_t* g_swram = nullptr;   // 186 SWRM (3072 bytes)

uint8_t* find_cell(const MapperInit& init, const char* tag, uint32_t* len_out) {
    if (!init.cells || init.cell_count == 0) return nullptr;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& c = init.cells[i];
        if (c.tag && std::strcmp(c.tag, tag) == 0) {
            if (len_out) *len_out = c.len;
            return c.ptr;
        }
    }
    return nullptr;
}

uint8_t P3GRustPec586Read(uint32_t A);
uint8_t P3GRustPec586ReadHi(uint32_t A);
uint8_t P3GRustM186Read(uint32_t A);
uint8_t P3GRustM186SwramRead(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {HANDLER_P3G_PEC586_READ, P3GRustPec586Read},
    {HANDLER_P3G_PEC586_READ_HI, P3GRustPec586ReadHi},
    {HANDLER_P3G_M186_READ, P3GRustM186Read},
    {HANDLER_P3G_M186_SWRAM_READ, P3GRustM186SwramRead},
};

void P3GRustKs7037Write(uint32_t A, uint8_t V);
void P3GRustPec586Write(uint32_t A, uint8_t V);
void P3GRustM190Write89(uint32_t A, uint8_t V);
void P3GRustM190WriteAb(uint32_t A, uint8_t V);
void P3GRustM190WriteCd(uint32_t A, uint8_t V);
void P3GRustM32Write0(uint32_t A, uint8_t V);
void P3GRustM32Write1(uint32_t A, uint8_t V);
void P3GRustM32Write2(uint32_t A, uint8_t V);
void P3GRustM32Write3(uint32_t A, uint8_t V);
void P3GRustM186Write(uint32_t A, uint8_t V);
void P3GRustM186SwramWrite(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {HANDLER_P3G_KS7037_WRITE, P3GRustKs7037Write},
    {HANDLER_P3G_PEC586_WRITE, P3GRustPec586Write},
    {HANDLER_P3G_M190_WRITE89, P3GRustM190Write89},
    {HANDLER_P3G_M190_WRITEAB, P3GRustM190WriteAb},
    {HANDLER_P3G_M190_WRITECD, P3GRustM190WriteCd},
    {HANDLER_P3G_M32_WRITE0, P3GRustM32Write0},
    {HANDLER_P3G_M32_WRITE1, P3GRustM32Write1},
    {HANDLER_P3G_M32_WRITE2, P3GRustM32Write2},
    {HANDLER_P3G_M32_WRITE3, P3GRustM32Write3},
    {HANDLER_P3G_M186_WRITE, P3GRustM186Write},
    {HANDLER_P3G_M186_SWRAM_WRITE, P3GRustM186SwramWrite},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper p3g rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3g rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3g rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void P3GRustKs7037Write(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_KS7037_WRITE);
}

// Legacy UNLPEC586Write: store the register byte, update the process-global
// PEC586Hack from reg[0], then Sync.  The hack update happens before the
// plan is applied so the ordering matches legacy exactly.
void P3GRustPec586Write(uint32_t A, uint8_t V) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3g rust: write without a context (handler %u)",
                        static_cast<unsigned>(HANDLER_P3G_PEC586_WRITE));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3g rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(HANDLER_P3G_PEC586_WRITE));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_reg) PEC586Hack = (g_reg[0] & 0x80) >> 7;
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

void P3GRustM190Write89(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M190_WRITE89);
}
void P3GRustM190WriteAb(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M190_WRITEAB);
}
void P3GRustM190WriteCd(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M190_WRITECD);
}

void P3GRustM32Write0(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M32_WRITE0);
}
void P3GRustM32Write1(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M32_WRITE1);
}
void P3GRustM32Write2(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M32_WRITE2);
}
void P3GRustM32Write3(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M32_WRITE3);
}

void P3GRustM186Write(uint32_t A, uint8_t V) {
    forward_write(A, V, HANDLER_P3G_M186_WRITE);
}

// Legacy BSWRAM: SWRAM[A - 0x4400] = V (direct cell write, no plan op).
void P3GRustM186SwramWrite(uint32_t A, uint8_t V) {
    if (g_swram && A >= 0x4400 && A <= 0x4FFF) {
        g_swram[A - 0x4400] = V;
    }
}

// Legacy UNLPEC586Read: (g_cpu.native_layout().DB & 0xD8) | br_tbl[reg[4] >> 4].
uint8_t P3GRustPec586Read(uint32_t A) {
    (void)A;
    const uint8_t reg4 = g_reg ? g_reg[4] : 0;
    return static_cast<uint8_t>((g_cpu.native_layout().DB & 0xD8) | kPec586BrTbl[reg4 >> 4]);
}

// Legacy UNLPEC586ReadHi ($8000-$FFFF in the 512 KiB profile).
uint8_t P3GRustPec586ReadHi(uint32_t A) {
    if (!g_reg) return 0xFF;
    if ((g_reg[0] & 0x10) || ((g_reg[0] & 0x40) && (A < 0xA000))) {
        return CartBR(A);
    }
    return fceu11::g_bus.prg_ptr()[0][((0x0107u | ((A >> 7) & 0x0F8u)) << 10) | (A & 0x3FFu)];
}

// Legacy M186Read: 4200/4201/4203 -> 00, 4202 -> 40, everything else -> FF.
uint8_t P3GRustM186Read(uint32_t A) {
    switch (A) {
    case 0x4200: return 0x00;
    case 0x4201: return 0x00;
    case 0x4202: return 0x40;
    case 0x4203: return 0x00;
    }
    return 0xFF;
}

// Legacy ASWRAM: return SWRAM[A - 0x4400] (direct cell read, no plan op).
uint8_t P3GRustM186SwramRead(uint32_t A) {
    if (g_swram && A >= 0x4400 && A <= 0x4FFF) {
        return g_swram[A - 0x4400];
    }
    return 0xFF;
}

}  // namespace

void fceu11::P3GRustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_reg = nullptr;
    g_swram = nullptr;

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Legacy pec-586.cpp branches on PRGsize[0] == 512 * 1024; prg_kb is KiB.
    spec.prg_kb = fceu11::g_bus.prg_size()[0] / 1024u;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper p3g rust",
                                       &init)) {
        return;
    }

    // Per-family legacy StateRegs order is created by boards/h06.rs..h10.rs;
    // register the cells in that order.
    mapper_bridge::register_cells(init);

    uint32_t wram_len = 0;
    uint8_t* wram = find_cell(init, "WRAM", &wram_len);
    g_reg = find_cell(init, "REG", nullptr);
    g_swram = find_cell(init, "SWRM", nullptr);

    // Legacy Init allocates WRAM with FCEU_gmalloc_unique, which fills it
    // through FCEU_MemoryRand(ptr, size, true).  Replay the fill on the Rust
    // WRAM cell so every RAMInitOption matches legacy (F21 precedent); the
    // default option (0) fills zero, also the cell's initial value.
    if (wram && wram_len) {
        FCEU_MemoryRand(wram, wram_len, true);
    }

    // Every family maps its WRAM on chip 0x10 in legacy Init; the Rust board
    // emits op 22 SetupPrgMapping in begin().
    if (!mapper_bridge::apply_begin(g_state, "mapper p3g rust", make_env())) {
        return;
    }

    if (info) {
        info->Power = P3GRustPower;
        info->Close = P3GRustClose;
        // No Reset: none of ks7037.cpp / pec-586.cpp / 190.cpp / 32.cpp /
        // 186.cpp sets info->Reset.
    }
    GameStateRestore = P3GRustStateRestore;
}

void fceu11::P3GRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper p3g rust", make_env());
}

void fceu11::P3GRustClose(void) {
    // Deliberately a no-op (same parity decision as the other P3 bridges): the
    // loader overwrites info->Close when a cart object is installed and the
    // Rust context owns the cells, released at the next P3GRustInit.
}

void fceu11::P3GRustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper p3g rust", make_env());
}
