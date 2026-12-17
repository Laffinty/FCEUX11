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
// mapper_latch_rust.cpp — the datalatch family (mappers 2 / 3 / 7 / 13) on the
// Rust backend.
//
// MMC3 framework expansion P1-e: the shared bridge template (live context,
// spec fill, create failure handling, Env, phase thunks, snapshot wrapper,
// cells registration) lives in src/mapper_rust_bridge.{h,cpp}. This file keeps
// the family's own parts: the latch write handler, the two engine-registration
// shapes and the parity-sensitive tag order.
//
// Parity notes (read before changing anything):
//
// * The **init phase** reproduces legacy `Latch_Init` op for op, including its
//   asymmetries.  Two of them are load-bearing:
//   - The "WRAM" state tag is registered ONLY on the non-NES-2 branch
//     (`Latch_Init:116-126`); the NES 2.0 branch has no such tag
//     (`Latch_Init:83-115`).  The tag's presence and its ORDER in the state
//     file are part of the savestate layout, so this must be reproduced
//     exactly.
//   - The two battery branches key on DIFFERENT fields: the non-NES-2 branch
//     registers the battery buffer when `info->battery` is set
//     (`Latch_Init:122-124`), the NES 2.0 branch when
//     `info->battery_wram_size` is set (`Latch_Init:111-114`).  They are not
//     interchangeable.
// * The **"LATC" tag** is registered after it, on every board, and points at
//   the Rust-owned live latch byte.  The savestate loader writes the restored
//   value straight into it, and `LatchRustStateRestore` then re-applies the
//   mapping for that value (legacy `StateRestore` does exactly this).
// * The WRAM contents are NOT initialised by Rust: the Rust side owns the
//   allocation, but the fill pattern belongs to `FCEU_MemoryRand` on this
//   side, exactly like legacy's `FCEU_gmalloc` did it.

#include "mapper_latch_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// The handler id of the latch write handler (frozen in the Rust plan table;
// reaches C++ through the generated header).
constexpr uint8_t kLatchWriteHandlerId = FCEUX11_MAPPER_HANDLER_LATCH_WRITE;

// The live Rust context and the fields the engine sees. Owned here: Rust
// allocated it, we free it — at the NEXT init, mirroring legacy, where the
// file-scope `WRAM_owner` is reassigned (and thus the previous block freed)
// on every latch load.
fceu11::mapper_bridge::BridgeState g_state;

// Forward declaration: the executor installs this handler, and the handler
// itself is defined further down.
void RustLatchWrite(uint32 A, uint8 V);

// What the shared executor needs to know about this family.
fceu11::mapper_exec::Env make_env() noexcept {
    // The one handler this family adds on top of the engine's id 0 (CartBW).
    static const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
        {kLatchWriteHandlerId, RustLatchWrite},
    };
    return fceu11::mapper_bridge::make_env(g_state, "mapper latch rust", nullptr,
                                           0, kWrites,
                                           sizeof(kWrites) / sizeof(kWrites[0]));
}

// ---------------------------------------------------------------------------
// The latch write handler — the only place that reads the bus
// ---------------------------------------------------------------------------

// The bus byte the CPU would read at `addr` BEFORE the re-mapping.  Legacy
// computes it inside the mapper (`latche = V & CartBR(A)`); Rust never
// touches the bus, so it is read here and handed over.  The masking itself
// happens on the Rust side, so the arithmetic exists once.
//
// The read is skipped entirely when the board has no bus conflict, so the
// non-conflicting path performs exactly the same bus activity as legacy.
void RustLatchWrite(uint32 A, uint8 V) {
    if (!g_state.ctx) {
        FCEU_PrintError("mapper latch rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    uint8 busval = 0;
    if (g_state.bus_conflict) {
        busval = CartBR(A);
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_write(g_state.ctx, A, V, busval, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: write failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

}  // namespace

// ---------------------------------------------------------------------------
// Init / power / close / state-restore thunks
// ---------------------------------------------------------------------------

void fceu11::LatchRustReleaseContext() noexcept {
    mapper_bridge::release(g_state);
}

void fceu11::LatchRustInit(CartInfo* info, uint32_t board) {
    // Release the previous context.  The Rust path owns its own WRAM and the
    // legacy one no longer exists (mapper Rust P3 deleted it), so releasing the
    // context is the whole job — it happens at the next init, which is when
    // legacy reassigned its WRAM owner too.
    mapper_bridge::release(g_state);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper latch rust",
                                       &init)) {
        return;
    }

    // --- engine registration, in legacy's order -------------------------
    //
    // legacy (non-NES-2 branch): allocate -> SetupCartPRGMapping ->
    //   [addSaveGameBuf] -> AddExState("WRAM")
    // legacy (NES 2.0 branch):   allocate -> SetupCartPRGMapping ->
    //   SetReadHandler -> SetWriteHandler -> setprg8r -> [addSaveGameBuf]
    // both:                    AddExState("LATC")
    if (init.wram_enabled) {
        // The fill pattern is this side's business: FCEU_MemoryRand is what
        // legacy's FCEU_gmalloc ran, and it depends on RAMInitOption.
        FCEU_MemoryRand(g_state.wram, g_state.wram_len, true);
        SetupCartPRGMapping(0x10, g_state.wram, g_state.wram_len, 1);
    }

    // The init-phase bus effects (NES 2.0 branch only — the non-NES-2 branch
    // has none, which is why its $6000 window keeps whatever the engine's
    // page table holds).
    if (!mapper_bridge::apply_begin(g_state, "mapper latch rust", make_env())) {
        return;
    }

    if (init.wram_enabled) {
        if (info->ines2) {
            // NES 2.0 branch: the battery decision keys on the PRG-NVRAM
            // size, NOT on the header's battery bit.
            if (info->battery_wram_size) {
                info->addSaveGameBuf(g_state.wram, g_state.wram_len);
            }
        } else {
            if (info->battery) {
                info->addSaveGameBuf(g_state.wram, g_state.wram_len);
            }
            AddExState(g_state.wram, g_state.wram_len, 0, "WRAM");
        }
    }
    // Generic per-context cells (P1-b); empty for the datalatch family today.
    mapper_bridge::register_cells(init);
    // The "LATC" tag is registered last, on every board, and points at the
    // live Rust latch byte.
    AddExState(g_state.latche, 1, 0, "LATC");

    info->Power = LatchRustPower;
    info->Close = LatchRustClose;
    GameStateRestore = LatchRustStateRestore;
}

void fceu11::LatchRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper latch rust", make_env());
}

void fceu11::LatchRustClose(void) {
    // Deliberately a no-op, and this is a parity decision rather than a leak
    // oversight:
    //   * With a cart object installed (always, for these mappers), the loader
    //     overwrites info->Close with CartInfo_CloseForward, so the legacy
    //     LatchClose never runs either — the legacy WRAM survives until the
    //     next Latch_Init reassigns WRAM_owner.
    //   * FCEU_CheatAddRAM handed the engine a raw pointer to the Rust WRAM.
    //     Freeing it here would leave a dangling pointer in the cheat tables
    //     for as long as the previous game stays loaded.
    // So the context is released by the next init, exactly like legacy.
}

void fceu11::LatchRustStateRestore(int version) {
    (void)version;
    mapper_bridge::apply_resync(g_state, "mapper latch rust", make_env());
}

// ---------------------------------------------------------------------------
// RustLatchCart
// ---------------------------------------------------------------------------

namespace fceu11 {

void RustLatchCart::on_power() noexcept {
    LatchRustPower();
}

std::vector<uint8_t> RustLatchCart::save_mapper_state() const noexcept {
    // The body length is a property of the board: 17 bytes for the latch body
    // (with the live latch byte at offset 8), 16 for mappers 38 and 93, whose
    // legacy carts used `MapperStrategyA`'s default body and whose goldens
    // (`mapper38.bin` / `mapper93.bin`) pin the shorter one. The Rust side
    // knows which is which and returns the length it wrote.
    return mapper_bridge::snapshot_up_to(g_state, "mapper latch rust", 17);
}

}  // namespace fceu11
