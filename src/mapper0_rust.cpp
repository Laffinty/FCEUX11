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
// mapper0_rust.cpp — the ONLY C++ call site of the fceux11_mapper_* C ABI for
// mapper 0. P1 unified the two per-family surfaces into one board-parameterised
// set (board 0 = NROM, see src/rust/crates/fceux11-mapper/src/ffi.rs).
//
// Layout of this file:
//   1. live context (the Rust cart, its WRAM) and the failure flags
//   2. NROM_Init trampoline + rust init/power/close thunks
//   3. RustNromCart
//
// The plan executor moved to src/mapper_rust_exec.cpp in P1: every Rust mapper
// runs through that one now, so the op table has exactly one implementation.
// The two rules it enforces are unchanged:
//   * Rust decides, C++ executes. Every op in a plan lands on the same Bus
//     entry points the legacy code uses, so the bank-mask math has exactly one
//     implementation.
//   * An unknown op or handler id is a hard error, never a skipped item.

#include "mapper0_rust.h"
#include "mapper_rust_exec.h"

#include <cstdlib>
#include <cstring>

#include "boards/mapinc_bus.h"   // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "ines.h"                // ROM_size / VROM_size
#include "rust/fceux11_rust.h"   // fceux11_mapper_*

namespace {

// ---------------------------------------------------------------------------
// 1. State
// ---------------------------------------------------------------------------

int  g_last_plan_len = 0;
int  g_last_plan_errors = 0;

// The live Rust context, or null. Owned here: Rust allocated it, we free it,
// and we free the PREVIOUS one when a new cartridge is created. That mirrors
// the legacy lifetime, where WRAM_owner was reassigned on the next NROM_Init.
struct MapperCtx* g_ctx = nullptr;
// The WRAM Rust handed us for the live context.
uint8_t* g_wram = nullptr;
uint32_t g_wram_len = 0;

// ---------------------------------------------------------------------------
// 2. Executor environment
// ---------------------------------------------------------------------------

// What the shared executor needs to know about mapper 0.  Built per call
// because `g_wram` changes with every cartridge.
fceu11::mapper_exec::Env make_env() noexcept {
    fceu11::mapper_exec::Env env;
    env.tag = "mapper0 rust";
    env.wram = g_wram;
    // No extra handlers: mapper 0 accepts handler id 0 only, so any other id
    // stays a hard error — exactly what its private executor did.
    env.last_plan_len = &g_last_plan_len;
    env.last_plan_errors = &g_last_plan_errors;
    return env;
}

}  // namespace

// ---------------------------------------------------------------------------
// 3. Trampoline + thunks
// ---------------------------------------------------------------------------

void NROM_Init(CartInfo* info) {
    // The init-failure flag is cleared at loader entry (iNES_Init /
    // InitializeBoard), not here: clearing it per board init would leave a
    // later load of a non-Rust board poisoned by an earlier failure (R23).

    // --- rust path -------------------------------------------------------
    // Release the previous cartridge first. This is the one place a context is
    // freed, and it matches the legacy lifetime (see the g_ctx comment).
    if (g_ctx) {
        fceux11_mapper_close(g_ctx);
        g_ctx = nullptr;
        g_wram = nullptr;
        g_wram_len = 0;
    }

    MapperSpec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.board = 0;   // NROM; the unified ABI dispatches on this once, in create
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

    if (fceu11::mapper_exec::test_inject_init_failure(0)) {
        FCEU_PrintError("mapper 0 rust: injected init failure (test probe)");
        fceu11::mapper_exec::set_init_failed();
        return;
    }

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    const int rc = fceux11_mapper_create(&spec, &init);
    if (rc != 0) {
        FCEU_PrintError("mapper 0 rust: create failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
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
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper_power(g_ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("mapper 0 rust: power failed (%d)", rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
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

// The flag itself lives in mapper_rust_exec.{h,cpp} since P2 — every Rust
// board path reports through it. These two keep the name the loaders already
// include this header for.
bool mapper_init_failed() noexcept { return mapper_exec::init_failed(); }
void clear_mapper_init_failed() noexcept { mapper_exec::clear_init_failed(); }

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
    const uint32_t n = fceux11_mapper_snapshot(g_ctx, out.data(), 16);
    if (n != 16) {
        FCEU_PrintError("mapper 0 rust: snapshot failed (%u)", n);
        out.clear();   // an empty body, like the Cart default — never a short one
    }
    return out;
}

}  // namespace fceu11
