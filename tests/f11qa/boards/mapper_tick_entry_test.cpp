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
 * along with this program; if not, write to the Free Software Foundation,
 * Inc., 51 Franklin Street, Fifth Floor, Boston, MA  02110-1301  USA
 */
// mapper_tick_entry_test.cpp -- P1-1: the ABI rev-6 CPU tick entry is wired.
//
// P1-0 froze the signature and made the entry answer "not wired" (-1).
// P1-1 wires the behaviour: the Rust trait decides, the shared C++ bridge
// executes the IRQ assertion (invariant 1).  What this test pins:
//
//   * with a live context the tick entry answers with a RESULT (0 = no IRQ
//     for a board that has no tick logic), not the not-wired sentinel;
//   * a null context is a hard error, never a silent success;
//   * fceu11::mapper_bridge::tick forwards the decision and only asserts the
//     CPU IRQ line when Rust asks for it -- a quiet board leaves the line
//     untouched;
//   * a bridge with no live context is a no-op (nothing to tick).
//
// The IRQ-asserting leg (a board that asks for the IRQ) is exercised at the
// trait level in the mapper crate's unit tests; the first real tick board
// arrives in P3.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "cpu.h"        // fceu11::cpu_instance()
#include "x6502.h"      // X6502_IRQEnd, FCEU_IQEXT
#include "rust/fceux11_rust.h"
#include "mapper_rust_bridge.h"

namespace {

int g_fail = 0;

void check(bool ok, const char* what) {
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        ++g_fail;
    }
}

MapperSpec nrom_spec() {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 0;
    s.prg_banks_16k = 2;
    s.chr_banks_8k = 1;
    return s;
}

}  // namespace

int main() {
    std::printf("=== mapper tick entry (P1-1) ===\n");

    // Make sure the external IRQ line starts deasserted for the comparison.
    X6502_IRQEnd(FCEU_IQEXT);
    const uint32_t irq_before = fceu11::cpu_instance().native_layout().IRQlow;

    const MapperSpec spec = nrom_spec();
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&spec, &init) == 0, "create an NROM context");
    MapperCtx* ctx = init.ctx;
    check(ctx != nullptr, "the context is live");

    // --- the entry is wired: a quiet board requests no IRQ -----------------
    check(fceux11_mapper_tick(ctx, 1) == FCEUX11_MAPPER_TICK_RESULT_NO_IRQ,
          "tick returns NO_IRQ (not the not-wired sentinel) for a quiet board");
    check(fceux11_mapper_tick(ctx, 12345) == FCEUX11_MAPPER_TICK_RESULT_NO_IRQ,
          "tick stays quiet across any cycle count");

    // --- a null context is an error ----------------------------------------
    check(fceux11_mapper_tick(nullptr, 1) < 0, "a null context is rejected");

    // --- the bridge helper forwards and does not touch the IRQ line --------
    fceu11::mapper_bridge::BridgeState state;
    state.ctx = ctx;
    const int rc = fceu11::mapper_bridge::tick(state, 7);
    check(rc == FCEUX11_MAPPER_TICK_RESULT_NO_IRQ, "the bridge forwards the decision");
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ==
              (irq_before & FCEU_IQEXT),
          "the CPU IRQ line is untouched while no board requests it");

    // --- a bridge with no live context is a no-op --------------------------
    fceu11::mapper_bridge::BridgeState empty;
    empty.ctx = nullptr;
    check(fceu11::mapper_bridge::tick(empty, 7) == 0, "no context => nothing to tick");
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ==
              (irq_before & FCEU_IQEXT),
          "the no-context path leaves the IRQ line untouched");

    // --- the IRQ-asserting leg of the bridge helper -------------------------
    // No migrated board asks for an IRQ yet; apply_tick_result is the seam
    // that keeps the asserting leg covered until a real tick board arrives.
    X6502_IRQEnd(FCEU_IQEXT);
    fceu11::mapper_bridge::apply_tick_result(FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL);
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) != 0,
          "apply_tick_result asserts FCEU_IQEXT when Rust asks for it");
    X6502_IRQEnd(FCEU_IQEXT);
    fceu11::mapper_bridge::apply_tick_result(FCEUX11_MAPPER_TICK_RESULT_NO_IRQ);
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
          "apply_tick_result leaves FCEU_IQEXT alone when no IRQ is requested");

    fceux11_mapper_close(ctx);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
