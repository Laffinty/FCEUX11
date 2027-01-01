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
// mapper_p3h_rust.cpp -- P3 batch 3 worker D Rust-backed families
// (origH11: board 68; origH12: the 15 sachen iNES faces).
//
// This file is the one translation unit that calls the mapper C ABI for the
// sixteen boards.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/h11.rs and h12.rs; this bridge
// only:
//
//   * fills the two MapperSpec fields the legacy Sync() branches on
//     (chr_kb / unif_chrram / split_prg_chip);
//   * registers the per-board ex-state cells in legacy StateRegs order and
//     replays the legacy WRAM fill (FCEU_MemoryRand + addSaveGameBuf on 68);
//   * forwards each board's write windows to fceux11_mapper_write and the
//     M68Read counter read to fceux11_mapper_read;
//   * implements the three sachen read thunks (S74LS374NRead / TCU02Read /
//     TCA01Read) from the Rust-owned LATC / CMD / DIP cells and the CPU data
//     bus;
//   * exposes the shared Power / Reset / Close / StateRestore phase thunks.
//     Reset is installed only for board 150; GameStateRestore only for every
//     board except 143 (TCA01).
//
// Handler id allocation (read and write tables are separate id spaces; ids
// 232..244 are pre-allocated to this bridge):
//   reads:  232 M68_READ   233 S74LS374N_READ   234 TCU02_READ   235 TCA01_READ
//   writes: 232 M68_WRITE_LO  233 M68_WRITE_CHR  234 M68_WRITE_NT1
//           235 M68_WRITE_NT2 236 M68_WRITE_MIR  237 M68_WRITE_ROM
//           238 S74LS374N_WRITE  239 S74LS374NA_WRITE  240 S8259_WRITE
//           241 SA_WRITE  242 SAD_WRITE  243 TCU01_WRITE  244 TCU02_WRITE
//
// The handler id constants below are spelled out as local constexprs with
// their values; boards/h11.rs and boards/h12.rs carry same-name same-value
// constants and lib.rs locks the two sides together.

#include "mapper_p3h_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, CartBR/CartBW
#include "bus.h"                  // fceu11::g_bus (chr_size / prg_ptr)
#include "cpu.h"                  // g_cpu.native_layout().DB
#include "fceu.h"                 // FCEU_MemoryRand
#include "unif.h"                 // UNIFchrrama
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;

// Reused plan buffer (single-threaded emulator path).
Plan g_plan{};

// Handles to the Rust-owned cells the sachen read thunks need (null for the
// boards that do not own them).
uint8_t* g_latc = nullptr;
uint8_t* g_cmd = nullptr;
uint8_t* g_dip = nullptr;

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

// Handler ids (mirrored by boards/h11.rs and boards/h12.rs).
constexpr uint8_t kP3H_M68_READ = 232;
constexpr uint8_t kP3H_M68_WRITE_LO = 232;
constexpr uint8_t kP3H_M68_WRITE_CHR = 233;
constexpr uint8_t kP3H_M68_WRITE_NT1 = 234;
constexpr uint8_t kP3H_M68_WRITE_NT2 = 235;
constexpr uint8_t kP3H_M68_WRITE_MIR = 236;
constexpr uint8_t kP3H_M68_WRITE_ROM = 237;
constexpr uint8_t kP3H_S74LS374N_READ = 233;
constexpr uint8_t kP3H_TCU02_READ = 234;
constexpr uint8_t kP3H_TCA01_READ = 235;
constexpr uint8_t kP3H_S74LS374N_WRITE = 238;
constexpr uint8_t kP3H_S74LS374NA_WRITE = 239;
constexpr uint8_t kP3H_S8259_WRITE = 240;
constexpr uint8_t kP3H_SA_WRITE = 241;
constexpr uint8_t kP3H_SAD_WRITE = 242;
constexpr uint8_t kP3H_TCU01_WRITE = 243;
constexpr uint8_t kP3H_TCU02_WRITE = 244;

// Whether the legacy Init of this board installs info->Reset (150 only).
bool board_has_reset(uint32_t board) {
    return board == 150u;
}

// Whether the legacy Init of this board installs GameStateRestore (68 and
// every sachen face except 143 TCA01).
bool board_has_restore(uint32_t board) {
    return board != 143u;
}

uint8_t P3HRustM68Read(uint32_t A);
uint8_t P3HRustS74ls374nRead(uint32_t A);
uint8_t P3HRustTcu02Read(uint32_t A);
uint8_t P3HRustTca01Read(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {kP3H_M68_READ, P3HRustM68Read},
    {kP3H_S74LS374N_READ, P3HRustS74ls374nRead},
    {kP3H_TCU02_READ, P3HRustTcu02Read},
    {kP3H_TCA01_READ, P3HRustTca01Read},
};

void P3HRustM68WriteLo(uint32_t A, uint8_t V);
void P3HRustM68WriteChr(uint32_t A, uint8_t V);
void P3HRustM68WriteNt1(uint32_t A, uint8_t V);
void P3HRustM68WriteNt2(uint32_t A, uint8_t V);
void P3HRustM68WriteMir(uint32_t A, uint8_t V);
void P3HRustM68WriteRom(uint32_t A, uint8_t V);
void P3HRustS74ls374nWrite(uint32_t A, uint8_t V);
void P3HRustS74ls374naWrite(uint32_t A, uint8_t V);
void P3HRustS8259Write(uint32_t A, uint8_t V);
void P3HRustSaWrite(uint32_t A, uint8_t V);
void P3HRustSadWrite(uint32_t A, uint8_t V);
void P3HRustTcu01Write(uint32_t A, uint8_t V);
void P3HRustTcu02Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {kP3H_M68_WRITE_LO, P3HRustM68WriteLo},
    {kP3H_M68_WRITE_CHR, P3HRustM68WriteChr},
    {kP3H_M68_WRITE_NT1, P3HRustM68WriteNt1},
    {kP3H_M68_WRITE_NT2, P3HRustM68WriteNt2},
    {kP3H_M68_WRITE_MIR, P3HRustM68WriteMir},
    {kP3H_M68_WRITE_ROM, P3HRustM68WriteRom},
    {kP3H_S74LS374N_WRITE, P3HRustS74ls374nWrite},
    {kP3H_S74LS374NA_WRITE, P3HRustS74ls374naWrite},
    {kP3H_S8259_WRITE, P3HRustS8259Write},
    {kP3H_SA_WRITE, P3HRustSaWrite},
    {kP3H_SAD_WRITE, P3HRustSadWrite},
    {kP3H_TCU01_WRITE, P3HRustTcu01Write},
    {kP3H_TCU02_WRITE, P3HRustTcu02Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper p3h rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper p3h rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3h rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env());
}

// ---- M68 write thunks -----------------------------------------------------

void P3HRustM68WriteLo(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_LO);
    // Legacy M68WriteLo ends with CartBW(A, V) unconditionally; $6000 is
    // mapped onto the same WRAM chip (0x10) as $6001-$7FFF.
    CartBW(A, V);
}
void P3HRustM68WriteChr(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_CHR);
}
void P3HRustM68WriteNt1(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_NT1);
}
void P3HRustM68WriteNt2(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_NT2);
}
void P3HRustM68WriteMir(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_MIR);
}
void P3HRustM68WriteRom(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_M68_WRITE_ROM);
}

// ---- sachen write thunks --------------------------------------------------

void P3HRustS74ls374nWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_S74LS374N_WRITE);
}
void P3HRustS74ls374naWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_S74LS374NA_WRITE);
}
void P3HRustS8259Write(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_S8259_WRITE);
}
void P3HRustSaWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_SA_WRITE);
}
void P3HRustSadWrite(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_SAD_WRITE);
}
void P3HRustTcu01Write(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_TCU01_WRITE);
}
void P3HRustTcu02Write(uint32_t A, uint8_t V) {
    forward_write(A, V, kP3H_TCU02_WRITE);
}

// ---- read thunks ----------------------------------------------------------

// Legacy M68Read: while (kogame & 8) == 0 the Rust side increments the CNT
// cell and, at 1784, emits setprg16r(0, 0x8000, prg_reg).  The byte always
// comes from CartBR(A), as in legacy.
uint8_t P3HRustM68Read(uint32_t A) {
    if (g_state.ctx) {
        const int rc = fceux11_mapper_read(
            g_state.ctx, A, g_cpu.native_layout().DB, &g_plan);
        if (rc != 0) {
            FCEU_PrintError("mapper p3h rust: read failed (%d, handler %u)", rc,
                            static_cast<unsigned>(kP3H_M68_READ));
            fceu11::mapper_exec::set_init_failed();
        } else if (g_plan.len != 0) {
            fceu11::mapper_exec::apply_plan(g_plan, make_env());
        }
    }
    return CartBR(A);
}

// Legacy S74LS374NRead (board 150): ((~cmd) & 0x3F) ^ dip when
// (A & 0x4100) == 0x4100, otherwise the CPU data bus.
uint8_t P3HRustS74ls374nRead(uint32_t A) {
    const uint8_t db = g_cpu.native_layout().DB;
    if ((A & 0x4100u) == 0x4100u) {
        const uint8_t cmd = g_cmd ? *g_cmd : 0u;
        const uint8_t dip = g_dip ? *g_dip : 0u;
        return static_cast<uint8_t>(((~cmd) & 0x3Fu) ^ dip);
    }
    return db;
}

// Legacy TCU02Read (board 136): (latch[0] & 0x3F) | (DB & 0xC0).
uint8_t P3HRustTcu02Read(uint32_t A) {
    (void)A;
    const uint8_t latch = g_latc ? *g_latc : 0u;
    return static_cast<uint8_t>((latch & 0x3Fu) |
                                (g_cpu.native_layout().DB & 0xC0u));
}

// Legacy TCA01Read (board 143): (DB & 0xC0) | ((~A) & 0x3F) on
// (A & 0x4100) == 0x4100, otherwise the CPU data bus.
uint8_t P3HRustTca01Read(uint32_t A) {
    const uint8_t db = g_cpu.native_layout().DB;
    if ((A & 0x4100u) == 0x4100u) {
        return static_cast<uint8_t>((db & 0xC0u) | ((~A) & 0x3Fu));
    }
    return db;
}

}  // namespace

void fceu11::P3HRustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_latc = nullptr;
    g_cmd = nullptr;
    g_dip = nullptr;

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    // Legacy 68.cpp's Sync() branches on prg_ptr[1] (chip select for $8000)
    // and M68NTfix() on UNIFchrrama and CHRmask1[0] (== chr_size[0] / 1024
    // minus one); sachen.cpp's S8259Synco() branches on UNIFchrrama.
    spec.chr_kb = fceu11::g_bus.chr_size()[0] / 1024u;
    spec.unif_chrram = UNIFchrrama ? 1u : 0u;
    spec.split_prg_chip =
        (fceu11::g_bus.prg_ptr()[1] != nullptr) ? 1u : 0u;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper p3h rust",
                                       &init)) {
        return;
    }

    // Per-board legacy StateRegs order is created by boards/h11.rs / h12.rs;
    // register the cells in that order.
    mapper_bridge::register_cells(init);

    if (board == 68u) {
        // Legacy Mapper68_Init allocates WRAM with FCEU_gmalloc_unique, which
        // fills it through FCEU_MemoryRand(ptr, size, true), maps it on chip
        // 0x10 (begin() op 22) and hands it to addSaveGameBuf when battery.
        uint8_t* wram = find_cell(init, "WRAM");
        uint32_t wram_len = 0;
        for (uint32_t i = 0; i < init.cell_count; ++i) {
            if (init.cells && init.cells[i].tag && init.cells[i].ptr &&
                std::strcmp(init.cells[i].tag, "WRAM") == 0) {
                wram = init.cells[i].ptr;
                wram_len = init.cells[i].len;
            }
        }
        if (wram && wram_len) {
            FCEU_MemoryRand(wram, wram_len, true);
        }
        if (!mapper_bridge::apply_begin(g_state, "mapper p3h rust",
                                        make_env())) {
            return;
        }
        if (info && info->battery && wram && wram_len) {
            info->addSaveGameBuf(wram, wram_len);
        }
    } else {
        g_latc = find_cell(init, "LATC");
        g_cmd = find_cell(init, "CMD");
        g_dip = find_cell(init, "DIP");
    }

    if (info) {
        info->Power = P3HRustPower;
        if (board == 68u) {
            info->Close = P3HRustClose;
        }
        if (board_has_reset(board)) {
            info->Reset = P3HRustReset;
        }
    }
    // Legacy installs GameStateRestore on 68 and every sachen face except
    // 143 (TCA01); keep the engine global untouched for 143.
    if (board_has_restore(board)) {
        GameStateRestore = P3HRustStateRestore;
    }
}

void fceu11::P3HRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper p3h rust", make_env());
}

void fceu11::P3HRustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper p3h rust", make_env());
}

void fceu11::P3HRustClose(void) {
    // Deliberately a no-op (same parity decision as the p3c bridges): with a
    // cart object installed the loader overwrites info->Close with
    // CartInfo_CloseForward, and the Rust context owns the WRAM cell, which
    // is released by the next P3HRustInit (mapper_bridge::release).
}

void fceu11::P3HRustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper p3h rust", make_env());
}
