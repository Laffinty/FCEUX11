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
// MMC3 framework expansion P1-e: the shared bridge template moved to
// src/mapper_rust_bridge.{h,cpp}. This file keeps only mapper 0's own parts:
// the NROM_Init trampoline, the bank-count fields, the engine registration
// order and the failure flag wrappers.

#include "mapper0_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstdlib>
#include <cstring>

#include "boards/mapinc_bus.h"   // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "ines.h"                // ROM_size / VROM_size
#include "rust/fceux11_rust.h"   // fceux11_mapper_*

namespace {

// The live Rust context and the fields the engine sees. Owned here: Rust
// allocated it, we free it, and we release the PREVIOUS one when a new
// cartridge is created — the legacy lifetime, where WRAM_owner was
// reassigned on the next NROM_Init.
fceu11::mapper_bridge::BridgeState g_state;

fceu11::mapper_exec::Env make_env() noexcept {
    // No extra handlers: mapper 0 accepts handler id 0 only, so any other id
    // stays a hard error — exactly what its private executor did.
    return fceu11::mapper_bridge::make_env(g_state, "mapper0 rust", nullptr, 0,
                                           nullptr, 0);
}

}  // namespace

// ---------------------------------------------------------------------------
// Trampoline + thunks
// ---------------------------------------------------------------------------

void NROM_Init(CartInfo* info) {
    // The init-failure flag is cleared at loader entry (iNES_Init /
    // InitializeBoard), not here: clearing it per board init would leave a
    // later load of a non-Rust board poisoned by an earlier failure (R23).

    // Release the previous cartridge first. This is the one place a context is
    // freed, and it matches the legacy lifetime.
    fceu11::mapper_bridge::release(g_state);

    MapperSpec spec = fceu11::mapper_bridge::make_spec(0, info);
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

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!fceu11::mapper_bridge::create_context(g_state, spec, "mapper 0 rust",
                                               &init)) {
        return;
    }

    // WRAM initial contents are NOT Rust's to decide: FCEU_gmalloc fills
    // through FCEU_MemoryRand(ptr, size, default_zero=true), whose bytes depend
    // on RAMInitOption (0/2 -> 0x00, 1 -> 0xFF, 3 -> xoroshiro128+). Rust
    // hands back a zeroed buffer, so the pattern has to be applied here or the
    // two backends diverge for options 1 and 3.
    FCEU_MemoryRand(g_state.wram, g_state.wram_len, true);

    // Engine registration, in the same order the legacy init uses. All of it
    // happens while info->cart_obj is still null, which is what makes
    // addSaveGameBuf land in CartInfo::SaveGame — the only container the
    // battery writer reads.
    SetupCartPRGMapping(0x10, g_state.wram, g_state.wram_len, 1);
    if (info->battery) {
        info->addSaveGameBuf(g_state.wram, g_state.wram_len);
    }
    AddExState(g_state.wram, g_state.wram_len, 0, "WRAM");
    fceu11::mapper_bridge::register_cells(init);

    info->Power = Mapper0RustPower;
    info->Close = Mapper0RustClose;
}

void Mapper0RustPower(void) {
    fceu11::mapper_bridge::apply_power(g_state, "mapper 0 rust", make_env());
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

int mapper_last_plan_len() noexcept { return g_state.last_plan_len; }
int mapper_last_plan_errors() noexcept { return g_state.last_plan_errors; }

void RustNromCart::on_power() noexcept {
    Mapper0RustPower();
}

void RustNromCart::on_close() noexcept {
    // See Mapper0RustClose: parity with legacy, which also keeps its WRAM.
    Mapper0RustClose();
}

std::vector<uint8_t> RustNromCart::save_mapper_state() const noexcept {
    return mapper_bridge::snapshot_exact(g_state, "mapper 0 rust", 16);
}

}  // namespace fceu11
