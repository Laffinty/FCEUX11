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
// mapper_op_setchrmapping_test.cpp — addrlatch P1-e (D5): the 15th op kind.
//
// `SetChrMappingWritable` re-applies the CHR mapping of one chip with the
// buffer it already has and flips the write-protection flag. Legacy mapper
// 227 calls `SetupCartCHRMapping(0, chr_ptr[0], 0x2000, writable)` on every
// sync, so the chip's current buffer is an *input*, not something the op
// chooses.
//
// What it pins:
//   * kind 15 is applied, not refused (and an unknown kind still is);
//   * the write-protection flag follows the op's `writable` argument;
//   * the chip argument is the chip argument (aux), not a hardcoded 0;
//   * the chip's buffer and size are the ones it already had.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill
#include "cart.h"
#include "bus.h"        // fceu11::g_bus
#include "rust/fceux11_rust.h"
#include "mapper_rust_exec.h"

namespace {

int g_pass = 0;
int g_fail = 0;
int g_plan_len = 0;
int g_plan_errors = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
    }
}

uint8_t g_chr_chip0[8192];
uint8_t g_chr_chip1[4096];

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "setchr mapping writable lock";
    env.last_plan_len = &g_plan_len;
    env.last_plan_errors = &g_plan_errors;
    return env;
}

void apply_chr_mapping_writable(uint8_t aux, uint32_t size, uint32_t writable) {
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    plan.len = 1;
    plan.ops[0].kind = FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE;
    plan.ops[0].aux = aux;
    plan.ops[0].a = size;
    plan.ops[0].b = writable;
    fceu11::mapper_exec::clear_init_failed();
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper op kind 15 (set chr mapping writable) lock (P1-e) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    std::memset(g_chr_chip0, 0x33, sizeof(g_chr_chip0));
    std::memset(g_chr_chip1, 0x44, sizeof(g_chr_chip1));
    SetupCartCHRMapping(0, g_chr_chip0, sizeof(g_chr_chip0), 1);
    SetupCartCHRMapping(1, g_chr_chip1, sizeof(g_chr_chip1), 1);
    check(fceu11::g_bus.chr_ram()[0] == 1 && fceu11::g_bus.chr_ram()[1] == 1,
          "both chips start out writable");

    // ---- the flag follows the op's writable argument ----------------------
    apply_chr_mapping_writable(0, 0x2000, 0);
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 15 is applied, not refused");
    check(fceu11::g_bus.chr_ram()[0] == 0,
          "writable=0 turns the chip's CHR-RAM write protection on");
    check(fceu11::g_bus.chr_ptr()[0] == g_chr_chip0 &&
              fceu11::g_bus.chr_size()[0] == 0x2000,
          "the chip keeps its own buffer and size");

    apply_chr_mapping_writable(0, 0x2000, 1);
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "the second application is still clean");
    check(fceu11::g_bus.chr_ram()[0] == 1,
          "writable=1 makes the chip writable again");

    // ---- the chip argument is the chip argument ---------------------------
    apply_chr_mapping_writable(1, 0x1000, 0);
    check(fceu11::g_bus.chr_ram()[1] == 0,
          "aux selects the chip, not a hardcoded 0");
    check(fceu11::g_bus.chr_ram()[0] == 1,
          "the other chip is untouched");
    check(fceu11::g_bus.chr_ptr()[1] == g_chr_chip1 &&
              fceu11::g_bus.chr_size()[1] == 0x1000,
          "the second chip keeps its own buffer and size");

    // ---- an unknown kind must still be a hard error -----------------------
    {
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        plan.len = 1;
        plan.ops[0].kind = 99;
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_exec::apply_plan(plan, make_env());
    }
    check(g_plan_errors == 1, "an unknown op kind is refused, not skipped");
    check(fceu11::mapper_exec::init_failed(),
          "a refused op sets the shared init-failure flag");
    fceu11::mapper_exec::clear_init_failed();

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
