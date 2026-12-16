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
// mapper_addrlatch_rust.cpp — the addrlatch family (58 / 59 / 60 / 61 / 92)
// on the Rust backend.
//
// Layout of this file:
//   1. live context
//   2. the latch write handler and the two custom read handlers
//   3. init / power / reset / close / state-restore thunks
//   4. RustAddrLatchCart
//
// Parity notes (read before changing anything):
//
// * **The latch word is 16 bits and the write handler stores the ADDRESS.**
//   Legacy `LatchWrite` does `latche = A` — the CPU bus address of the
//   write, not the value — and `latche` is a `uint16`.  Mapper 92 compares
//   it against 0x9000 and mapper 60 reads bit 8, so both the width and the
//   "address, not value" rule are load-bearing.
// * **The "LATC" ex-state is two bytes wide** here; the datalatch family's
//   is one.  The width travels in `MapperInit::latche_len`.
// * **The read window is $6000-$FFFF** (legacy `LatchPower`), and the
//   default reader is `CartBROB` — the open-bus reader, not `CartBR`.
// * **Mapper 60's reset only advances the dipswitch**: no latch reset, no
//   re-sync.  The Rust side implements that; this file just forwards.
// * **The WRAM contents are not Rust's to decide**: `FCEU_MemoryRand` is
//   what legacy's `FCEU_gmalloc` ran, and its pattern depends on
//   `RAMInitOption`.

#include "mapper_addrlatch_rust.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// ---------------------------------------------------------------------------
// 1. Live context
// ---------------------------------------------------------------------------

int  g_last_plan_len = 0;
int  g_last_plan_errors = 0;

// The live Rust context, or null.  Owned here: Rust allocated it, we free
// it — at the NEXT init, mirroring legacy, where the file-scope
// `WRAM_owner` was reassigned (and the old block freed) on every load.
MapperCtx* g_ctx = nullptr;
uint8_t*  g_wram = nullptr;
uint32_t  g_wram_len = 0;
// The shared 16-bit latch word.  Rust owns it; C++ reads it (the read
// handlers) and the savestate loader writes it (the two-byte LATC chunk).
uint8_t*  g_latche = nullptr;
// The shared dipswitch byte (mapper 60 only).
uint8_t*  g_dipswitch = nullptr;

// Forward declarations: the executor installs these handlers, and the
// handlers themselves are defined further down.
void RustAddrLatchWrite(uint32_t A, uint8_t V);
uint8_t AddrLatchReadBmcd1038(uint32_t A);
uint8_t AddrLatchReadM59(uint32_t A);
uint8_t AddrLatchReadM212(uint32_t A);
uint8_t AddrLatchReadUnl43272(uint32_t A);

// The live latch word, read the way the engine's state loader writes it:
// two bytes, host order.
uint16_t latch_word() noexcept {
    uint16_t v = 0;
    if (g_latche) {
        std::memcpy(&v, g_latche, sizeof(v));
    }
    return v;
}

// What the shared executor needs to know about this family.  Built per call
// because `g_wram` changes with every cartridge.
fceu11::mapper_exec::Env make_env() noexcept {
    // The readers this family adds on top of the engine's own.  Id 0 stays
    // CartBR (the executor special-cases it); the open-bus reader is a real
    // table entry because id 0 is taken.
    static const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
        {FCEUX11_MAPPER_HANDLER_CART_BROB, CartBROB},
        {FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ, AddrLatchReadBmcd1038},
        {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ, AddrLatchReadM59},
        {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ, AddrLatchReadM212},
        {FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ, AddrLatchReadUnl43272},
    };
    static const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
        {FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE, RustAddrLatchWrite},
    };
    fceu11::mapper_exec::Env env;
    env.tag = "mapper addrlatch rust";
    env.wram = g_wram;
    env.reads = kReads;
    env.n_reads = sizeof(kReads) / sizeof(kReads[0]);
    env.writes = kWrites;
    env.n_writes = sizeof(kWrites) / sizeof(kWrites[0]);
    env.last_plan_len = &g_last_plan_len;
    env.last_plan_errors = &g_last_plan_errors;
    return env;
}

// ---------------------------------------------------------------------------
// 2. The latch write handler and the custom read handlers
// ---------------------------------------------------------------------------

// Legacy `LatchWrite`: `latche = A; WSync();` — the **address** of the
// write, the value ignored, and no bus read at all.  The bus value handed
// to Rust is therefore zero: this family never reads the bus.
void RustAddrLatchWrite(uint32_t A, uint8_t V) {
    (void)V;
    if (!g_ctx) {
        FCEU_PrintError("mapper addrlatch rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_write(g_ctx, A, V, 0, &plan) != 0) {
        FCEU_PrintError("mapper addrlatch rust: write failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

// Legacy `BMCD1038Read`: the dipswitch when latch bit 8 is set, `CartBR(A)`
// otherwise.
uint8_t AddrLatchReadBmcd1038(uint32_t A) {
    if (latch_word() & 0x100) {
        return g_dipswitch ? *g_dipswitch : 0;
    }
    return CartBR(A);
}

// Legacy `M59Read`: zero when latch bit 8 is set, `CartBR(A)` otherwise.
uint8_t AddrLatchReadM59(uint32_t A) {
    if (latch_word() & 0x100) {
        return 0;
    }
    return CartBR(A);
}

// Legacy `M212Read`: the open-bus read with bit 7 forced high when the
// address matches `(A & 0xE010) == 0x6000`.  Note the mask: it is 0xE010,
// not 0xE000.
uint8_t AddrLatchReadM212(uint32_t A) {
    uint8_t ret = CartBROB(A);
    if ((A & 0xE010) == 0x6000) {
        ret |= 0x80;
    }
    return ret;
}

// Legacy `UNL43272Read`: `CartBR(A & 0xFE)` when latch bit 10 is set,
// `CartBR(A)` otherwise.
uint8_t AddrLatchReadUnl43272(uint32_t A) {
    if (latch_word() & 0x400) {
        return CartBR(A & 0xFE);
    }
    return CartBR(A);
}

}  // namespace

readfunc fceu11::addr_latch_read_handler(uint8_t id) noexcept {
    switch (id) {
    case FCEUX11_MAPPER_HANDLER_CART_BR:
        return CartBR;
    case FCEUX11_MAPPER_HANDLER_CART_BROB:
        return CartBROB;
    case FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ:
        return AddrLatchReadBmcd1038;
    case FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ:
        return AddrLatchReadM59;
    case FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ:
        return AddrLatchReadM212;
    case FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ:
        return AddrLatchReadUnl43272;
    default:
        return nullptr;
    }
}

// ---------------------------------------------------------------------------
// 3. Init / power / reset / close / state-restore thunks
// ---------------------------------------------------------------------------

void fceu11::AddrLatchRustReleaseContext() noexcept {
    if (!g_ctx) return;
    fceux11_mapper_close(g_ctx);
    g_ctx = nullptr;
    g_wram = nullptr;
    g_wram_len = 0;
    g_latche = nullptr;
    g_dipswitch = nullptr;
}

void fceu11::AddrLatchRustInit(CartInfo* info, uint32_t board) {
    // Release the previous context: the Rust path owns its own WRAM, and the
    // old block is freed here at the next init — the same timing legacy had
    // when `Latch_Init` reassigned `WRAM_owner`.
    AddrLatchRustReleaseContext();

    MapperSpec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.board = board;   // the unified ABI dispatches on this once, in create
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
        FCEU_PrintError("mapper %u: rust addrlatch create failed (%d)",
                        static_cast<unsigned>(board), rc);
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    g_ctx = init.ctx;
    g_wram = init.wram;
    g_wram_len = init.wram_len;
    g_latche = init.latche_ptr;
    g_dipswitch = init.dipswitch_ptr;

    // --- engine registration, in legacy's order -------------------------
    //
    // legacy `Latch_Init`: allocate -> SetupCartPRGMapping ->
    //   [addSaveGameBuf] -> AddExState("WRAM") -> AddExState("LATC")
    // legacy `BMCD1038_Init` then adds AddExState("DIPSW").
    //
    // The chunk ORDER is part of the savestate layout, so it is reproduced
    // exactly: WRAM, LATC, DIPSW.
    if (init.wram_enabled) {
        // The fill pattern is this side's business: FCEU_MemoryRand is what
        // legacy's FCEU_gmalloc ran, and it depends on RAMInitOption.
        FCEU_MemoryRand(g_wram, g_wram_len, true);
        SetupCartPRGMapping(0x10, g_wram, g_wram_len, 1);
        if (info->battery) {
            info->addSaveGameBuf(g_wram, g_wram_len);
        }
        AddExState(g_wram, g_wram_len, 0, "WRAM");
    }
    // The "LATC" tag is two bytes wide here (a 16-bit latch).
    AddExState(g_latche, init.latche_len, 0, "LATC");
    // Mapper 60 owns a dipswitch byte; the other boards do not.
    if (g_dipswitch) {
        AddExState(g_dipswitch, 1, 0, "DIPSW");
    }

    info->Power = AddrLatchRustPower;
    info->Reset = AddrLatchRustReset;
    info->Close = AddrLatchRustClose;
    GameStateRestore = AddrLatchRustStateRestore;
}

void fceu11::AddrLatchRustPower(void) {
    if (!g_ctx) {
        FCEU_PrintError("mapper addrlatch rust: power without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_power(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper addrlatch rust: power failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

void fceu11::AddrLatchRustReset(void) {
    if (!g_ctx) {
        FCEU_PrintError("mapper addrlatch rust: reset without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_reset(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper addrlatch rust: reset failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

void fceu11::AddrLatchRustClose(void) {
    // Deliberately a no-op, and this is a parity decision rather than a leak
    // oversight:
    //   * With a cart object installed (always, for these mappers), the
    //     loader overwrites info->Close with CartInfo_CloseForward, so the
    //     legacy LatchClose never runs either — the legacy WRAM survives
    //     until the next load.
    //   * FCEU_CheatAddRAM handed the engine a raw pointer to the Rust WRAM;
    //     freeing it here would leave a dangling pointer in the cheat tables
    //     for as long as the previous game stays loaded.
    // So the context is released by the next init, exactly like legacy.
}

void fceu11::AddrLatchRustStateRestore(int version) {
    (void)version;
    if (!g_ctx) return;
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_resync(g_ctx, &plan) != 0) {
        FCEU_PrintError("mapper addrlatch rust: resync failed");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

// ---------------------------------------------------------------------------
// 4. RustAddrLatchCart
// ---------------------------------------------------------------------------

namespace fceu11 {

void RustAddrLatchCart::on_power() noexcept {
    AddrLatchRustPower();
}

std::vector<uint8_t> RustAddrLatchCart::save_mapper_state() const noexcept {
    // 16 bytes: MapperStrategyA's default body, produced by Rust so the
    // family owns its own state shape.  The A-class goldens
    // (tests/fixtures/golden_mapper/mapper58.bin and its four siblings) pin
    // it byte for byte.
    //
    // An empty body (not a short one) on failure: a short body would compare
    // equal to a truncated golden file and hide a difference.
    std::vector<uint8_t> out;
    if (!g_ctx) return out;
    out.resize(16);
    const uint32_t n = fceux11_mapper_snapshot(g_ctx, out.data(), 16);
    if (n != 16) {
        FCEU_PrintError("mapper addrlatch rust: snapshot failed (%u)",
                        static_cast<unsigned>(n));
        out.clear();
    } else {
        out.resize(n);
    }
    return out;
}

}  // namespace fceu11
