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
//   1. backend switch + live context
//   2. the plan executor — the single place that writes to the bus
//   3. the latch write handler (the only place that reads the bus)
//   4. init / power / close / state-restore thunks
//   5. RustLatchCart
//
// Two rules this file exists to enforce:
//   * Rust decides, C++ executes.  Every op in a plan lands here, through the
//     same Bus entry points the legacy code uses, so the bank-mask math has
//     exactly one implementation.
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

#include <cstdlib>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_latch_*

namespace {

// ---------------------------------------------------------------------------
// 1. Backend switch + live context
// ---------------------------------------------------------------------------

// The handler id of the latch write handler.  It is the literal 1 because the
// Rust constant HANDLER_LATCH_WRITE cannot reach the generated header:
// cbindgen emits Rust `const` items as `#define`, and src/rust/build.rs's
// `extract_body` drops every `#define` while merging the per-crate headers
// into fceux11_rust.h.  The Rust side pins the number with an assertion
// (plan.rs: the_latch_write_handler_id_is_one), and the frozen fingerprint is
// the real guard: a mismatched id would leave the latch window unwired and
// the fingerprint would go red.
constexpr uint8_t kLatchWriteHandlerId = 1;

bool g_init_failed = false;
int  g_last_plan_len = 0;
int  g_last_plan_errors = 0;

// The live Rust context, or null.  Owned here: Rust allocated it, we free it
// — at the NEXT init, mirroring legacy, where the file-scope `WRAM_owner` is
// reassigned (and thus the previous block freed) on every latch load.
LatchCtx* g_ctx = nullptr;
uint8_t*  g_wram = nullptr;
uint32_t  g_wram_len = 0;
uint8_t*  g_latche = nullptr;
bool      g_bus_conflict = false;

// Forward declaration: the executor installs this handler, and the handler
// itself is defined further down.
void RustLatchWrite(uint32 A, uint8 V);

// ---------------------------------------------------------------------------
// 2. The plan executor — the single place that writes to the bus
// ---------------------------------------------------------------------------

// Apply one op.  Returns false on anything it does not recognise.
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
        case 9:  // SETMIRRORW — the latch family never uses it.
            FCEU_PrintError("mapper latch rust: SETMIRRORW is not implemented");
            return false;
        case 10:  // SETNTAMEM — the latch family never uses it.
            FCEU_PrintError("mapper latch rust: SETNTAMEM is not implemented");
            return false;
        case 11:  // INSTALL_READ
            if (op.aux != 0) {
                FCEU_PrintError("mapper latch rust: unknown read handler id %u",
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetReadHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), CartBR);
            return true;
        case 12:  // INSTALL_WRITE
            if (op.aux == 0) {
                SetWriteHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), CartBW);
                return true;
            }
            if (op.aux == kLatchWriteHandlerId) {
                SetWriteHandler(static_cast<int32>(op.a), static_cast<int32>(op.b),
                                RustLatchWrite);
                return true;
            }
            FCEU_PrintError("mapper latch rust: unknown write handler id %u",
                            static_cast<unsigned>(op.aux));
            return false;
        case 13:  // CHEAT_RAM (a = pages, b = addr)
            FCEU_CheatAddRAM(static_cast<int>(op.a), op.b, g_wram);
            return true;
        default:
            FCEU_PrintError("mapper latch rust: unknown plan op kind %u",
                            static_cast<unsigned>(op.kind));
            return false;
    }
}

// Apply a whole plan.  Stops at the first op it cannot apply — continuing
// would leave the bus in a state no mapper asked for.
void apply_plan(const Plan& plan) noexcept {
    g_last_plan_len = 0;
    g_last_plan_errors = 0;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (!apply_op(plan.ops[i])) {
            ++g_last_plan_errors;
            g_init_failed = true;
            return;
        }
        ++g_last_plan_len;
    }
}

// ---------------------------------------------------------------------------
// 3. The latch write handler — the only place that reads the bus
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
        g_init_failed = true;
        return;
    }
    uint8 busval = 0;
    if (g_bus_conflict) {
        busval = CartBR(A);
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_latch_write(g_ctx, A, V, busval, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: write failed");
        g_init_failed = true;
        return;
    }
    apply_plan(plan);
}

}  // namespace

// ---------------------------------------------------------------------------
// 4. Init / power / close / state-restore thunks
// ---------------------------------------------------------------------------

bool fceu11::latch_rust_backend_enabled() noexcept {
    const char* v = std::getenv("FCEUX11_MAPPER_BACKEND");
    if (!v) return false;
    return std::strcmp(v, "rust") == 0 || std::strcmp(v, "1") == 0;
}

void fceu11::LatchRustReleaseContext() noexcept {
    if (!g_ctx) return;
    fceux11_mapper_latch_close(g_ctx);
    g_ctx = nullptr;
    g_wram = nullptr;
    g_wram_len = 0;
    g_latche = nullptr;
    g_bus_conflict = false;
}

void fceu11::LatchRustInit(CartInfo* info, uint32_t board) {
    // Release the previous context and the legacy WRAM.  Legacy frees the
    // previous WRAM on every latch load; the Rust path must do the same or the
    // two backends would leave different amounts of memory behind.
    LatchRustReleaseContext();
    LatchReleaseLegacyWram();

    LatchSpec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.board = board;
    spec.mirror = static_cast<uint32_t>(info->mirror);
    spec.battery = info->battery ? 1 : 0;
    spec.ines2 = info->ines2 ? 1 : 0;
    spec.submapper = static_cast<uint8_t>(info->submapper);
    spec.wram_size_hdr = info->wram_size;
    spec.bat_wram_hdr = info->battery_wram_size;

    LatchInit init;
    std::memset(&init, 0, sizeof(init));
    const int rc = fceux11_mapper_latch_create(&spec, &init);
    if (rc != 0) {
        FCEU_PrintError("mapper %u: rust latch create failed (%d)",
                        static_cast<unsigned>(board), rc);
        g_init_failed = true;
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
        if (fceux11_mapper_latch_begin(g_ctx, &plan) != 0) {
            FCEU_PrintError("mapper %u: rust latch begin failed",
                            static_cast<unsigned>(board));
            g_init_failed = true;
            return;
        }
        apply_plan(plan);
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
        g_init_failed = true;
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_latch_power(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: power failed");
        g_init_failed = true;
        return;
    }
    apply_plan(plan);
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
    if (fceux11_mapper_latch_resync(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper latch rust: resync failed");
        g_init_failed = true;
        return;
    }
    apply_plan(plan);
}

// ---------------------------------------------------------------------------
// 5. RustLatchCart
// ---------------------------------------------------------------------------

namespace fceu11 {

void RustLatchCart::on_power() noexcept {
    LatchRustPower();
}

std::vector<uint8_t> RustLatchCart::save_mapper_state() const noexcept {
    // 17 bytes.  An empty body (not a short one) on failure: a short body
    // would compare equal to a truncated golden file and hide a difference.
    std::vector<uint8_t> out;
    if (!g_ctx) return out;
    out.resize(17);
    const uint32_t n = fceux11_mapper_latch_snapshot(g_ctx, out.data(), 17);
    if (n != 17) {
        FCEU_PrintError("mapper latch rust: snapshot failed (%u)",
                        static_cast<unsigned>(n));
        out.clear();
    }
    return out;
}

}  // namespace fceu11
