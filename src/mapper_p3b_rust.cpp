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
// mapper_p3b_rust.cpp -- P3 batch 2 worker B: origF11 (current generator F09),
// origF12 (current generator F10) and origF14 (current generator F12) on the
// Rust backend.
//
// This file is the one translation unit that calls the mapper C ABI for the
// origF11 / origF12 / origF14 boards.  Everything that decides mapping state
// lives in src/rust/crates/fceux11-mapper/src/boards/f11.rs, boards/f12.rs
// and boards/f14.rs; this bridge only:
//
//   * registers the legacy-order ex-state cells through register_cells and
//     remembers the cell addresses the C++ read handlers need;
//   * forwards every write window to fceux11_mapper_write through the
//     pre-allocated handler ids 186..=199 (F11), 200..=206 (F12) and
//     207..=209 (F14);
//   * serves the legacy read handlers from the Rust-owned cells (F11: 22211
//     low read, 216 $5000 read, 225 low read, 228 RAM read; F12: 235 open-bus
//     read, 8157 reset-adjusted read, 70in1 dip-switch read);
//   * installs the F14 HBlank hook (GameHBIRQHook, legacy M117IRQHook /
//     M183IRQCounter / UNLTF1201IRQCounter) and forwards the event into
//     fceux11_mapper_event with the legacy scanline predicate (< 240) in the
//     ABI's bus_value byte;
//   * exposes the Power / Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   186..=199 origF11
//   200..=206 origF12
//   207..=209 origF14

#include "mapper_p3b_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "bus.h"                  // fceu11::g_bus (prg_size / prg_ptr)
#include "cpu.h"                  // g_cpu (native_layout().DB)
#include "ines.h"                 // head (235 PRG-ROM size)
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

// ---------------------------------------------------------------------------
// origF12 (current generator F10)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_f12_state;
Plan g_f12_plan{};

// Cells the origF12 read handlers need (unused slots stay null):
//   235: OB; 605: REST + CREG(2); 606/607: BM + DPSW.
uint8_t* g_f12_ob = nullptr;
uint8_t* g_f12_creg = nullptr;
uint8_t* g_f12_rest = nullptr;
uint8_t* g_f12_bm = nullptr;
uint8_t* g_f12_dpsw = nullptr;

void F12M31Write(uint32_t A, uint8_t V);
void F12M235Write(uint32_t A, uint8_t V);
void F12Unl8157Write(uint32_t A, uint8_t V);
void F12Bmc70Write(uint32_t A, uint8_t V);
uint8_t F12M235Read(uint32_t A);
uint8_t F12Unl8157Read(uint32_t A);
uint8_t F12Bmc70Read(uint32_t A);

const fceu11::mapper_exec::ReadHandlerEntry kF12Reads[] = {
    {FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ, F12M235Read},
    {FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ, F12Unl8157Read},
    {FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ, F12Bmc70Read},
};

const fceu11::mapper_exec::WriteHandlerEntry kF12Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE, F12M31Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE, F12M235Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE, F12Unl8157Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE, F12Bmc70Write},
};

fceu11::mapper_exec::Env make_env_f12() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f12_state, "mapper p3b f12 rust", kF12Reads,
        sizeof(kF12Reads) / sizeof(kF12Reads[0]), kF12Writes,
        sizeof(kF12Writes) / sizeof(kF12Writes[0]));
}

void forward_write_f12(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f12_state.ctx) {
        FCEU_PrintError("mapper p3b f12 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_f12_state.ctx, A, V, 0, &g_f12_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3b f12 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f12_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f12_plan, make_env_f12());
}

void F12M31Write(uint32_t A, uint8_t V) {
    forward_write_f12(A, V, FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE);
}
void F12M235Write(uint32_t A, uint8_t V) {
    forward_write_f12(A, V, FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE);
}
void F12Unl8157Write(uint32_t A, uint8_t V) {
    forward_write_f12(A, V, FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE);
}
void F12Bmc70Write(uint32_t A, uint8_t V) {
    forward_write_f12(A, V, FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE);
}

// Legacy M235Read: consume the open-bus flag once and return the CPU DB byte,
// otherwise CartBR(A).
uint8_t F12M235Read(uint32_t A) {
    if (g_f12_ob && *g_f12_ob != 0) {
        *g_f12_ob = 0;
        return g_cpu.native_layout().DB;
    }
    return CartBR(A);
}

// Legacy UNL8157Read: under 1 MiB PRG and cmdreg bit 0x100, the low nibble of
// the address is replaced by the reset counter before CartBR.
uint8_t F12Unl8157Read(uint32_t A) {
    const uint16_t cmdreg =
        g_f12_creg ? static_cast<uint16_t>(g_f12_creg[0] | (g_f12_creg[1] << 8)) : 0;
    const uint8_t reset = g_f12_rest ? *g_f12_rest : 0;
    if ((cmdreg & 0x100) && (fceu11::g_bus.prg_size()[0] < (1024u * 1024u))) {
        A = (A & 0xFFF0u) + reset;
    }
    return CartBR(A);
}

// Legacy BMC70in1Read: in bank mode 0x10 the low nibble of the address becomes
// the dip-switch value; otherwise a plain CartBR(A).
uint8_t F12Bmc70Read(uint32_t A) {
    if (g_f12_bm && *g_f12_bm == 0x10) {
        const uint8_t dpsw = g_f12_dpsw ? *g_f12_dpsw : 0;
        return CartBR((A & 0xFFF0u) | dpsw);
    }
    return CartBR(A);
}

// Legacy SFORMAT chunk tags are 4 raw bytes ("OB\0\0", "LB\0\0",
// "BM\0\0"), but the shared register_cells() forwards each Rust tag to
// AddExState(ptr, len, 0, tag), whose desc copy holds only strlen(tag)+1
// bytes, so a 2-character tag leaves the 4th savestate header byte
// undefined.  origF12 has three such tags (235 OB, 606/607 LB and BM):
// register the F12 cells through a SFORMAT table with explicit 4-byte
// zero-padded tags so the chunk stream stays byte-identical to legacy.
struct P3bCellTable {
    SFORMAT entries[FCEUX11_MAPPER_MAX_CELLS + 1];
    char tags[FCEUX11_MAPPER_MAX_CELLS][4];
};
P3bCellTable g_f12_cell_table;

void register_cells_f12(const MapperInit& init) {
    if (!init.cells || init.cell_count == 0) return;
    if (init.cell_count > FCEUX11_MAPPER_MAX_CELLS) {
        FCEU_PrintError("mapper p3b f12 rust: cell_count %u exceeds MAX_CELLS %u",
                        static_cast<unsigned>(init.cell_count),
                        static_cast<unsigned>(FCEUX11_MAPPER_MAX_CELLS));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    for (uint32_t i = 0; i <= FCEUX11_MAPPER_MAX_CELLS; ++i) {
        g_f12_cell_table.entries[i].v = nullptr;
        g_f12_cell_table.entries[i].s = 0;
        g_f12_cell_table.entries[i].desc = nullptr;
    }
    uint32_t n = 0;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& cell = init.cells[i];
        if (!cell.ptr || !cell.tag || cell.len == 0) continue;
        char* tag = g_f12_cell_table.tags[n];
        std::memset(tag, 0, 4);
        for (uint32_t k = 0; k < 4; ++k) {
            const char c = cell.tag[k];
            if (c == '\0') break;
            tag[k] = c;
        }
        g_f12_cell_table.entries[n].v = cell.ptr;
        g_f12_cell_table.entries[n].s = cell.len;
        g_f12_cell_table.entries[n].desc = tag;
        ++n;
    }
    if (n == 0) return;
    AddExState(&g_f12_cell_table.entries[0], ~0u, 0, nullptr);
}

// ---------------------------------------------------------------------------
// origF14 (current generator F12)
// ---------------------------------------------------------------------------

fceu11::mapper_bridge::BridgeState g_f14_state;
fceu11::mapper_bridge::HookHolder g_hooks;
Plan g_f14_plan{};
Plan g_f14_event_plan{};

// The legacy UNLTF1201Write samples g_cpu.scanline_ref() < 240 into the ABI's
// bus_value byte (1 = < 240, 0 = >= 240); the -8 arithmetic stays in Rust.
uint8_t g_f14_scanline_lt_240 = 0;

void F14M117Write(uint32_t A, uint8_t V);
void F14M183Write(uint32_t A, uint8_t V);
void F14UnlTF1201Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kF14Writes[] = {
    {FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE, F14M117Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE, F14M183Write},
    {FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE, F14UnlTF1201Write},
};

fceu11::mapper_exec::Env make_env_f14() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_f14_state, "mapper p3b f14 rust", nullptr, 0, kF14Writes,
        sizeof(kF14Writes) / sizeof(kF14Writes[0]));
}

void forward_write_f14(uint32_t A, uint8_t V, uint8_t handler_id) {
    if (!g_f14_state.ctx) {
        FCEU_PrintError("mapper p3b f14 rust: write without a context (handler %u)",
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    // Legacy UNLTF1201Write's $F001/$F003 branch: if (g_cpu.scanline_ref()
    // < 240) IRQCount -= 8.  The frozen ABI has no scanline parameter, so the
    // predicate travels in the existing bus_value byte (1 = < 240, 0 = >= 240).
    g_f14_scanline_lt_240 =
        (fceu11::cpu_instance().scanline_ref() < 240) ? 1 : 0;
    const int rc = fceux11_mapper_write(g_f14_state.ctx, A, V,
                                        g_f14_scanline_lt_240, &g_f14_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3b f14 rust: write failed (%d, handler %u)", rc,
                        static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f14_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f14_plan, make_env_f14());
}

void F14M117Write(uint32_t A, uint8_t V) {
    forward_write_f14(A, V, FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE);
}
void F14M183Write(uint32_t A, uint8_t V) {
    forward_write_f14(A, V, FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE);
}
void F14UnlTF1201Write(uint32_t A, uint8_t V) {
    forward_write_f14(A, V, FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE);
}

void forward_event_f14(uint32_t kind, uint32_t a, uint32_t b) {
    if (!g_f14_state.ctx) return;
    const int rc = fceux11_mapper_event(g_f14_state.ctx, kind, a, b,
                                        &g_f14_event_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper p3b f14 rust: event failed (%d, kind %u)", rc,
                        static_cast<unsigned>(kind));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_f14_event_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_f14_event_plan, make_env_f14());
}

// HBlank hooks: legacy M117IRQHook / M183IRQCounter / UNLTF1201IRQCounter.
void F14RustHBlank(void) {
    const uint32_t sl = static_cast<uint32_t>(fceu11::cpu_instance().scanline());
    const uint32_t slref = static_cast<uint32_t>(fceu11::cpu_instance().scanline_ref());
    forward_event_f14(FCEUX11_MAPPER_EVENT_HBLANK, sl, slref);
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

void fceu11::F12RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f12_state);
    g_f12_ob = nullptr;
    g_f12_creg = nullptr;
    g_f12_rest = nullptr;
    g_f12_bm = nullptr;
    g_f12_dpsw = nullptr;

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    if (board == 235) {
        // Legacy PRGROMSize = head.ROM_size * 16384; Rust wants KiB.
        spec.prg_kb = static_cast<uint32_t>(head.ROM_size) * 16u;
    } else if (board == 605) {
        spec.prg_kb = fceu11::g_bus.prg_size()[0] / 1024u;
        spec.split_prg_chip =
            (fceu11::g_bus.prg_ptr()[1] != nullptr) ? 1 : 0;
    }

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f12_state, spec,
                                       "mapper p3b f12 rust", &init)) {
        return;
    }

    register_cells_f12(init);

    if (board == 235) {
        g_f12_ob = find_cell(init, "OB");
    } else if (board == 605) {
        g_f12_rest = find_cell(init, "REST");
        g_f12_creg = find_cell(init, "CREG");
    } else if (board == 606 || board == 607) {
        g_f12_bm = find_cell(init, "BM");
        g_f12_dpsw = find_cell(init, "DPSW");
    }

    if (info) {
        info->Power = F12RustPower;
        // Legacy only installs Reset on 235 / 605 / 606 / 607 (31 has none).
        if (board == 235 || board == 605 || board == 606 || board == 607) {
            info->Reset = F12RustReset;
        }
    }
    GameStateRestore = F12RustStateRestore;
}

void fceu11::F12RustPower(void) {
    mapper_bridge::apply_power(g_f12_state, "mapper p3b f12 rust", make_env_f12());
}

void fceu11::F12RustReset(void) {
    mapper_bridge::apply_reset(g_f12_state, "mapper p3b f12 rust", make_env_f12());
}

void fceu11::F12RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f12_state, "mapper p3b f12 rust", make_env_f12());
}

void fceu11::F14RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_f14_state);
    g_hooks.release();
    g_f14_scanline_lt_240 = 0;

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_f14_state, spec,
                                       "mapper p3b f14 rust", &init)) {
        return;
    }

    // Legacy StateRegs tags are all at least three characters (117: IRQA
    // IRQC IRQL PREG CREG MREG; 183: PRG CHR MIRR IRQC IRQP IRQA; 608: PRG0
    // PRG1 MIRR SWAP CHR IRQC IRQP IRQA), so the shared helper is exact.
    mapper_bridge::register_cells(init);

    // All three legacy Inits install GameHBIRQHook.
    g_hooks.install_hb(&F14RustHBlank);

    if (info) {
        info->Power = F14RustPower;
        // None of the three legacy boards installs a Reset callback.
    }
    GameStateRestore = F14RustStateRestore;
}

void fceu11::F14RustPower(void) {
    mapper_bridge::apply_power(g_f14_state, "mapper p3b f14 rust", make_env_f14());
}

void fceu11::F14RustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_f14_state, "mapper p3b f14 rust", make_env_f14());
}
