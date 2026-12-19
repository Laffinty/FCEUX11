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
// mapper_mmc3_rust.cpp — MMC3 pilot boards (4 / 165 / 134) on the Rust backend.
//
// Engine-wiring only (see mapper_mmc3_rust.h). Board-specific pieces kept
// here because they are engine APIs Rust cannot call:
//   * the bank-mask rewrite from GenMMC3_Init:369-371 (D1=b: stays in C++ Init);
//   * SetupCartPRGMapping / SetupCartCHRMapping / addSaveGameBuf / AddExState;
//   * the single HBlank forwarding hook + the 165 PpuChrRead forwarding hook;
//   * the FCEU_MemoryRand fill after power (legacy GenMMC3Power:348-353).
//
// Parity notes:
//   * `mmc3opts` and `isRevB` are process-level legacy statics; since P2 the
//     legacy definitions in boards/mmc3.cpp alias the Rust process cells
//     through fceux11_mapper_process_cell (G12 ②). This bridge reads the same
//     mmc3opts address for the post-power MemoryRand condition.
//   * The context is released at the next init of this bridge, not at Close —
//     the same lifetime as legacy (the cart forwarder's on_close only drops
//     the hooks; FCEU_CheatAddRAM holds raw WRAM pointers).
//   * The "WRAM" chunk is registered before the generic cells (KTEX, REGS...,
//     CHRR, EXPR), matching GenMMC3_Init + Mapper165_Init's AddExState order.

#include "mapper_mmc3_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"     // cart.h, fceu.h, state.h, cheat.h, PRGmask8/CHRmask*
#include "boards/_cart_helpers.h"  // release_mapper_resources
#include "boards/registry.h"       // MapperEntryRegister
#include "cpu.h"                   // fceu11::cpu_instance().scanline()
#include "ines.h"                  // Mapper4_Init / Mapper134_Init / Mapper165_Init
#include "rust/fceux11_rust.h"

extern uint8* UNIFchrrama;

namespace {

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;
uint8_t* g_chrr = nullptr;
uint32_t g_chrr_len = 0;
// Reused across calls: every Rust entry point resets `len` at its start.
// Single-threaded emulator path, like the legacy mapper statics.
Plan g_plan{};

uint8_t* find_cell(const MapperInit& init, const char* tag, uint32_t* out_len) {
    if (out_len) *out_len = 0;
    if (!init.cells || init.cell_count == 0) return nullptr;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& c = init.cells[i];
        if (c.tag && std::strcmp(c.tag, tag) == 0) {
            if (out_len) *out_len = c.len;
            return c.ptr;
        }
    }
    return nullptr;
}

// Engine handler ids 23..26 map to thin forwarders; Rust decides the effect.
void Mmc3RustCmdWrite(uint32 A, uint8 V);
void Mmc3RustIrqWrite(uint32 A, uint8 V);
void Mmc3RustKt008Write(uint32 A, uint8 V);
void Mmc3RustM134Write(uint32 A, uint8 V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE, Mmc3RustCmdWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE, Mmc3RustIrqWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE, Mmc3RustKt008Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE, Mmc3RustM134Write},
};

fceu11::mapper_exec::Env make_env(fceu11::mapper_bridge::BridgeState& s,
                                  const char* tag) noexcept {
    return fceu11::mapper_bridge::make_env(s, tag, nullptr, 0, kWrites,
                                           sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32 A, uint8 V) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper mmc3 rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper mmc3 rust: write failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env(g_state, "mapper mmc3 rust"));
}

void Mmc3RustCmdWrite(uint32 A, uint8 V) { forward_write(A, V); }
void Mmc3RustIrqWrite(uint32 A, uint8 V) { forward_write(A, V); }
void Mmc3RustKt008Write(uint32 A, uint8 V) { forward_write(A, V); }
void Mmc3RustM134Write(uint32 A, uint8 V) { forward_write(A, V); }

void forward_event(uint32 kind, uint32 a, uint32 b) {
    if (!g_state.ctx) return;
    const int rc = fceux11_mapper_event(g_state.ctx, kind, a, b, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper mmc3 rust: event failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env(g_state, "mapper mmc3 rust"));
}

void Mmc3RustHBlank(void) {
    const uint32 sl = static_cast<uint32>(fceu11::cpu_instance().scanline());
    const uint32 slref = static_cast<uint32>(fceu11::cpu_instance().scanline_ref());
    forward_event(FCEUX11_MAPPER_EVENT_HBLANK, sl, slref);
}

void Mmc3RustPpuChrRead(uint32 A) {
    forward_event(FCEUX11_MAPPER_EVENT_PPU_CHR_READ, A & 0x1FFF, 0);
}

// Legacy GenMMC3Power fills WRAM (unless battery-backed) and CHRRAM with
// FCEU_MemoryRand after the mapping/reset plan. The final memory contents are
// identical whether the fill happens just before or after the mapping ops.
void memory_rand_after_power() {
    uint32_t len = 0;
    // G12 ②: read the shared process-level mmc3opts cell.
    uint8_t* opts = fceux11_mapper_process_cell(
        FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len);
    if (opts && len == 1 && (*opts & 1) && g_state.wram && g_state.wram_len > 0 &&
        !(*opts & 2)) {
        FCEU_MemoryRand(g_state.wram, g_state.wram_len, true);
    }
    if (g_chrr && g_chrr_len > 0) {
        FCEU_MemoryRand(g_chrr, g_chrr_len, true);
    }
}

void do_power() {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper mmc3 rust: power without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_power(g_state.ctx, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper mmc3 rust: power failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(g_plan, make_env(g_state, "mapper mmc3 rust"));
    memory_rand_after_power();
}

void do_close_hooks() {
    g_hooks.release();
    fceu11::release_mapper_resources();
}

}  // namespace

void fceu11::Mmc3RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_chrr = nullptr;
    g_chrr_len = 0;
    g_hooks.release();

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    spec.crc32 = info ? info->CRC32 : 0;
    spec.unif_chrram = UNIFchrrama ? 1 : 0;
    switch (board) {
        case 4:
            spec.prg_kb = 512;
            spec.chr_kb = 256;
            spec.wram_kb = 8;
            break;
        case 165:
            spec.prg_kb = 512;
            spec.chr_kb = 128;
            spec.wram_kb = 8;
            break;
        case 134:
            spec.prg_kb = 256;
            spec.chr_kb = 256;
            spec.wram_kb = 0;
            break;
        default:
            break;
    }

    // D1=b: the bank-mask rewrite stays in C++ Init, exactly as
    // GenMMC3_Init:369-371 (uint32 arithmetic, including any wrap).
    PRGmask8[0] &= (spec.prg_kb >> 13) - 1;
    CHRmask1[0] &= (spec.chr_kb >> 10) - 1;
    CHRmask2[0] &= (spec.chr_kb >> 11) - 1;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper mmc3 rust", &init)) {
        return;
    }

    // Engine registration in legacy order:
    // WRAM chunk -> battery buffer -> (cells: KTEX, REGS.., CHRR, EXPR) ->
    // CHR mapping setup -> hooks.
    if (init.wram_len > 0 && init.wram) {
        SetupCartPRGMapping(0x10, init.wram, init.wram_len, 1);
        AddExState(init.wram, init.wram_len, 0, "WRAM");
    }
    if (init.battery) {
        info->addSaveGameBuf(init.wram, init.wram_len);
    }
    g_chrr = find_cell(init, "CHRR", &g_chrr_len);
    if (g_chrr) {
        SetupCartCHRMapping(0x10, g_chrr, g_chrr_len, 1);
    }
    mapper_bridge::register_cells(init);

    // Hook slots (P2: every MMC3 board gets the scanline hook; only 165 uses
    // the PPU CHR-read hook).
    g_hooks.install_hb(&Mmc3RustHBlank);
    if (board == 165) {
        g_hooks.install_ppu(&Mmc3RustPpuChrRead);
    }

    info->Power = Mmc3RustPower;
    info->Reset = Mmc3RustReset;
    info->Close = Mmc3RustClose;
    GameStateRestore = Mmc3RustStateRestore;
}

uint8_t* fceu11::Mmc3ProcessCellOpts() noexcept {
    return fceux11_mapper_process_cell(
        FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, nullptr);
}

uint8_t* fceu11::Mmc3ProcessCellIsRevB() noexcept {
    return fceux11_mapper_process_cell(
        FCEUX11_MAPPER_PROCESS_CELL_ISREVB, nullptr);
}

void fceu11::Mmc3RustPower(void) { do_power(); }

void fceu11::Mmc3RustReset(void) {
    fceu11::mapper_bridge::apply_reset(g_state, "mapper mmc3 rust",
                                       make_env(g_state, "mapper mmc3 rust"));
}

void fceu11::Mmc3RustClose(void) { do_close_hooks(); }

void fceu11::Mmc3RustStateRestore(int version) {
    (void)version;
    fceu11::mapper_bridge::apply_resync(g_state, "mapper mmc3 rust",
                                        make_env(g_state, "mapper mmc3 rust"));
}

namespace fceu11 {

void Mmc3RustCart::on_power() noexcept { Mmc3RustPower(); }

void Mmc3RustCart::on_reset() noexcept { Mmc3RustReset(); }

void Mmc3RustCart::on_close() noexcept { do_close_hooks(); }

std::vector<uint8_t> Mmc3RustCart::save_mapper_state() const noexcept {
    return mapper_bridge::snapshot_up_to(g_state, "mapper mmc3 rust", 17);
}

namespace {

static MapperEntryRegister kMapper4RustRegister{
    MapperEntry{4, "MMC3", &Mapper4_Init,
        [](Bus& bus) { return std::make_unique<Mmc3RustCart>(bus); }}
};
static MapperEntryRegister kMapper165RustRegister{
    MapperEntry{165, "MMC3 BMC Pirate 165", &Mapper165_Init,
        [](Bus& bus) { return std::make_unique<Mmc3RustCart>(bus); }}
};
static MapperEntryRegister kMapper134RustRegister{
    MapperEntry{134, "MMC3 BMC Pirate 134", &Mapper134_Init,
        [](Bus& bus) { return std::make_unique<Mmc3RustCart>(bus); }}
};

}  // namespace

}  // namespace fceu11

// Board Init trampolines (declared in ines.h as `void MapperN_Init(CartInfo*)`).
void Mapper4_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 4); }
void Mapper165_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 165); }
void Mapper134_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 134); }
