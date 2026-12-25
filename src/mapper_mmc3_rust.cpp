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
// mapper_mmc3_rust.cpp — all 41 MMC3-family Init boards on the Rust backend.
//
// Engine-wiring only (see mapper_mmc3_rust.h). Board-specific pieces kept
// here because they are engine APIs Rust cannot call:
//   * the bank-mask rewrite from GenMMC3_Init (D1=b: stays in C++ Init);
//   * SetupCartPRGMapping / SetupCartCHRMapping / addSaveGameBuf / AddExState;
//   * the single HBlank forwarding hook + the PPU CHR-read forwarding hook
//     (165 / 118 / TLSROM);
//   * the FCEU_MemoryRand fill after power (legacy GenMMC3Power tail);
//   * the C++ read handlers (M12Read / M45Read / M115Read / MR254WRAM /
//     MAWRAMMMC6) which read Rust-owned cell bytes through the cell pointers
//     handed over by MapperInit (never in the reverse direction).
//
// Parity notes:
//   * mmc3opts and isRevB are process-level legacy statics; the legacy
//     definitions in boards/mmc3.cpp alias the Rust process cells through
//     fceux11_mapper_process_cell (G12 ②). This bridge reads the same
//     mmc3opts address for the post-power MemoryRand condition.
//   * The context is released at the next init of this bridge, not at Close —
//     the same lifetime as legacy (the cart forwarder's on_close only drops
//     the hooks; FCEU_CheatAddRAM holds raw WRAM pointers).
//   * The "WRAM" chunk is registered before the generic cells (KTEX, REGS...,
//     CHRR, EXPR, CMDI, PPUC), matching GenMMC3_Init + each board Init's
//     AddExState order.

#include "mapper_mmc3_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"     // cart.h, fceu.h, state.h, cheat.h, PRGmask8/CHRmask*
#include "boards/_cart_helpers.h"  // release_mapper_resources
#include "boards/registry.h"       // MapperEntryRegister / UnifMapperEntryRegister
#include "bus.h"                   // fceu11::g_bus.prg_size()/chr_size()
#include "cpu.h"                   // fceu11::cpu_instance().scanline()
#include "ines.h"                  // iNES Init prototypes
#include "unif.h"                  // UNIF-only Init prototypes
#include "rust/fceux11_rust.h"

extern uint8* UNIFchrrama;
extern void GenMMC3Power(void);

namespace {

// UNIF-only sentinel ids (keep in sync with boards/mmc3/mod.rs).
constexpr uint32_t kSentinelMalisb = 306;
constexpr uint32_t kSentinelTbrom = 307;
constexpr uint32_t kSentinelTerom = 308;
constexpr uint32_t kSentinelTfrom = 309;
constexpr uint32_t kSentinelTgrom = 310;
constexpr uint32_t kSentinelTkrom = 311;
constexpr uint32_t kSentinelTlrom = 312;
constexpr uint32_t kSentinelTsrom = 313;
constexpr uint32_t kSentinelTlsrom = 314;
constexpr uint32_t kSentinelTqrom = 315;
constexpr uint32_t kSentinelHkrom = 316;
// KOF97 (external plan P1): UNIF-only, so it takes the next free sentinel.
constexpr uint32_t kSentinelKof97 = fceu11::kMmc3BoardKof97;
constexpr uint32_t kSentinelSa9602b = fceu11::kMmc3BoardSa9602b;
constexpr uint32_t kSentinelSheroes = fceu11::kMmc3BoardSheroes;

struct BoardProfile {
    uint32_t code;
    uint16_t prg_kb;
    uint16_t chr_kb;
    uint16_t wram_kb;
    bool battery_from_info;
    const char* label;
};

constexpr BoardProfile kProfiles[] = {
    {4, 512, 256, 8, true, "mapper 4"},
    {12, 512, 256, 8, true, "mapper 12"},
    {37, 512, 256, 8, true, "mapper 37"},
    {44, 512, 256, 8, true, "mapper 44"},
    {45, 512, 256, 8, true, "mapper 45"},
    {47, 512, 256, 8, false, "mapper 47"},
    {49, 512, 256, 0, false, "mapper 49"},
    {52, 256, 256, 8, true, "mapper 52"},
    {74, 512, 256, 8, true, "mapper 74"},
    {76, 128, 128, 0, false, "mapper 76"},
    {114, 256, 256, 0, false, "mapper 114"},
    {115, 128, 512, 0, false, "mapper 115"},
    {118, 512, 256, 8, true, "mapper 118 (TKSROM)"},
    {119, 512, 64, 0, false, "mapper 119"},
    {134, 256, 256, 0, false, "mapper 134"},
    {165, 512, 128, 8, true, "mapper 165"},
    {191, 256, 256, 8, true, "mapper 191"},
    {192, 512, 256, 8, true, "mapper 192"},
    {194, 512, 256, 8, true, "mapper 194"},
    {195, 512, 256, 16, true, "mapper 195"},
    {196, 128, 128, 0, false, "mapper 196"},
    {197, 128, 512, 8, false, "mapper 197"},
    {198, 1024, 0, 16, true, "mapper 198"},
    {205, 256, 128, 0, false, "mapper 205"},
    {245, 512, 256, 8, true, "mapper 245"},
    {249, 512, 256, 8, true, "mapper 249"},
    {250, 512, 256, 8, true, "mapper 250"},
    {254, 128, 128, 8, true, "mapper 254"},
    {361, 128, 128, 8, false, "GN-45 (361)"},
    {366, 128, 128, 8, false, "GN-45 (366)"},
    {406, 512, 256, 0, false, "mapper 406"},
    // External MMC3-derived boards (external plan P1): all three call
    // GenMMC3_Init(info, 128, 256, 0, 0).
    {fceu11::kMmc3BoardA9746, 128, 256, 0, false, "mapper 219 (a9746)"},
    {fceu11::kMmc3Board6035052, 128, 256, 0, false, "603-5052"},
    {kSentinelKof97, 128, 256, 0, false, "UNIF KOF97"},
    // External plan P2 (group 2): each board calls GenMMC3_Init with these
    // sizes and replaces the PRG wrap.
    {258, 128, 128, 0, false, "158B"},
    {189, 256, 256, 0, false, "mapper 189"},
    {208, 128, 256, 0, false, "mapper 208"},
    {259, 256, 256, 0, false, "F-15"},
    // External plan P2b: the last four group-2 boards.
    {123, 256, 256, 0, false, "MMC3 PIRATE H2288"},
    {14, 256, 512, 0, false, "REX SL-1632"},
    {kSentinelSa9602b, 512, 0, 0, false, "UNIF SA-9602B"},
    {kSentinelSheroes, 256, 512, 0, false, "UNIF SHERO"},
    // External plan P3 (group 3).
    {fceu11::kMmc3Board8in1, 128, 128, 0, false, "UNIF 8-IN-1"},
    {fceu11::kMmc3Board830118C, 128, 128, 8, false, "UNIF 830118C"},
    // External plan P3b.
    {121, 128, 256, 8, false, "MMC3 PIRATE PROT. A"},
    {187, 256, 256, 0, false, "mapper 187"},
    {199, 512, 256, 8, true, "Waixing DBZ variant"},
    // External plan P3b2.
    {fceu11::kMmc3Board411120c, 128, 128, 8, false, "UNIF 411120-C"},
    {fceu11::kMmc3Board1024ca1, 256, 256, 8, false, "UNIF 10-24-C-A1"},
    {fceu11::kMmc3BoardSuper24, 128, 256, 0, false, "UNIF Super24in1SC03"},
    {fceu11::kMmc3Board8237, 256, 256, 0, false, "UNIF 8237"},
    {fceu11::kMmc3Board8237A, 256, 256, 0, false, "UNIF 8237A"},
    // External plan P3c.
    {fceu11::kMmc3BoardHpxx, 256, 256, 8, false, "UNIF HPxx"},
    // External plan P3c-2.
    {fceu11::kMmc3BoardFk23c, 512, 256, 8, false, "FK23C"},
    {fceu11::kMmc3BoardFk23ca, 512, 256, 8, false, "UNIF FK23CA"},
    {fceu11::kMmc3BoardT2271, 128, 128, 8, false, "UNIF T-227-1"},
    // External plan P3d-1.
    {fceu11::kMmc3BoardBmc810131c, 256, 256, 8, false, "UNIF 81-01-31-C"},
    {fceu11::kMmc3BoardBmw8544, 128, 256, 0, false, "UNIF DRAGONFIGHTER"},
    // External plan P3d-2a.
    {fceu11::kMmc3BoardBs400r, 512, 256, 8, false, "UNIF BS-400R"},
    {fceu11::kMmc3BoardBs4040r, 512, 256, 8, false, "UNIF BS-4040R"},
    // External plan P3d-2b.
    {fceu11::kMmc3BoardCoolboy, 2048, 0, 8, true, "UNIF COOLBOY"},
    {fceu11::kMmc3BoardMindkids, 2048, 0, 8, true, "UNIF MINDKIDS"},
    {fceu11::kMmc3BoardAA6023, 2048, 0, 8, true, "AA6023"},
    {kSentinelMalisb, 128, 128, 0, false, "UNIF MALISB"},
    {kSentinelTbrom, 64, 64, 0, false, "UNIF TBROM"},
    {kSentinelTerom, 32, 32, 0, false, "UNIF TEROM"},
    {kSentinelTfrom, 512, 64, 0, false, "UNIF TFROM"},
    {kSentinelTgrom, 512, 0, 0, false, "UNIF TGROM"},
    {kSentinelTkrom, 512, 256, 8, true, "UNIF TKROM"},
    {kSentinelTlrom, 512, 256, 0, false, "UNIF TLROM"},
    {kSentinelTsrom, 512, 256, 8, false, "UNIF TSROM"},
    {kSentinelTlsrom, 512, 256, 8, false, "UNIF TLSROM"},
    {kSentinelTqrom, 512, 64, 0, false, "UNIF TQROM"},
    {kSentinelHkrom, 512, 512, 1, true, "UNIF HKROM"},
};

const BoardProfile* find_profile(uint32_t board) noexcept {
    for (const BoardProfile& p : kProfiles) {
        if (p.code == board) return &p;
    }
    return nullptr;
}

fceu11::mapper_bridge::BridgeState g_state;
fceu11::mapper_bridge::HookHolder g_hooks;
uint8_t* g_chrr = nullptr;
uint8_t* g_expr = nullptr;   // Rust-owned EXPREGS cell backing buffer (capacity 8)
uint8_t* g_dipsw = nullptr;  // SHERO's DIPSW byte (Rust-owned cell)
uint8_t* g_dpsw = nullptr;   // hp10xx's DPSW byte (Rust-owned cell)
uint32_t g_chrr_len = 0;
// FK23CA's own CHR-RAM cell (tag CRAM) is not filled by the kernel's
// GenMMC3Power in legacy (its CHRRAM static shadows the kernel's); keep
// the fill off for it.
bool g_chrr_memory_rand = true;

// External plan P3d-2b: coolboy was the last board TU referencing the legacy
// kernel directly, so with it migrated nothing pulls boards/mmc3.cpp from the
// static archive (its kMapper116Register constructor would vanish).  Hold a
// volatile function pointer until P3e removes the kernel and moves 116.
void (*volatile g_legacy_mmc3_kernel_keepalive)(void) = &::GenMMC3Power;

// External plan P3d-2b: coolboy's CFI table (Macronix 256-mbit, doubled to
// the 16-bit bus layout exactly as the legacy Init copied it).
const uint8_t kCoolboyCfiData[128] = {
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0x51, 0x52, 0x59, 0x02, 0x00, 0x40, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x27, 0x36, 0x00, 0x00, 0x03,
    0x06, 0x09, 0x13, 0x03, 0x05, 0x03, 0x02, 0x19,
    0x02, 0x00, 0x06, 0x00, 0x01, 0xFF, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF,
    0x50, 0x52, 0x49, 0x31, 0x33, 0x14, 0x02, 0x01,
    0x00, 0x08, 0x00, 0x00, 0x02, 0x95, 0xA5, 0x05,
    0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
};
uint8_t g_coolboy_cfi[sizeof(kCoolboyCfiData) * 2];
bool g_coolboy_cfi_ready = false;

// Test hook: one byte of the Rust-owned EXPR cell (the legacy global no
// longer receives a migrated board's seeds).
// Reused across calls: every Rust entry point resets len at its start.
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

fceu11::mapper_exec::Env make_env(fceu11::mapper_bridge::BridgeState& s,
                                  const char* tag) noexcept;

void forward_write(uint32 A, uint8 V, uint8 handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper mmc3 rust: write without a context (handler %u)", static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper mmc3 rust: write failed (%d, handler %u)", rc, static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env(g_state, "mapper mmc3 rust"));
}

// External plan P3d-1: a board read handler's side effects return a plan.
void forward_read(uint32 A, uint8 bus_value, uint8 handler_id) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper mmc3 rust: read without a context (handler %u)", static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    const int rc = fceux11_mapper_read(g_state.ctx, A, bus_value, &g_plan);
    if (rc != 0) {
        FCEU_PrintError("mapper mmc3 rust: read failed (%d, handler %u)", rc, static_cast<unsigned>(handler_id));
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    if (g_plan.len == 0) return;
    fceu11::mapper_exec::apply_plan(g_plan, make_env(g_state, "mapper mmc3 rust"));
}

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

// One distinct C++ thunk per legacy write handler id: Rust decides the
// effect, but handler identity stays observable (GetWriteHandler checks).
void Mmc3RustCmdWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE); }
void Mmc3RustIrqWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE); }
void Mmc3RustKt008Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE); }
void Mmc3RustM134Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE); }
void Mmc3RustM12Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE); }
void Mmc3RustM37Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE); }
void Mmc3RustM44Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE); }
void Mmc3RustM45Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE); }
void Mmc3RustM47Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE); }
void Mmc3RustM49Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE); }
void Mmc3RustM52Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE); }
void Mmc3RustM114Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE); }
void Mmc3RustM114ExWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE); }
void Mmc3RustM115Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE); }
void Mmc3RustM196Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE); }
void Mmc3RustM196WriteLo(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO); }
void Mmc3RustUnlMaliSbWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE); }
void Mmc3RustM205Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE); }
void Mmc3RustGn45Write0(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0); }
void Mmc3RustGn45Write1(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1); }
void Mmc3RustM249Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE); }
void Mmc3RustM250Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE); }
void Mmc3RustM250IrqWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE); }
void Mmc3RustM254Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE); }
void Mmc3RustM406CmdWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE); }
void Mmc3RustM406IrqWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE); }
void Mmc3RustMmc6Write(uint32 A, uint8 V) {
    if (g_state.wram) g_state.wram[A & 0x3FFu] = V;
}

// External MMC3-derived boards (external plan P1): the three group-1
// boards' own write handlers.
void Mmc3Rust6035052Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE); }
void Mmc3RustA9746Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE); }
void Mmc3RustKof97CmdWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE); }
void Mmc3RustKof97IrqWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE); }

// External plan P2 (group 2): the four boards' own write handlers.
void Mmc3Rust158BProtWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE); }
void Mmc3Rust189Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE); }
void Mmc3Rust208Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE); }
void Mmc3Rust208ProtWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE); }
void Mmc3RustF15Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE); }

// External plan P2b: the last four group-2 boards' handlers.
void Mmc3RustH2288LoWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE); }
void Mmc3RustH2288HiWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE); }
void Mmc3RustSa9602bWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE); }
void Mmc3RustSheroWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE); }
void Mmc3RustSl1632Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE); }

// External plan P3 (group 3).
void Mmc3Rust8in1Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE); }
void Mmc3Rust830118cWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE); }

// External plan P3b.
void Mmc3Rust121Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE); }
void Mmc3Rust121LoWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE); }
void Mmc3Rust187LoWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE); }
void Mmc3Rust187W8000(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE); }
void Mmc3Rust187W8001(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE); }
void Mmc3Rust199Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE); }

// External plan P3b2.
void Mmc3Rust411120cWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE); }
void Mmc3Rust1024ca1Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE); }
void Mmc3RustSuper24Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE); }
void Mmc3Rust8237Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE); }
void Mmc3Rust8237ExWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE); }

// External plan P3c.
void Mmc3RustHpxxWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE); }
void Mmc3RustHpxxHiWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE); }
uint8_t Mmc3RustHpxxRead(uint32 A) { (void)A; return g_dpsw ? *g_dpsw : 0; }

// External plan P3c-2.
void Mmc3RustT2271LoWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE); }
void Mmc3RustFk23cWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE); }
void Mmc3RustFk23cHiWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE); }
// t-227-1's read handler substitutes a runtime-only byte (reset_flag) into
// the low address nibble when EXPREGS[0] bit 6 is set; the byte is read back
// from the Rust context (never a savestate cell).
uint8_t Mmc3RustT2271Read(uint32 A) {
    uint32_t av = A;
    if (g_expr && (g_expr[0] & 0x40) != 0) {
        uint8_t flag = 0;
        if (g_state.ctx) flag = fceux11_mapper_mmc3_reset_flag(g_state.ctx);
        av = (av & 0xFFF0u) | static_cast<uint32_t>(flag);
    }
    return CartBR(av);
}
void Mmc3RustBmc810131cWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE); }
void Mmc3RustBmw8544Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE); }
void Mmc3RustBs4xxxrLoWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE); }
void Mmc3RustBs4xxxrHiWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE); }
void Mmc3RustAA6023WramWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE); }
void Mmc3RustAA6023Write(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE); }
void Mmc3RustAA6023FlashWrite(uint32 A, uint8 V) { forward_write(A, V, FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE); }
// BMW8544's read handler latches a low-bus byte ($6a when EXPREGS[0] &
// 0xE0 == 0xC0, otherwise $ff) and re-runs FixMMC3CHR(cmd & 0x7F); Rust
// computes the side effect and returns the mapping plan.
uint8_t Mmc3RustBmw8544Read(uint32 A) {
    if (!fceuindbg) {
        if ((A & 1) == 0 && g_state.ctx && g_expr) {
            const uint8_t bus = ((g_expr[0] & 0xE0) == 0xC0)
                                    ? fceu11::g_bus.read(0x6a)
                                    : fceu11::g_bus.read(0xff);
            forward_read(A, bus, FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ);
        }
    }
    return 0;
}

// C++ read handlers: thin observers of the Rust-owned state cell bytes.
// This mirrors the addrlatch bridge's custom readers (latche / dipswitch).
uint8_t Mmc3RustM12Read(uint32 A) {
    (void)A;
    return g_expr ? g_expr[2] : 0;
}
uint8_t Mmc3RustM115Read(uint32 A) {
    (void)A;
    return g_expr ? g_expr[2] : 0;
}
uint8_t Mmc3RustM45Read(uint32 A) {
    if (!g_expr) return g_cpu.native_layout().DB;
    const uint32_t addr = 1u << ((g_expr[5] & 7u) + 4u);
    const uint32_t db = g_cpu.native_layout().DB;
    return (A & (addr | (addr - 1u))) ? static_cast<uint8_t>(db | 1u)
                                      : static_cast<uint8_t>(db);
}
uint8_t Mmc3RustM254WramRead(uint32 A) {
    if (!g_state.wram || !g_expr) return 0;
    const uint32_t off = (A - 0x6000u) & 0x1FFFu;
    const uint8_t v = g_state.wram[off];
    return g_expr[0] ? v : static_cast<uint8_t>(v ^ g_expr[1]);
}
// 603-5052 answers reads in $4020-$7FFF with its protection register.
uint8_t Mmc3Rust6035052Read(uint32 A) {
    (void)A;
    return g_expr ? g_expr[0] : 0;
}
// 158B answers reads in $5000-$5FFF with the CPU data bus OR the board's
// own table (a constant, not state -- the state is Rust-owned).
uint8_t Mmc3Rust158BProtRead(uint32 A) {
    static const uint8 kLut[8] = {0x00, 0x00, 0x00, 0x01, 0x02, 0x04, 0x0F, 0x00};
    const uint8_t db = g_cpu.native_layout().DB;
    return static_cast<uint8_t>(db | kLut[A & 7]);
}
// 121 / 187 answer reads in $5000-$5FFF from a small constant table
// indexed by their own EXPR latch.
uint8_t Mmc3Rust121Read(uint32 A) {
    (void)A;
    return g_expr ? g_expr[4] : 0;
}
uint8_t Mmc3Rust187Read(uint32 A) {
    (void)A;
    static const uint8 k187Prot[4] = {0x83, 0x83, 0x42, 0x00};
    return k187Prot[g_expr ? (g_expr[1] & 3) : 0];
}
// SHERO answers a read at $4100 with its DIPSW byte.
uint8_t Mmc3RustSheroRead(uint32 A) {
    (void)A;
    return g_dipsw ? *g_dipsw : 0;
}
uint8_t Mmc3RustMmc6Read(uint32 A) {
    if (!g_state.wram) return 0;
    return g_state.wram[A & 0x3FFu];
}
const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_MMC3_M12_READ, Mmc3RustM12Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_M45_READ, Mmc3RustM45Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_M115_READ, Mmc3RustM115Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_M254_WRAM_READ, Mmc3RustM254WramRead},
    {FCEUX11_MAPPER_HANDLER_MMC3_MMC6_READ, Mmc3RustMmc6Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_6035052_READ, Mmc3Rust6035052Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_READ, Mmc3Rust158BProtRead},
    {FCEUX11_MAPPER_HANDLER_MMC3_SHERO_READ, Mmc3RustSheroRead},
    {FCEUX11_MAPPER_HANDLER_MMC3_M121_READ, Mmc3Rust121Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_M187_READ, Mmc3Rust187Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_HPXX_READ, Mmc3RustHpxxRead},
    {FCEUX11_MAPPER_HANDLER_MMC3_T2271_READ, Mmc3RustT2271Read},
    {FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ, Mmc3RustBmw8544Read},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE, Mmc3RustCmdWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE, Mmc3RustIrqWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE, Mmc3RustKt008Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE, Mmc3RustM134Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE, Mmc3RustM12Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE, Mmc3RustM37Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE, Mmc3RustM44Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE, Mmc3RustM45Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE, Mmc3RustM47Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE, Mmc3RustM49Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE, Mmc3RustM52Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE, Mmc3RustM114Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE, Mmc3RustM114ExWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE, Mmc3RustM115Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE, Mmc3RustM196Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO, Mmc3RustM196WriteLo},
    {FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE, Mmc3RustUnlMaliSbWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE, Mmc3RustM205Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0, Mmc3RustGn45Write0},
    {FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1, Mmc3RustGn45Write1},
    {FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE, Mmc3RustM249Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE, Mmc3RustM250Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE, Mmc3RustM250IrqWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE, Mmc3RustM254Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE, Mmc3RustM406CmdWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE, Mmc3RustM406IrqWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_MMC6_WRITE, Mmc3RustMmc6Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE, Mmc3Rust6035052Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE, Mmc3RustA9746Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE, Mmc3RustKof97CmdWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE, Mmc3RustKof97IrqWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE, Mmc3Rust158BProtWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE, Mmc3Rust189Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE, Mmc3Rust208Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE, Mmc3Rust208ProtWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE, Mmc3RustF15Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE, Mmc3RustH2288LoWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE, Mmc3RustH2288HiWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE, Mmc3RustSa9602bWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE, Mmc3RustSheroWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE, Mmc3RustSl1632Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE, Mmc3Rust8in1Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE, Mmc3Rust830118cWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE, Mmc3Rust121Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE, Mmc3Rust121LoWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE, Mmc3Rust187LoWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE, Mmc3Rust187W8000},
    {FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE, Mmc3Rust187W8001},
    {FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE, Mmc3Rust199Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE, Mmc3Rust411120cWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE, Mmc3Rust1024ca1Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE, Mmc3RustSuper24Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE, Mmc3Rust8237Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE, Mmc3Rust8237ExWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE, Mmc3RustHpxxWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE, Mmc3RustHpxxHiWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE, Mmc3RustT2271LoWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE, Mmc3RustFk23cWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE, Mmc3RustFk23cHiWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE, Mmc3RustBmc810131cWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE, Mmc3RustBmw8544Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE, Mmc3RustBs4xxxrLoWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE, Mmc3RustBs4xxxrHiWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE, Mmc3RustAA6023WramWrite},
    {FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE, Mmc3RustAA6023Write},
    {FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE, Mmc3RustAA6023FlashWrite},
};

fceu11::mapper_exec::Env make_env(fceu11::mapper_bridge::BridgeState& s,
                                  const char* tag) noexcept {
    return fceu11::mapper_bridge::make_env(
        s, tag, kReads, sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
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
    if (g_chrr_memory_rand && g_chrr && g_chrr_len > 0) {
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

uint8 fceu11::Mmc3RustExprByte(int i) {
    return (g_expr && i >= 0 && i < 8) ? g_expr[i] : 0;
}

void fceu11::Mmc3RustInit(CartInfo* info, uint32_t board) {
    mapper_bridge::release(g_state);
    g_chrr = nullptr;
    g_chrr_len = 0;
    g_chrr_memory_rand = true;
    g_expr = nullptr;
    g_hooks.release();

    const BoardProfile* prof = find_profile(board);
    if (!prof) {
        FCEU_PrintError("mapper mmc3 rust: unknown board %u",
                        static_cast<unsigned>(board));
        mapper_exec::set_init_failed();
        return;
    }

    MapperSpec spec = mapper_bridge::make_spec(board, info);
    spec.crc32 = info ? info->CRC32 : 0;
    spec.unif_chrram = UNIFchrrama ? 1 : 0;
    spec.prg_kb = prof->prg_kb;
    spec.chr_kb = prof->chr_kb;
    spec.wram_kb = prof->wram_kb;
    spec.battery = (prof->battery_from_info && info && info->battery) ? 1 : 0;
    spec.split_prg_chip = (fceu11::g_bus.prg_size()[1] != 0) ? 1 : 0;
    spec.split_chr_chip = (fceu11::g_bus.chr_size()[1] != 0) ? 1 : 0;
    // External plan P3d-2b: coolboy derives chr/wram sizes from CartInfo
    // and the actual PRG chip size from the bus (legacy CommonInit formulas).
    const bool coolboy = board == fceu11::kMmc3BoardCoolboy ||
                         board == fceu11::kMmc3BoardMindkids ||
                         board == fceu11::kMmc3BoardAA6023;
    if (coolboy) {
        spec.chr_kb = info ? static_cast<uint32_t>(info->vram_size / 1024) : 0;
        spec.wram_kb = info
            ? (info->ines2 ? static_cast<uint32_t>((info->wram_size + info->battery_wram_size) / 1024)
                           : 8u)
            : 0;
        spec.prg_banks_16k = fceu11::g_bus.prg_size()[0] >> 14;
    }

    // D1=b: the bank-mask rewrite stays in C++ Init, exactly as
    // GenMMC3_Init (uint32 arithmetic, including any wrap).
    PRGmask8[0] &= (spec.prg_kb >> 13) - 1;
    CHRmask1[0] &= (spec.chr_kb >> 10) - 1;
    CHRmask2[0] &= (spec.chr_kb >> 11) - 1;

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper mmc3 rust", &init)) {
        return;
    }
    // External plan P3c-2: fk23c derives its PRG mask from the game database
    // (MasterRomInfoParams["bonus"], default 1 -> 0x3F), read at Init time
    // exactly as the legacy board did.
    if (board == fceu11::kMmc3BoardFk23c || board == fceu11::kMmc3BoardFk23ca) {
        int prg_bonus = 1;
        auto it = MasterRomInfoParams.find("bonus");
        if (it != MasterRomInfoParams.end()) prg_bonus = std::atoi(it->second.c_str());
        const uint8_t mask = static_cast<uint8_t>(0x7F >> prg_bonus);
        (void)fceux11_mapper_mmc3_set_prg_mask(g_state.ctx, mask);
    }

    // Engine registration in legacy order:
    // WRAM chunk -> battery buffer -> (cells: KTEX, REGS.., CHRR/EXPR/CMDI/
    // PPUC) -> CHR mapping setup -> hooks.
    if (init.wram_len > 0 && init.wram) {
        SetupCartPRGMapping(0x10, init.wram, init.wram_len, 1);
        AddExState(init.wram, init.wram_len, 0, "WRAM");
    }
    if (init.battery && info) {
        info->addSaveGameBuf(init.wram, init.wram_len);
    }
    g_chrr = find_cell(init, "CHRR", &g_chrr_len);
    if (!g_chrr) {
        // FK23CA registers its own 8 KiB CHR-RAM under the legacy tag "CRAM".
        g_chrr = find_cell(init, "CRAM", &g_chrr_len);
        if (g_chrr) g_chrr_memory_rand = false;
    }
    // et-4320's own CHR-RAM is not filled by legacy's GenMMC3Power either
    // (its file-static shadows the kernel's CHRRAM).
    if (board == fceu11::kMmc3BoardBmc810131c) g_chrr_memory_rand = false;
    if (g_chrr) {
        SetupCartCHRMapping(0x10, g_chrr, g_chrr_len, 1);
    }
    g_expr = find_cell(init, "EXPR", nullptr);
    g_dipsw = find_cell(init, "DIPSW", nullptr);
    g_dpsw = find_cell(init, "DPSW", nullptr);
    mapper_bridge::register_cells(init);
    // External plan P3d-2a: bs4xxxr registers its own second 8 KiB WRAM
    // after the generic cells (chunk also named "WRAM"); map it on chip
    // 0x10, replacing the kernel WRAM mapped above.
    {
        uint32_t second_wram_len = 0;
        uint8_t* second_wram = find_cell(init, "WRAM", &second_wram_len);
        if (second_wram && second_wram_len > 0) {
            SetupCartPRGMapping(0x10, second_wram, second_wram_len, 1);
        }
    }
    // External plan P3d-2b: coolboy's CFI (chip 0x11) and Flash (chip 0x12)
    // buffers exist only for battery carts; the Flash cell (FLAS) holds the
    // PRG image copy and is the battery save buffer.
    if (coolboy && info && info->battery) {
        if (!g_coolboy_cfi_ready) {
            for (size_t i = 0; i < sizeof(kCoolboyCfiData); ++i) {
                g_coolboy_cfi[i * 2] = g_coolboy_cfi[i * 2 + 1] = kCoolboyCfiData[i];
            }
            g_coolboy_cfi_ready = true;
        }
        SetupCartPRGMapping(0x11, g_coolboy_cfi, sizeof(g_coolboy_cfi), 0);
        uint32_t flash_len = 0;
        uint8_t* flash_cell = find_cell(init, "FLAS", &flash_len);
        if (flash_cell && flash_len > 0) {
            const uint32_t prg_size = fceu11::g_bus.prg_size()[0];
            const uint8_t* prg = fceu11::g_bus.prg_ptr()[0];
            if (prg && prg_size > 0) {
                for (uint32_t i = 0; i < flash_len; ++i) {
                    flash_cell[i] = prg[i % prg_size];
                }
            }
            SetupCartPRGMapping(0x12, flash_cell, flash_len, 1);
            info->addSaveGameBuf(flash_cell, flash_len);
        }
    }
    // SA-9602B registers the UNIF CHR-RAM as its battery buffer (its Init
    // does mmc3opts |= 2 and addSaveGameBuf(UNIFchrrama, 32 * 1024)).
    if (board == kSentinelSa9602b && info) {
        info->addSaveGameBuf(UNIFchrrama, 32 * 1024);
    }

    g_hooks.install_hb(&Mmc3RustHBlank);
    // PPU_hook boards: M165 (M165PPU), M118/TKSROM and UNIF TLSROM (TKSPPU).
    if (board == 165 || board == 118 || board == kSentinelTlsrom ||
        board == fceu11::kMmc3BoardBmc810131c) {
        g_hooks.install_ppu(&Mmc3RustPpuChrRead);
    }

    if (info) {
        info->Power = Mmc3RustPower;
        info->Reset = Mmc3RustReset;
        info->Close = Mmc3RustClose;
    }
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

// The 31 iNES-numbered MMC3 entries (P2 pilot boards + P3). 116/199 stay
// legacy in boards/mmc3.cpp and are NOT registered here.
#define MMC3_RUST_ENTRY(var, num, name, init)                              \
    static MapperEntryRegister var{                                        \
        MapperEntry{num, name, &init,                                      \
            [](Bus& bus) { return std::make_unique<Mmc3RustCart>(bus); }}};

MMC3_RUST_ENTRY(kMapper4RustRegister, 4, "MMC3", Mapper4_Init)
MMC3_RUST_ENTRY(kMapper12RustRegister, 12, "REX DBZ 5", Mapper12_Init)
MMC3_RUST_ENTRY(kMapper37RustRegister, 37, "PAL-ZZ SMB/TETRIS", Mapper37_Init)
MMC3_RUST_ENTRY(kMapper44RustRegister, 44, "MMC3 BMC Pirate", Mapper44_Init)
MMC3_RUST_ENTRY(kMapper45RustRegister, 45, "MMC3 BMC Pirate 45", Mapper45_Init)
MMC3_RUST_ENTRY(kMapper47RustRegister, 47, "MMC3 BMC Pirate 47", Mapper47_Init)
MMC3_RUST_ENTRY(kMapper49RustRegister, 49, "MMC3 BMC Pirate 49", Mapper49_Init)
MMC3_RUST_ENTRY(kMapper52RustRegister, 52, "MMC3 BMC Pirate 52", Mapper52_Init)
MMC3_RUST_ENTRY(kMapper74RustRegister, 74, "MMC3 BMC Pirate 74", Mapper74_Init)
MMC3_RUST_ENTRY(kMapper76RustRegister, 76, "NAMCOT 108 Rev. A", Mapper76_Init)
MMC3_RUST_ENTRY(kMapper114RustRegister, 114, "MMC3 BMC Pirate 114", Mapper114_Init)
MMC3_RUST_ENTRY(kMapper115RustRegister, 115, "MMC3 BMC Pirate 115", Mapper115_Init)
MMC3_RUST_ENTRY(kMapper118RustRegister, 118, "TSKROM", TKSROM_Init)
MMC3_RUST_ENTRY(kMapper119RustRegister, 119, "MMC3 BMC Pirate 119", Mapper119_Init)
MMC3_RUST_ENTRY(kMapper134RustRegister, 134, "MMC3 BMC Pirate 134", Mapper134_Init)
MMC3_RUST_ENTRY(kMapper165RustRegister, 165, "MMC3 BMC Pirate 165", Mapper165_Init)
// External plan P2: mapper 189 used to register itself from boards/189.cpp
// with a legacy Cart; the number and the (empty) name are unchanged.
MMC3_RUST_ENTRY(kMapper189RustRegister, 189, "", Mapper189_Init)
// External plan P2b: mapper 123 and mapper 14 used to register themselves
// from their own board files; the numbers and the names are unchanged.
MMC3_RUST_ENTRY(kMapper123RustRegister, 123, "MMC3 PIRATE H2288", UNLH2288_Init)
MMC3_RUST_ENTRY(kMapper14RustRegister, 14, "REX SL-1632", UNLSL1632_Init)
// External plan P3b: 121 / 187 / 199 used to register from their own files
// (199 from mmc3.cpp); the numbers and names are unchanged.
MMC3_RUST_ENTRY(kMapper121RustRegister, 121, "MMC3 PIRATE PROT. A", Mapper121_Init)
MMC3_RUST_ENTRY(kMapper187RustRegister, 187, "", Mapper187_Init)
MMC3_RUST_ENTRY(kMapper199RustRegister, 199, "Waixing DBZ variant", Mapper199_Init)
// External plan P3c-2: mapper 176 used to register itself from boards/fk23c.cpp;
// the number and the name are unchanged.
MMC3_RUST_ENTRY(kMapper176RustRegister, 176, "BMCFK23C", BMCFK23C_Init)
MMC3_RUST_ENTRY(kMapper191RustRegister, 191, "TW MMC3+VRAM Rev. A", Mapper191_Init)
MMC3_RUST_ENTRY(kMapper192RustRegister, 192, "MMC3 BMC Pirate 192", Mapper192_Init)
MMC3_RUST_ENTRY(kMapper194RustRegister, 194, "MMC3 BMC Pirate 194", Mapper194_Init)
MMC3_RUST_ENTRY(kMapper195RustRegister, 195, "MMC3 BMC Pirate 195", Mapper195_Init)
MMC3_RUST_ENTRY(kMapper196RustRegister, 196, "MMC3 BMC Pirate 196", Mapper196_Init)
MMC3_RUST_ENTRY(kMapper197RustRegister, 197, "MMC3 BMC Pirate 197", Mapper197_Init)
MMC3_RUST_ENTRY(kMapper198RustRegister, 198, "MMC3 BMC Pirate 198", Mapper198_Init)
MMC3_RUST_ENTRY(kMapper205RustRegister, 205, "MMC3 BMC Pirate 205", Mapper205_Init)
MMC3_RUST_ENTRY(kMapper245RustRegister, 245, "MMC3 BMC Pirate 245", Mapper245_Init)
MMC3_RUST_ENTRY(kMapper249RustRegister, 249, "MMC3 BMC Pirate 249", Mapper249_Init)
MMC3_RUST_ENTRY(kMapper250RustRegister, 250, "MMC3 BMC Pirate 250", Mapper250_Init)
MMC3_RUST_ENTRY(kMapper254RustRegister, 254, "MMC3 BMC Pirate 254", Mapper254_Init)
MMC3_RUST_ENTRY(kMapper361RustRegister, 361, "OK-411", GN45_Init)
MMC3_RUST_ENTRY(kMapper366RustRegister, 366, "GN-45", GN45_Init)
MMC3_RUST_ENTRY(kMapper406RustRegister, 406, "MMC3 BMC Pirate 406", Mapper406_Init)

#undef MMC3_RUST_ENTRY

// UNIF-only boards (no iNES mapper number): separate registration list, so
// find_mapper(sentinel) stays null while the UNIF loader resolves them via
// find_mapper_by_init.
#define MMC3_UNIF_ENTRY(var, num, name, init)                              \
    static UnifMapperEntryRegister var{                                    \
        MapperEntry{num, name, &init,                                      \
            [](Bus& bus) { return std::make_unique<Mmc3RustCart>(bus); }}};

MMC3_UNIF_ENTRY(kUnifMaliSbRegister, kSentinelMalisb, "MALISB", UNLMaliSB_Init)
MMC3_UNIF_ENTRY(kUnifTbromRegister, kSentinelTbrom, "TBROM", TBROM_Init)
MMC3_UNIF_ENTRY(kUnifTeromRegister, kSentinelTerom, "TEROM", TEROM_Init)
MMC3_UNIF_ENTRY(kUnifTfromRegister, kSentinelTfrom, "TFROM", TFROM_Init)
MMC3_UNIF_ENTRY(kUnifTgromRegister, kSentinelTgrom, "TGROM", TGROM_Init)
MMC3_UNIF_ENTRY(kUnifTkromRegister, kSentinelTkrom, "TKROM", TKROM_Init)
MMC3_UNIF_ENTRY(kUnifTlromRegister, kSentinelTlrom, "TLROM", TLROM_Init)
MMC3_UNIF_ENTRY(kUnifTsromRegister, kSentinelTsrom, "TSROM", TSROM_Init)
MMC3_UNIF_ENTRY(kUnifTlsromRegister, kSentinelTlsrom, "TLSROM", TLSROM_Init)
MMC3_UNIF_ENTRY(kUnifTqromRegister, kSentinelTqrom, "TQROM", TQROM_Init)
MMC3_UNIF_ENTRY(kUnifHkromRegister, kSentinelHkrom, "HKROM", HKROM_Init)

#undef MMC3_UNIF_ENTRY

}  // namespace

}  // namespace fceu11

// Board Init trampolines (declared in ines.h / unif.h).
void Mapper4_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 4); }
void Mapper12_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 12); }
void Mapper37_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 37); }
void Mapper44_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 44); }
void Mapper45_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 45); }
void Mapper47_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 47); }
void Mapper49_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 49); }
void Mapper52_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 52); }
void Mapper74_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 74); }
void Mapper76_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 76); }
void Mapper114_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 114); }
void Mapper115_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 115); }
void Mapper119_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 119); }
void Mapper134_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 134); }
void Mapper165_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 165); }
void Mapper191_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 191); }
void Mapper192_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 192); }
void Mapper194_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 194); }
void Mapper195_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 195); }
void Mapper196_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 196); }
void Mapper197_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 197); }
void Mapper198_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 198); }
void Mapper205_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 205); }
void Mapper245_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 245); }
void Mapper249_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 249); }
void Mapper250_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 250); }
void Mapper254_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 254); }
void Mapper406_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 406); }
void GN45_Init(CartInfo* info) {
    const uint32_t board = (info && info->mapper_number == 366) ? 366u : 361u;
    fceu11::Mmc3RustInit(info, board);
}
void UNLMaliSB_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelMalisb); }
void TBROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTbrom); }
void TEROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTerom); }
void TFROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTfrom); }
void TGROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTgrom); }
void TKROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTkrom); }
void TLROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTlrom); }
void TSROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTsrom); }
void TLSROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTlsrom); }
void TQROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelTqrom); }
void HKROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, kSentinelHkrom); }
void TKSROM_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, 118); }
