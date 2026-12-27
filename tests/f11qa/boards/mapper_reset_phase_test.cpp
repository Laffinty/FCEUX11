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
// mapper_reset_phase_test.cpp — addrlatch P1-b: the reset-phase C ABI symbol.
//
// `fceux11_mapper_reset(ctx, plan)` is the D2 framework dimension. This phase
// adds the symbol and the two existing families' empty-plan answers; the
// addrlatch family is its first real consumer (P2+). Because no current board
// calls it yet, this test drives the C++ side of the ABI directly through the
// generated header, exactly as the bridges will.
//
// What it pins:
//   * the symbol is exported and callable from C++ (and the header carries it);
//   * NROM returns 0 and an empty plan, clearing stale contents;
//   * the datalatch family returns 0 and an empty plan without touching the
//     live latch byte;
//   * null arguments are refused with a negative error code.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "rust/fceux11_rust.h"

namespace {

int g_pass = 0;
int g_fail = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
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

MapperSpec latch_spec(uint32_t board) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    return s;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper reset phase ABI lock (addrlatch P1-b) ===\n\n");

    // Rev 6 (full mapper migration, P1-0 ABI freeze) added the tick and the
    // six expansion-audio entry points plus two event kinds; rev 7 (P2-2
    // vrc6 pilot) adds the one additive read-only audio clock entry.  The
    // revision number is the only thing that changes for the already migrated
    // families: no layout moved, so their frozen fingerprints stay valid.
    check(fceux11_mapper_probe() == 7u,
          "probe reports ABI revision 7");

    // ---- NROM -------------------------------------------------------------
    {
        const MapperSpec s = nrom_spec();
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "NROM context created");
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        plan.len = 3;
        const int32_t rc = fceux11_mapper_reset(init.ctx, &plan);
        check(rc == 0, "NROM reset returns 0");
        check(plan.len == 0, "NROM reset clears the plan (empty plan)");
        check(fceux11_mapper_reset(nullptr, &plan) < 0,
              "a null context is refused");
        check(fceux11_mapper_reset(init.ctx, nullptr) < 0,
              "a null plan is refused");
        fceux11_mapper_close(init.ctx);
    }

    // ---- datalatch (board 2 = UNROM) --------------------------------------
    {
        const MapperSpec s = latch_spec(2);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0,
              "datalatch context created");
        check(init.latche_ptr != nullptr && init.latche_len == 1u,
              "datalatch reports a 1-byte latch cell");
        check(init.dipswitch_ptr == nullptr,
              "datalatch has no dipswitch byte");
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x77, 0x00, &plan) == 0,
              "a latch write succeeds");
        check(init.latche_ptr != nullptr && *init.latche_ptr == 0x77,
              "the live latch byte sees the write");
        plan.len = 5;
        const int32_t rc = fceux11_mapper_reset(init.ctx, &plan);
        check(rc == 0, "datalatch reset returns 0");
        check(plan.len == 0, "datalatch reset returns an empty plan");
        check(init.latche_ptr != nullptr && *init.latche_ptr == 0x77,
              "the reset phase leaves the latch byte untouched");
        fceux11_mapper_close(init.ctx);
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
