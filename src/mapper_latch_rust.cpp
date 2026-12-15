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
 * Foundation, Inc., 675 Mass Ave, Cambridge, MA 02110-1301  USA
 */
// mapper_latch_rust.cpp — the datalatch family (mappers 2 / 3 / 7 / 13) on the
// Rust backend.
//
// Layout of this file:
//   1. live context
//   2. the latch write handler (the only place that reads the bus)
//   3. init / power / close / state-restore thunks
//   4. RustLatchCart
//
// The plan executor moved to src/mapper_rust_exec.cpp in P1: every Rust mapper
// runs through that one now, so the op table has exactly one implementation.
// The two rules it enforces are unchanged:
//   * Rust decides, C++ executes.  Every op in a plan lands on the same Bus
//     entry points the legacy code uses, so the bank-mask math has exactly one
//     implementation.
//   * An unknown op or handler id is a hard error, never a skipped item.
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
// * The **"LATC" tag** is registered last, on every board, and points at the
//   Rust-owned live latch byte.  The savestate loader writes the restored
//   value straight into it, and `LatchRustStateRestore` then re-applies the
//   mapping for that value (legacy `StateRestore` does exactly this).
// * The WRAM contents are NOT initialised by Rust: the Rust side owns the
//   allocation, but the fill pattern belongs to `FCEU_MemoryRand` on this
//   side, exactly like legacy's `FCEU_gmalloc` did it.

#include "mapper_latch_rust.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

// G12: MapperInit is read directly by C++ across the Rust ABI. The Rust layout
// lock (`the_init_struct_layout_is_stable` in ffi.rs) pins the same size,
// alignment and offsets; if either side drifts the build fails here first.
static_assert(sizeof(MapperInit) == 48, "MapperInit layout changed (ABI revision 4)");
static_assert(alignof(MapperInit) == 8, "MapperInit alignment changed");
static_assert(offsetof(MapperInit, wram) == 8, "MapperInit::wram offset changed");
static_assert(offsetof(MapperInit, wram_len) == 16, "MapperInit::wram_len offset changed");
static_assert(offsetof(MapperInit, latche_len) == 20, "MapperInit::latche_len offset changed");
static_assert(offsetof(MapperInit, latche_ptr) == 24, "MapperInit::latche_ptr offset changed");
static_assert(offsetof(MapperInit, dipswitch_ptr) == 32, "MapperInit::dipswitch_ptr offset changed");
static_assert(offsetof(MapperInit, bus_conflict) == 40, "MapperInit::bus_conflict offset changed");
static_assert(offsetof(MapperInit, mapper_number) == 44, "MapperInit::mapper_number offset changed");

namespace {

// ---------------------------------------------------------------------------
// 1. Live context
// ---------------------------------------------------------------------------

// The handler id of the latch write handler.  P1 made the Rust constant reach
// the generated header: src/rust/build.rs appends the mapper constant block by
// hand, because `extract_body` strips the `#define`s cbindgen emits.  A
// mismatched id would leave the latch window unwired and the frozen
// fingerprint would go red, which is still the real guard.
constexpr uint8_t kLatchWriteHandlerId = FCEUX11_MAPPER_HANDLER_LATCH_WRITE;

int  g_last_plan_len = 0;
int  g_last_plan_errors = 0;

// The live Rust context, or null.  Owned here: Rust allocated it, we free it
// — at the NEXT init, mirroring legacy, where the file-scope `WRAM_owner` is
// reassigned (and thus the previous block freed) on every latch load.
MapperCtx* g_ctx = nullptr;
uint8_t*  g_wram = nullptr;
uint32_t  g_wram_len = 0;
uint8_t*  g_latche = nullptr;
bool      g_bus_conflict = false;

// Forward declaration: the executor installs this handler, and the handler
// itself is defined further down.
void RustLatchWrite(uint32 A, uint8 V);

// What the shared executor needs to know about this family.  Built per call
// because `g_wram` changes with every cartridge.
fceu11::mapper_exec::Env make_env() noexcept {
    // The one handler this family adds on top of the engine's id 0 (CartBW).
    static const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
        {kLatchWriteHandlerId, RustLatchWrite},
    };
    fceu11::mapper_exec::Env env;
    env.tag = "mapper latch rust";
    env.wram = g_wram;
    env.writes = kWrites;
    env.n_writes = sizeof(kWrites) / sizeof(kWrites[0]);
    env.last_plan_len = &g_last_plan_len;
    env.last_plan_errors = &g_last_plan_errors;
    return env;
}

// ---------------------------------------------------------------------------
// 2. The latch write handler — the only place that reads the bus
// ---------------------------------------------------------------------------

// The bus byte the CPU would read at `addr` BEFORE the re-mapping.  Legacy
// computes it inside the mapper (`latche = V & CartBR(A)`); Rust never
// touches the bus, so it is read here and handed over.  The masking itself
// happens on the Rust side, so the arithmetic exists once.
//
// The read is skipped entirely when the board has no bus conflict, so the
// non-conflicting path performs exactly the same bus activity as legacy.
void RustLatchWrite(uint32 A, uint8 V) {
    if (!g_ctx) {
        FCEU_PrintError("mapper latch rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    uint8 busval = 0;
    if (g_bus_conflict) {
        busval = CartBR(A);
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_write(g_ctx, A, V, busval, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: write failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

}  // namespace

// ---------------------------------------------------------------------------
// 3. Init / power / close / state-restore thunks
// ---------------------------------------------------------------------------

void fceu11::LatchRustReleaseContext() noexcept {
    if (!g_ctx) return;
    fceux11_mapper_close(g_ctx);
    g_ctx = nullptr;
    g_wram = nullptr;
    g_wram_len = 0;
    g_latche = nullptr;
    g_bus_conflict = false;
}

void fceu11::LatchRustInit(CartInfo* info, uint32_t board) {
    // Release the previous context.  The Rust path owns its own WRAM and the
    // legacy one no longer exists (mapper Rust P3 deleted it), so releasing the
    // context is the whole job — it happens at the next init, which is when
    // legacy reassigned its WRAM owner too.
    LatchRustReleaseContext();

    MapperSpec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.board = board;   // the unified ABI dispatches on this once, in create
    // The latch family derives its own mapper number from `board`; the field
    // exists for NROM's state body and is ignored here.
    spec.mapper_number = static_cast<uint32_t>(info->mapper_number);
    spec.mirror = static_cast<uint32_t>(info->mirror);
    spec.battery = info->battery ? 1 : 0;
    spec.ines2 = info->ines2 ? 1 : 0;
    spec.submapper = static_cast<uint8_t>(info->submapper);
    spec.wram_size_hdr = info->wram_size;
    spec.bat_wram_hdr = info->battery_wram_size;

    if (fceu11::mapper_exec::test_inject_init_failure(board)) {
        FCEU_PrintError("mapper %u: injected init failure (test probe)",
                        static_cast<unsigned>(board));
        fceu11::mapper_exec::set_init_failed();
        return;
    }

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    const int rc = fceux11_mapper_create(&spec, &init);
    if (rc != 0) {
        FCEU_PrintError("mapper %u: rust latch create failed (%d)",
                        static_cast<unsigned>(board), rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    g_ctx = init.ctx;
    g_wram = init.wram;
    g_wram_len = init.wram_len;
    g_latche = init.latche_ptr;
    g_bus_conflict = init.bus_conflict != 0;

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
        FCEU_MemoryRand(g_wram, g_wram_len, true);
        SetupCartPRGMapping(0x10, g_wram, g_wram_len, 1);
    }

    // The init-phase bus effects (NES 2.0 branch only — the non-NES-2 branch
    // has none, which is why its $6000 window keeps whatever the engine's
    // page table holds).
    {
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        if (fceux11_mapper_begin(g_ctx, &plan) != 0) {
            FCEU_PrintError("mapper %u: rust latch begin failed",
                            static_cast<unsigned>(board));
            fceu11::mapper_exec::set_init_failed();
            return;
        }
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }

    if (init.wram_enabled) {
        if (info->ines2) {
            // NES 2.0 branch: the battery decision keys on the PRG-NVRAM
            // size, NOT on the header's battery bit.
            if (info->battery_wram_size) {
                info->addSaveGameBuf(g_wram, g_wram_len);
            }
        } else {
            if (info->battery) {
                info->addSaveGameBuf(g_wram, g_wram_len);
            }
            AddExState(g_wram, g_wram_len, 0, "WRAM");
        }
    }
    // The "LATC" tag is registered last, on every board, and points at the
    // live Rust latch byte.
    AddExState(g_latche, 1, 0, "LATC");

    info->Power = LatchRustPower;
    info->Close = LatchRustClose;
    GameStateRestore = LatchRustStateRestore;
}

void fceu11::LatchRustPower(void) {
    if (!g_ctx) {
        FCEU_PrintError("mapper latch rust: power without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_power(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: power failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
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
    if (!g_ctx) return;
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_resync(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: resync failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

// ---------------------------------------------------------------------------
// 4. RustLatchCart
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
    //
    // An empty body (not a short one) on failure: a short body would compare
    // equal to a truncated golden file and hide a difference.
    std::vector<uint8_t> out;
    if (!g_ctx) return out;
    out.resize(17);   // capacity for the longest body
    const uint32_t n = fceux11_mapper_snapshot(g_ctx, out.data(), 17);
    if (n == 0 || n > out.size()) {
        FCEU_PrintError("mapper latch rust: snapshot failed (%u)",
                        static_cast<unsigned>(n));
        out.clear();
    } else {
        out.resize(n);
    }
    return out;
}

}  // namespace fceu11
