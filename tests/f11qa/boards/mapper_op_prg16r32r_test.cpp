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
// mapper_op_prg16r32r_test.cpp -- P3 batch 1: op kinds 24 / 25 wired.
//
// The plan table had no chip-selectable PRG16 / PRG32 mapping (op 3 / 4
// only address chip 0), while mapper 53 (F05 supervision) and several
// later families call the engine's setprg16r / setprg32r.  This test pins
// the two additive ops:
//
//   * 24 SetPrg16r: aux = chip, a = CPU address, b = bank -> eight 2 KiB
//     pages mapped from the named chip's PRG buffer, bank masked against
//     that chip's size;
//   * 25 SetPrg32r: aux = chip, a = CPU address, b = bank -> sixteen 2 KiB
//     pages mapped from the named chip's PRG buffer;
//   * both go through the engine's setprg16r / setprg32r, so the chip
//     argument must be honoured (chip 0 is deliberately left unmapped in
//     this test: a wrong chip id maps nothing and fails the pointer check).

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill
#include "cart.h"
#include "bus.h"        // fceu11::g_bus, SetupCartPRGMapping, ResetCartMapping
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

uint8_t g_chip_a[64 * 1024];   // chip 2: 4 x 16 KiB banks
uint8_t g_chip_b[32 * 1024];   // chip 3: 1 x 32 KiB bank

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "op prg16r32r lock";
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

// Page[AB] stores `p - A` (setpageptr); the byte address `addr` therefore
// resolves to Page[addr >> 11] + addr.
uint8_t* mapped(uint32_t addr) {
    return fceu11::g_bus.page()[addr >> 11] + addr;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    std::printf("=== mapper op kinds 24/25: setprg16r / setprg32r (P3 batch 1) ===\n\n");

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

    // Chip 0 stays unmapped (size 0): any op that ignores aux and falls
    // back to chip 0 can only map nothing.
    ResetCartMapping();
    SetupCartPRGMapping(2, g_chip_a, static_cast<uint32_t>(sizeof(g_chip_a)), 0);
    SetupCartPRGMapping(3, g_chip_b, static_cast<uint32_t>(sizeof(g_chip_b)), 0);

    const fceu11::mapper_exec::Env env = make_env();

    // ---- op 24: SetPrg16r ------------------------------------------------
    // chip 2, $8000, bank 5 -> 64 KiB chip masks 16 KiB bank to 5 & 3 == 1.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG16R, 2, 0x8000, 5), env);
    check(clean(), "kind 24 is applied, not refused");
    check(mapped(0x8000) == g_chip_a + 1u * 16384u,
          "kind 24 maps chip 2 bank 5 (masked to 1) at $8000");
    bool contig16 = true;
    for (uint32_t p = 0; p < 8; ++p) {
        if (mapped(0x8000 + p * 0x800) != g_chip_a + 1u * 16384u + p * 0x800) {
            contig16 = false;
        }
    }
    check(contig16, "kind 24 covers all eight 2 KiB pages of the $8000 window");

    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG16R, 2, 0xC000, 3), env);
    check(clean() && mapped(0xC000) == g_chip_a + 3u * 16384u,
          "kind 24 maps a second window ($C000) on the same chip");

    // ---- op 25: SetPrg32r ------------------------------------------------
    // chip 3, $8000, bank 0 -> the whole 32 KiB buffer.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG32R, 3, 0x8000, 0), env);
    check(clean(), "kind 25 is applied, not refused");
    check(mapped(0x8000) == g_chip_b,
          "kind 25 maps chip 3 at $8000");
    bool contig32 = true;
    for (uint32_t p = 0; p < 16; ++p) {
        if (mapped(0x8000 + p * 0x800) != g_chip_b + p * 0x800) {
            contig32 = false;
        }
    }
    check(contig32, "kind 25 covers all sixteen 2 KiB pages of the $8000 window");
    // 32 KiB chip masks a 32 KiB bank to 0: bank 5 must still land at 0.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETPRG32R, 3, 0x8000, 5), env);
    check(clean() && mapped(0x8000) == g_chip_b,
          "kind 25 masks the bank against the chip size");

    // A default-initialised plan still rejects an unknown kind: the op table
    // stayed closed, only 24 / 25 / 26 / 27 were added.
    apply_one(raw_op(28, 0, 0x8000, 0), env);
    check(g_plan_errors == 1 && fceu11::mapper_exec::init_failed(),
          "op kind 28 is still an unknown op (hard error)");

    fceu11::Kill();

    std::printf("\n=== Results ===\n");
    std::printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
