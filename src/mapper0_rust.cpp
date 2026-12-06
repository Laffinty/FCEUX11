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
// mapper0_rust.cpp — the ONLY C++ call site of the fceux11_mapper0_* C ABI.
//
// Layout of this file:
//   1. backend snapshot (config + env)
//   2. the plan executor — the single place that writes to the bus
//   3. NROM_Init trampoline + rust init/power/close thunks
//   4. RustNromCart
//
// Two rules this file exists to enforce:
//   * Rust decides, C++ executes. Every op in a plan lands here, through the
//     same Bus entry points the legacy code uses, so the bank-mask math has
//     exactly one implementation.
//   * An unknown op or handler id is a hard error, never a skipped item.

#include "mapper0_rust.h"

#include <cstdlib>
#include <cstring>

#include "boards/mapinc_bus.h"   // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "ines.h"                // ROM_size / VROM_size
#include "rust/fceux11_rust.h"   // fceux11_mapper0_*

namespace {

// ---------------------------------------------------------------------------
// 1. Backend snapshot
// ---------------------------------------------------------------------------

int  g_backend = -1;   // -1 = not resolved yet
bool g_init_failed = false;
int  g_last_plan_len = 0;
int  g_last_plan_errors = 0;

int resolve_backend() noexcept {
    // The environment wins over the configured value: tests set it, and a test
    // that could not override the driver's config would be untestable.
    if (const char* env = std::getenv("FCEUX11_MAPPER_BACKEND")) {
        if (env[0] == '1') return static_cast<int>(fceu11::MapperBackend::Rust);
        if (env[0] == '0') return static_cast<int>(fceu11::MapperBackend::Cxx);
    }
    return static_cast<int>(fceu11::MapperBackend::Cxx);
}

// The live Rust context, or null. Owned here: Rust allocated it, we free it,
// and we free the PREVIOUS one when a new cartridge is created. That mirrors
// the legacy lifetime, where WRAM_owner is reassigned on the next NROM_Init.
struct Mapper0Ctx* g_ctx = nullptr;
// The WRAM Rust handed us for the live context (for the mapping signature).
uint8_t* g_wram = nullptr;
uint32_t g_wram_len = 0;

// ---------------------------------------------------------------------------
// 2. Plan executor
// ---------------------------------------------------------------------------

// Apply one op. Returns false on anything it does not recognise.
bool apply_op(const PlanOp& op) noexcept {
    switch (op.kind) {
        case 1:  // SETPRG8
            setprg8(op.a, op.b);
            return true;
        case 2:  // SETPRG8R (aux = chip)
            setprg8r(op.aux, op.a, op.b);
            return true;
        case 3:  // SETPRG16
            setprg16(op.a, op.b);
            return true;
        case 4:  // SETPRG32
            setprg32(op.a, op.b);
            return true;
        case 5:  // SETCHR1
            setchr1(op.a, op.b);
            return true;
        case 6:  // SETCHR4
            setchr4(op.a, op.b);
            return true;
        case 7:  // SETCHR8
            setchr8(op.b);
            return true;
        case 8:  // SETMIRROR
            setmirror(op.a);
            return true;
        case 9:  // SETMIRRORW — c/d are not representable in one op yet.
            FCEU_PrintError("mapper0 rust: SETMIRRORW is not implemented");
            return false;
        case 10:  // SETNTAMEM — the memory pointer is not representable in one op.
            FCEU_PrintError("mapper0 rust: SETNTAMEM is not implemented");
            return false;
        case 11:  // INSTALL_READ
            if (op.aux != 0) {
                FCEU_PrintError("mapper0 rust: unknown read handler id %u",
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetReadHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), CartBR);
            return true;
        case 12:  // INSTALL_WRITE
            if (op.aux != 0) {
                FCEU_PrintError("mapper0 rust: unknown write handler id %u",
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetWriteHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), CartBW);
            return true;
        case 13:  // CHEAT_RAM (a = pages, b = addr)
            FCEU_CheatAddRAM(static_cast<int>(op.a), op.b, g_wram);
            return true;
        default:
            FCEU_PrintError("mapper0 rust: unknown plan op kind %u",
                            static_cast<unsigned>(op.kind));
            return false;
    }
}

// Apply a whole plan. Stops at the first op it cannot apply — continuing would
// leave the bus in a state no mapper asked for.
void apply_plan(const Plan& plan) noexcept {
    g_last_plan_len = 0;
    g_last_plan_errors = 0;
    const uint32_t n = plan.len;
    for (uint32_t i = 0; i < n; ++i) {
        if (!apply_op(plan.ops[i])) {
            ++g_last_plan_errors;
            g_init_failed = true;
            return;
        }
        ++g_last_plan_len;
    }
}

}  // namespace

// ---------------------------------------------------------------------------
// 3. Trampoline + thunks
// ---------------------------------------------------------------------------

void NROM_Init(CartInfo* info) {
    fceu11::clear_mapper_init_failed();

    if (fceu11::mapper_backend() != static_cast<int>(fceu11::MapperBackend::Rust)) {
#if FCEUX11_MAPPER0_LEGACY
        NromInitLegacy(info);
#else
        // P4 removes the legacy half; reaching here would mean the flag and
        // the default backend disagree.
        FCEU_PrintError("mapper 0: legacy backend is not built");
        fceu11::clear_mapper_init_failed();
        g_init_failed = true;
#endif
        return;
    }

    // --- rust path -------------------------------------------------------
    // Release the previous cartridge first. This is the one place a context is
    // freed, and it matches the legacy lifetime (see the g_ctx comment).
    if (g_ctx) {
        fceux11_mapper0_close(g_ctx);
        g_ctx = nullptr;
        g_wram = nullptr;
        g_wram_len = 0;
    }

    Mapper0Spec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.mapper_number = static_cast<uint32_t>(info->mapper_number);
    // Bank counts come from the bus, not from the iNES globals: the UNIF loader
    // never touches ROM_size/VROM_size, and both loaders have already called
    // SetupCartPRGMapping(0, ...) by the time a board init runs
    // (ines_load.cpp:282, unif_load.cpp:148). Rounded UP because a UNIF board
    // may carry a PRG chip smaller than 16 KiB (unif_load.cpp:142-143 clamps to
    // 2048 bytes), which the legacy path maps through prg_mask2 — refusing it
    // here would be a regression, and NROM's plan never uses these numbers for
    // mapping anyway (it emits ~1 / ~0 and lets the C++ masks do the work).
    const uint32_t prg_bytes = fceu11::g_bus.prg_size()[0];
    const uint32_t chr_bytes = fceu11::g_bus.chr_size()[0];
    spec.prg_banks_16k = (prg_bytes + 16383u) / 16384u;
    spec.chr_banks_8k = (chr_bytes + 8191u) / 8192u;
    spec.mirror = static_cast<uint32_t>(info->mirror);
    spec.battery = static_cast<uint8_t>(info->battery ? 1 : 0);
    spec.ines2 = static_cast<uint8_t>(info->ines2 ? 1 : 0);
    spec.submapper = static_cast<uint8_t>(info->submapper);
    spec.wram_size_hdr = info->wram_size;
    spec.bat_wram_hdr = info->battery_wram_size;

    Mapper0Init init;
    std::memset(&init, 0, sizeof(init));
    const int rc = fceux11_mapper0_create(&spec, &init);
    if (rc != 0) {
        FCEU_PrintError("mapper 0 rust: create failed (%d)", rc);
        g_init_failed = true;
        return;
    }

    g_ctx = init.ctx;
    g_wram = init.wram;
    g_wram_len = init.wram_len;

    // WRAM initial contents are NOT Rust's to decide: FCEU_gmalloc fills
    // through FCEU_MemoryRand(ptr, size, default_zero=true), whose bytes depend
    // on RAMInitOption (0/2 -> 0x00, 1 -> 0xFF, 3 -> xoroshiro128+). Rust
    // hands back a zeroed buffer, so the pattern has to be applied here or the
    // two backends diverge for options 1 and 3.
    FCEU_MemoryRand(g_wram, g_wram_len, true);

    // Engine registration, in the same order the legacy init uses. All of it
    // happens while info->cart_obj is still null, which is what makes
    // addSaveGameBuf land in CartInfo::SaveGame — the only container the
    // battery writer reads.
    SetupCartPRGMapping(0x10, g_wram, g_wram_len, 1);
    if (info->battery) {
        info->addSaveGameBuf(g_wram, g_wram_len);
    }
    AddExState(g_wram, g_wram_len, 0, "WRAM");

    info->Power = Mapper0RustPower;
    info->Close = Mapper0RustClose;
}

void Mapper0RustPower(void) {
    if (!g_ctx) {
        FCEU_PrintError("mapper 0 rust: power without a context");
        g_init_failed = true;
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper0_power(g_ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 0 rust: power failed (%d)", rc);
        g_init_failed = true;
        return;
    }
    apply_plan(plan);
}

void Mapper0RustClose(void) {
    // Deliberately a no-op, and this is a parity decision rather than a leak
    // oversight:
    //   * With a cart object installed (always, for mapper 0), the loader
    //     overwrites info->Close with CartInfo_CloseForward, so the legacy
    //     LatchClose never runs either — the legacy WRAM survives until the
    //     next NROM_Init reassigns WRAM_owner.
    //   * FCEU_CheatAddRAM handed the engine a raw pointer to this buffer.
    //     Freeing it here would leave a dangling pointer in the cheat tables
    //     for as long as the previous game stays loaded.
    // So the context is released by the next NROM_Init, exactly like legacy.
}

namespace fceu11 {

int mapper_backend() noexcept {
    if (g_backend < 0) g_backend = resolve_backend();
    return g_backend;
}

void set_mapper_backend(int backend) noexcept {
    const int wanted = backend ? static_cast<int>(MapperBackend::Rust)
                               : static_cast<int>(MapperBackend::Cxx);
    // An explicit environment override still wins, so a test can force a
    // backend without touching the driver's config.
    const int resolved = resolve_backend();
    g_backend = (std::getenv("FCEUX11_MAPPER_BACKEND") != nullptr) ? resolved : wanted;
}

bool mapper_init_failed() noexcept { return g_init_failed; }
void clear_mapper_init_failed() noexcept { g_init_failed = false; }

int mapper_last_plan_len() noexcept { return g_last_plan_len; }
int mapper_last_plan_errors() noexcept { return g_last_plan_errors; }

void RustNromCart::on_power() noexcept {
    Mapper0RustPower();
}

void RustNromCart::on_close() noexcept {
    // See Mapper0RustClose: parity with legacy, which also keeps its WRAM.
    Mapper0RustClose();
}

std::vector<uint8_t> RustNromCart::save_mapper_state() const noexcept {
    std::vector<uint8_t> out(16, 0);
    if (!g_ctx) return out;
    const uint32_t n = fceux11_mapper0_snapshot(g_ctx, out.data(), 16);
    if (n != 16) {
        FCEU_PrintError("mapper 0 rust: snapshot failed (%u)", n);
        out.clear();   // an empty body, like the Cart default — never a short one
    }
    return out;
}

}  // namespace fceu11
