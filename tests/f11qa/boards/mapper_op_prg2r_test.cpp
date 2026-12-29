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
// mapper_op_prg2r_test.cpp -- P3 batch 2: op kind 27 wired.
//
// The plan table had no chip-selectable 2 KiB PRG mapping.  origF04
// (ks7031 / ks7057 / le05) needs the engine's setprg2r, so this test pins
// the additive op: aux = chip, a = CPU address, b = 2 KiB bank.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"
#include "cart.h"
#include "bus.h"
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
        std::printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        std::printf("      FAIL: %s\n", what);
    }
}

uint8_t g_chip_a[64 * 1024];
uint8_t g_chip_b[32 * 1024];

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "op prg2r lock";
    env.last_plan_len = &g_plan_len;
    env.last_plan_errors = &g_plan_errors;
    return env;
}

PlanOp raw_op(uint8_t kind, uint8_t aux, uint32_t a, uint32_t b) {
    PlanOp op;
    std::memset(&op, 0, sizeof(op));
    op.kind = kind;
    op.aux = aux;
    op.a = a;
    op.b = b;
    return op;
}

void apply_one(PlanOp op, const fceu11::mapper_exec::Env& env) {
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    plan.len = 1;
    plan.ops[0] = op;
    g_plan_errors = 0;
    g_plan_len = 0;
    fceu11::mapper_exec::clear_init_failed();
    fceu11::mapper_exec::apply_plan(plan, env);
}

bool clean() {
    return g_plan_errors == 0 && !fceu11::mapper_exec::init_failed();
}

uint8_t* mapped(uint32_t addr) {
    return fceu11::g_bus.page()[addr >> 11] + addr;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    std::printf("=== mapper op kind 27: setprg2r (P3 batch 2) ===\n\n");

    if (!fceu11::Initialize()) {
        std::printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    for (size_t i = 0; i < sizeof(g_chip_a); ++i) {
        g_chip_a[i] = static_cast<uint8_t>(i & 0xFF);
    }
    for (size_t i = 0; i < sizeof(g_chip_b); ++i) {
        g_chip_b[i] = static_cast<uint8_t>((i + 0x40) & 0xFF);
    }

    ResetCartMapping();
    SetupCartPRGMapping(2, g_chip_a, static_cast<uint32_t>(sizeof(g_chip_a)), 0);
    SetupCartPRGMapping(3, g_chip_b, static_cast<uint32_t>(sizeof(g_chip_b)), 0);

    const fceu11::mapper_exec::Env env = make_env();

    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG2R, 2, 0x8000, 5), env);
    check(clean(), "kind 27 is applied, not refused");
    check(mapped(0x8000) == g_chip_a + 5u * 2048u,
          "kind 27 maps chip 2 bank 5 at $8000");

    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG2R, 2, 0xA000, 3), env);
    check(clean() && mapped(0xA000) == g_chip_a + 3u * 2048u,
          "kind 27 maps a second 2 KiB window on the same chip");

    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG2R, 3, 0xC000, 1), env);
    check(clean() && mapped(0xC000) == g_chip_b + 1u * 2048u,
          "kind 27 honours the chip argument");

    apply_one(raw_op(28, 0, 0x8000, 0), env);
    check(g_plan_errors == 1 && fceu11::mapper_exec::init_failed(),
          "op kind 28 is still an unknown op (hard error)");

    fceu11::Kill();

    std::printf("\n=== Results ===\n");
    std::printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
