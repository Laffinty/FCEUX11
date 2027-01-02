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
// security_p0_s31_test.cpp -- S-31: the plan executor must know how long a
// memory region is before it hands a pointer to it to the engine.
//
// `resolve_mem` used to return the base pointer alone, so the four
// buffer-taking ops could address past the end of the region they named:
//
//   op 10  SETNTAMEM         setntamem(base + op.a)   -- the PPU reads a
//                                 whole 1 KiB nametable page from there;
//   op 13  CHEAT_RAM         FCEU_CheatAddRAM(pages, addr, base + offset)
//                                 -- `pages` cheat slots of 1 KiB each make
//                                 `pages * 0x400` bytes reachable;
//   op 22  SETUP_PRG_MAPPING SetupCartPRGMapping(chip, base, size, ram)
//   op 23  SETUP_CHR_MAPPING SetupCartCHRMapping(chip, base, size, ram)
//                                 -- the engine maps `size` bytes of the
//                                 region, and `size` could be up to 2 GiB.
//
// The executor now resolves a region to {pointer, length} and refuses any op
// whose access does not fit inside it -- a hard error, never a clamp.
//
// This test pins both halves:
//   * every out-of-range op takes the plan's FAILURE path (the error count
//     goes up, the init-failure flag is set, the engine is never handed the
//     bad pointer) -- not "it happened not to crash";
//   * every in-range op still succeeds, including the exact-fit boundary
//     cases, so the new checks cannot quietly break a legal board.
//
// The regions used here are deliberately small so that an out-of-range op
// is easy to write down:
//
//   source 0        the context WRAM            8192 bytes
//   source 1        state cell 0                 1024 bytes
//   source 2        state cell 1                 4096 bytes
//   source 254      CHR chip 0's current buffer  8192 bytes (installed below)
//   source 255      the PPU's NTARAM              2048 bytes
//
// Nothing here migrates a board: the migrated families are untouched (their
// frozen fingerprints are checked elsewhere).

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill
#include "cart.h"
#include "bus.h"        // fceu11::g_bus
#include "ppu_class.h"  // vnapage / NTARAM / PPUNTARAM
#include "cheat.h"      // FCEU_CheatResetRAM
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

uint8_t g_wram[8192];
uint8_t g_cell0[1024];
uint8_t g_cell1[4096];
uint8_t g_chr0[8192];
MapperCell g_cells[2] = {
    {g_cell0, sizeof(g_cell0), 0, "C0"},
    {g_cell1, sizeof(g_cell1), 0, "C1"},
};

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "p0 s31 lock";
    env.wram = g_wram;
    env.cells = g_cells;
    env.cell_count = 2;
    env.last_plan_len = &g_plan_len;
    env.last_plan_errors = &g_plan_errors;
    return env;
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

// The plan took the failure path: the op was refused, the error counter went
// up and the init-failure flag was raised.
bool refused() {
    return g_plan_errors == 1 && fceu11::mapper_exec::init_failed() &&
           g_plan_len == 0;
}

// The op was applied: no error, no init failure, the plan advanced.
bool clean() {
    return g_plan_errors == 0 && !fceu11::mapper_exec::init_failed() &&
           g_plan_len == 1;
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

// Memory source ids (plan.rs: MEM_WRAM / MEM_CELL_BASE / MEM_CHR0 /
// MEM_NTARAM).
const uint8_t kSrcWram = 0;
const uint8_t kSrcCell0 = 1;
const uint8_t kSrcCell1 = 2;
const uint8_t kSrcChr0 = 254;
const uint8_t kSrcNtaram = 255;

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    std::printf("=== S-31: plan executor memory-region bounds ===\n\n");

    if (!fceu11::Initialize()) {
        std::printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    std::memset(g_wram, 0, sizeof(g_wram));
    std::memset(g_cell0, 0, sizeof(g_cell0));
    std::memset(g_cell1, 0, sizeof(g_cell1));
    std::memset(g_chr0, 0x33, sizeof(g_chr0));

    fceu11::mapper_exec::Env env = make_env();

    // CHR chip 0's buffer: the engine keeps the chip's byte count next to
    // its pointer, so this is what the executor measures source 254 against.
    SetupCartCHRMapping(0, g_chr0, sizeof(g_chr0), 0);
    check(fceu11::g_bus.chr_ptr()[0] == g_chr0 &&
              fceu11::g_bus.chr_size()[0] == sizeof(g_chr0),
          "the CHR chip 0 buffer is the one the test installed");

    // ---- op 10: SETNTAMEM -- a whole 1 KiB page must fit -----------------
    // Cell 0 is 1024 bytes, so offset 0 fits exactly and offset 0x400 does
    // not.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcCell0, 0x000u,
                     1u | (1u << 8)),
              env);
    check(clean() && vnapage[1] == g_cell0,
          "op 10 accepts a nametable page that fits exactly in the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcCell0, 0x400u,
                     2u | (0u << 8)),
              env);
    check(refused(),
          "op 10 refuses a nametable page that runs past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcCell1, 0xC00u,
                     3u | (0u << 8)),
              env);
    check(clean() && vnapage[3] == g_cell1 + 0xC00,
          "op 10 accepts the last in-range page of a cell");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcCell1, 0xC01u,
                     3u | (0u << 8)),
              env);
    check(refused(),
          "op 10 refuses one byte past the last in-range page of a cell");

    // NTARAM is 2 KiB, so offset 0x400 is the last page that fits.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcNtaram, 0x400u,
                     0u | (1u << 8)),
              env);
    check(clean() && vnapage[0] == &NTARAM[0x400],
          "op 10 accepts the last in-range page of NTARAM");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcNtaram, 0x401u,
                     0u | (1u << 8)),
              env);
    check(refused(), "op 10 refuses one byte past the end of NTARAM");

    // CHR chip 0 is 8 KiB here, so offset 0x1C00 is the last in-range page.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcChr0, 0x1C00u,
                     0u | (0u << 8)),
              env);
    check(clean() && vnapage[0] == g_chr0 + 0x1C00,
          "op 10 accepts the last in-range page of CHR chip 0");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, kSrcChr0, 0x1C01u,
                     0u | (0u << 8)),
              env);
    check(refused(),
          "op 10 refuses one byte past the end of CHR chip 0");

    // ---- op 13: CHEAT_RAM -- the whole cheat span must fit ---------------
    // One cheat slot is 1 KiB, so `pages` slots reach `pages * 0x400` bytes.
    FCEU_CheatResetRAM();
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcCell0, 1u, 0x6000u),
              env);
    check(clean(), "op 13 accepts one slot that fits exactly in the cell");
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcCell0, 2u, 0x6000u),
              env);
    check(refused(),
          "op 13 refuses a cheat span that runs past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcCell0,
                     1u | (0x100u << 8), 0x6000u),
              env);
    check(refused(),
          "op 13 refuses a cheat offset that runs past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcCell1,
                     4u | (0u << 8), 0x6000u),
              env);
    check(clean(),
          "op 13 accepts four slots that fit exactly in the cell");
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcCell1,
                     4u | (1u << 8), 0x6000u),
              env);
    check(refused(),
          "op 13 refuses a cheat span one byte past the region");
    // The pre-P1-4 encoding of every Rust board that owns a WRAM: eight
    // 1 KiB slots over the context WRAM at $6000.
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, kSrcWram, 8u, 0x6000u),
              env);
    check(clean(), "op 13 still accepts the boards' eight-slot WRAM form");

    // ---- op 22: SETUP_PRG_MAPPING -- the size must fit -------------------
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10u, kSrcCell0,
                     1024u | 0x80000000u),
              env);
    check(clean() && fceu11::g_bus.prg_ptr()[0x10] == g_cell0 &&
              fceu11::g_bus.prg_size()[0x10] == 1024 &&
              fceu11::g_bus.prg_ram()[0x10] == 1,
          "op 22 accepts a chip size that fits exactly in the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x11u, kSrcCell0,
                     2048u),
              env);
    check(refused(),
          "op 22 refuses a chip size that runs past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x12u, kSrcCell0,
                     0x7FFFFFFFu),
              env);
    check(refused(),
          "op 22 refuses a 2 GiB chip size over a 1 KiB region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x13u, kSrcCell1,
                     4096u),
              env);
    check(clean() && fceu11::g_bus.prg_size()[0x13] == 4096,
          "op 22 accepts a chip size that fits exactly in the second cell");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x14u, kSrcWram,
                     8192u),
              env);
    check(clean() && fceu11::g_bus.prg_ptr()[0x14] == g_wram &&
              fceu11::g_bus.prg_size()[0x14] == 8192,
          "op 22 accepts a chip over the context WRAM");

    // ---- op 23: SETUP_CHR_MAPPING -- the size must fit -------------------
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x15u, kSrcCell0,
                     1024u | 0x80000000u),
              env);
    check(clean() && fceu11::g_bus.chr_ptr()[0x15] == g_cell0 &&
              fceu11::g_bus.chr_size()[0x15] == 1024 &&
              fceu11::g_bus.chr_ram()[0x15] == 1,
          "op 23 accepts a chip size that fits exactly in the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x16u, kSrcCell0,
                     2048u),
              env);
    check(refused(),
          "op 23 refuses a chip size that runs past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x17u, kSrcCell1,
                     4096u),
              env);
    check(clean() && fceu11::g_bus.chr_size()[0x17] == 4096,
          "op 23 accepts a chip size that fits exactly in the second cell");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x18u, kSrcCell1,
                     4097u),
              env);
    check(refused(),
          "op 23 refuses a chip size one byte past the region");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x19u, kSrcWram,
                     8192u),
              env);
    check(clean() && fceu11::g_bus.chr_ptr()[0x19] == g_wram &&
              fceu11::g_bus.chr_size()[0x19] == 8192,
          "op 23 accepts a chip over the context WRAM");

    // ---- the failure path really is the plan's failure path --------------
    // A refused op must not have reached the engine: chip 0x11 was never
    // given a pointer, and the WRAM was never touched.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x11u, kSrcCell0,
                     0x7FFFFFFFu),
              env);
    check(fceu11::g_bus.prg_ptr()[0x11] == nullptr &&
              fceu11::g_bus.prg_size()[0x11] == 0,
          "a refused op 22 leaves the chip unmapped");

    fceu11::Kill();

    std::printf("\n=== Results ===\n");
    std::printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}