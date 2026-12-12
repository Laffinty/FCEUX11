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
// mapper_op_setchr8r_test.cpp — P3-0 前置 A: the 14th op kind is real.
//
// `SetChr8r` was added so mapper 29 can be migrated in P3, which means **no
// board uses it yet**. A capability nothing exercises is exactly how a broken
// executor case survives to the moment it matters, so this test drives the
// shared executor directly with a hand-built plan and a manually registered
// CHR chip — no ROM, no cartridge.
//
// What it pins:
//   * kind 14 is applied, not refused (an unknown kind must still be refused —
//     that is the executor's hard-error rule, and this checks both);
//   * it maps the bank it was given: $0000-$1FFF follows `b`;
//   * the chip argument is the chip argument (`aux`), not silently 0;
//   * a refused op sets the shared init-failure flag and stops the plan.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize
#include "cart.h"
#include "bus.h"     // SetupCartCHRMapping, VPageR
#include "ines.h"    // VPageR

#include "mapper_rust_exec.h"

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

// Two 8 KiB CHR banks on chip 0, and one on chip 1, so a wrong chip argument
// is observable.
uint8_t g_chr_chip0[16384];
uint8_t g_chr_chip1[8192];

int g_plan_len = 0;
int g_plan_errors = 0;

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "setchr8r lock";
    env.last_plan_len = &g_plan_len;
    env.last_plan_errors = &g_plan_errors;
    return env;
}

Plan one_op(uint8_t kind, uint8_t aux, uint32_t a, uint32_t b) {
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    plan.len = 1;
    plan.ops[0].kind = kind;
    plan.ops[0].aux = aux;
    plan.ops[0].a = a;
    plan.ops[0].b = b;
    return plan;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper op kind 14 (setchr8r) lock (P3-0 前置 A) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    std::memset(g_chr_chip0, 0x11, sizeof(g_chr_chip0));
    std::memset(g_chr_chip1, 0x22, sizeof(g_chr_chip1));
    SetupCartCHRMapping(0, g_chr_chip0, sizeof(g_chr_chip0), 0);
    SetupCartCHRMapping(1, g_chr_chip1, sizeof(g_chr_chip1), 0);

    // Baseline: bank 0 of chip 0.
    {
        const Plan plan = one_op(FCEUX11_MAPPER_OP_SETCHR8R, 0, 0, 0);
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }
    const uint8_t* bank0 = VPageR[0];
    check(bank0 == g_chr_chip0, "setchr8r(0, 0) maps bank 0 of chip 0");
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "the op is applied, not refused");

    // Bank 1 of the same chip must move the window by exactly one 8 KiB bank.
    {
        const Plan plan = one_op(FCEUX11_MAPPER_OP_SETCHR8R, 0, 0, 1);
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }
    check(VPageR[0] == g_chr_chip0 + 8192,
          "setchr8r(0, 1) maps bank 1 of chip 0");
    // `setchr8r` points all eight 1 KiB page slots at the same 8 KiB bank
    // base — the PPU indexes inside it — so the whole $0000-$1FFF window
    // follows the bank, and no slot keeps a stale pointer.
    bool all_follow = true;
    for (int i = 0; i < 8; ++i) {
        if (VPageR[i] != g_chr_chip0 + 8192) all_follow = false;
    }
    check(all_follow, "the whole $0000-$1FFF window follows the bank");
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "a second application is still clean");

    // The chip argument is `aux`: chip 1 has one bank, so bank 0 of chip 1 is
    // a different pointer than bank 0 of chip 0.
    {
        const Plan plan = one_op(FCEUX11_MAPPER_OP_SETCHR8R, 1, 0, 0);
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }
    check(VPageR[0] == g_chr_chip1, "aux selects the chip, not a hardcoded 0");

    // An unknown kind must still be a hard error: refused, counted, and the
    // shared init-failure flag set. This is what makes the case above mean
    // something — without it, "applied" could mean "silently ignored".
    {
        const Plan plan = one_op(99, 0, 0, 0);
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }
    check(g_plan_errors == 1, "an unknown op kind is refused, not skipped");
    check(fceu11::mapper_exec::init_failed(),
          "a refused op sets the shared init-failure flag");
    fceu11::mapper_exec::clear_init_failed();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
