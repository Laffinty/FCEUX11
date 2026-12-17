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
// MMC3 framework expansion P1-e: the shared bridge template lives in
// src/mapper_rust_bridge.{h,cpp}. This file keeps the family's own parts: the
// four read handlers, the latch write handler, the engine registration order
// (WRAM -> LATC -> DIPSW) and the cart wrappers.  The duplicate
// `addr_latch_read_handler` switch that mirrored the executor's kReads table
// (and had no callers, P0-verified) was deleted in P1-e.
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
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>
#include <memory>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, cheat.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

// The live Rust context and the fields the engine sees. Owned here: Rust
// allocated it, we free it — at the NEXT init, mirroring legacy, where the
// file-scope `WRAM_owner` was reassigned (and the old block freed) on every
// load.
fceu11::mapper_bridge::BridgeState g_state;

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
    if (g_state.latche) {
        std::memcpy(&v, g_state.latche, sizeof(v));
    }
    return v;
}

// The readers this family adds on top of the engine's own.  Id 0 stays
// CartBR (the executor special-cases it); the open-bus reader is a real
// table entry because id 0 is taken.  This one table is the single source of
// truth: the executor Env and the read-handler identity query below both read
// it (P1-e removed the duplicate switch that used to mirror it).
const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_CART_BROB, CartBROB},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ, AddrLatchReadBmcd1038},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ, AddrLatchReadM59},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ, AddrLatchReadM212},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ, AddrLatchReadUnl43272},
};
const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE, RustAddrLatchWrite},
};

// What the shared executor needs to know about this family.
fceu11::mapper_exec::Env make_env() noexcept {
    return fceu11::mapper_bridge::make_env(
        g_state, "mapper addrlatch rust", kReads,
        sizeof(kReads) / sizeof(kReads[0]), kWrites,
        sizeof(kWrites) / sizeof(kWrites[0]));
}

// ---------------------------------------------------------------------------
// The latch write handler and the custom read handlers
// ---------------------------------------------------------------------------

// Legacy `LatchWrite`: `latche = A; WSync();` — the **address** of the
// write, the value ignored, and no bus read at all.  The bus value handed
// to Rust is therefore zero: this family never reads the bus.
void RustAddrLatchWrite(uint32_t A, uint8_t V) {
    (void)V;
    if (!g_state.ctx) {
        FCEU_PrintError("mapper addrlatch rust: write without a context");
        fceu11::mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    if (fceux11_mapper_write(g_state.ctx, A, V, 0, &plan) != 0) {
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
        return g_state.dipswitch ? *g_state.dipswitch : 0;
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
    // Single source of truth: look the id up in the same kReads table the
    // executor gets (plus engine id 0). No second switch to drift.
    if (id == FCEUX11_MAPPER_HANDLER_CART_BR) {
        return CartBR;
    }
    for (const auto& entry : kReads) {
        if (entry.id == id) {
            return entry.fn;
        }
    }
    return nullptr;
}

// ---------------------------------------------------------------------------
// Init / power / reset / close / state-restore thunks
// ---------------------------------------------------------------------------

void fceu11::AddrLatchRustReleaseContext() noexcept {
    mapper_bridge::release(g_state);
}

void fceu11::AddrLatchRustInit(CartInfo* info, uint32_t board) {
    // Release the previous context: the Rust path owns its own WRAM, and the
    // old block is freed here at the next init — the same timing legacy had
    // when `Latch_Init` reassigned `WRAM_owner`.
    mapper_bridge::release(g_state);

    const MapperSpec spec = mapper_bridge::make_spec(board, info);

    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (!mapper_bridge::create_context(g_state, spec, "mapper addrlatch rust",
                                       &init)) {
        return;
    }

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
        FCEU_MemoryRand(g_state.wram, g_state.wram_len, true);
        SetupCartPRGMapping(0x10, g_state.wram, g_state.wram_len, 1);
        if (info->battery) {
            info->addSaveGameBuf(g_state.wram, g_state.wram_len);
        }
        AddExState(g_state.wram, g_state.wram_len, 0, "WRAM");
    }
    // Generic per-context cells (P1-b); empty for the addrlatch family today.
    mapper_bridge::register_cells(init);
    // The "LATC" tag is two bytes wide here (a 16-bit latch).
    AddExState(g_state.latche, init.latche_len, 0, "LATC");
    // Mapper 60 owns a dipswitch byte; the other boards do not.
    if (g_state.dipswitch) {
        AddExState(g_state.dipswitch, 1, 0, "DIPSW");
    }

    info->Power = AddrLatchRustPower;
    info->Reset = AddrLatchRustReset;
    info->Close = AddrLatchRustClose;
    GameStateRestore = AddrLatchRustStateRestore;
}

void fceu11::AddrLatchRustPower(void) {
    mapper_bridge::apply_power(g_state, "mapper addrlatch rust", make_env());
}

void fceu11::AddrLatchRustReset(void) {
    mapper_bridge::apply_reset(g_state, "mapper addrlatch rust", make_env());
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
    mapper_bridge::apply_resync(g_state, "mapper addrlatch rust", make_env());
}

// ---------------------------------------------------------------------------
// RustAddrLatchCart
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
    return mapper_bridge::snapshot_exact(g_state, "mapper addrlatch rust", 16);
}

}  // namespace fceu11
