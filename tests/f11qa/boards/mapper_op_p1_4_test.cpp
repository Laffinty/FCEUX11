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
// mapper_op_p1_4_test.cpp -- P1-4: kinds 9 / 10 / 13 / 22 / 23 wired.
//
// Until P1-4 the executor refused kinds 9 (SetMirrorW) and 10 (SetNtaMem)
// outright, CheatRam (13) only ever named the context WRAM, and the two
// chip-buffer setup kinds (22 SetupPrgMapping / 23 SetupChrMapping) did not
// exist (G5 / G6 / G7 / G8).  This test pins the P1-4 contract:
//
//   * 9: the four page indices travel one per byte of op.a and reach
//     vnapage[0..3] in argument order;
//   * 10: a memory source + offset + ram flag + page reaches vnapage[page]
//     and flips exactly that PPUNTARAM bit; all four source kinds (WRAM,
//     a state cell, CHR chip 0, NTARAM) resolve; a bad page / ram / source
//     is a hard error, never clamped;
//   * 13: aux selects the buffer (0 = WRAM, 1+k = cell k) and a carries a
//     byte offset in its high 24 bits -- observable through the cheat
//     translation array (FCEU_CheatSetByte writes through it);
//   * 22 / 23: a chip is pointed at WRAM or a cell with the given size and
//     ram flag; an out-of-table cell, an engine buffer or a source wider
//     than a byte is a hard error;
//   * the bridge forwards the context's cell table into the executor Env
//     (a live MMC3 context's cells reach a SetupPrgMapping op).
//
// Nothing here migrates a board: the four already migrated families are
// untouched (their frozen fingerprints are checked elsewhere).

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill
#include "cart.h"
#include "bus.h"        // fceu11::g_bus
#include "ppu_class.h"  // vnapage / NTARAM / PPUNTARAM
#include "cheat.h"      // FCEU_CheatResetRAM / FCEU_CheatSetByte
#include "rust/fceux11_rust.h"
#include "mapper_rust_exec.h"
#include "mapper_rust_bridge.h"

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
// S-31: the executor now measures every buffer-taking op against the
// region's length, so these two cell buffers must be large enough for the
// ops this test asserts (a 4 KiB CHR chip over cell 0 and a 32 KiB PRG chip
// over cell 1).  Their sizes are the minimum that keeps those ops legal.
uint8_t g_cell0[4096];
uint8_t g_cell1[32768];
uint8_t g_chr0[8192];
MapperCell g_cells[2] = {
    {g_cell0, sizeof(g_cell0), 0, "C0"},
    {g_cell1, sizeof(g_cell1), 0, "C1"},
};

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "op p1-4 lock";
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

bool refused() {
    return g_plan_errors == 1 && fceu11::mapper_exec::init_failed();
}

bool clean() {
    return g_plan_errors == 0 && !fceu11::mapper_exec::init_failed();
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

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    std::printf("=== mapper op kinds 9/10/22/23 + CheatRam sources (P1-4) ===\n\n");

    if (!fceu11::Initialize()) {
        std::printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    std::memset(g_wram, 0, sizeof(g_wram));
    std::memset(g_cell0, 0, sizeof(g_cell0));
    std::memset(g_cell1, 0, sizeof(g_cell1));
    std::memset(g_chr0, 0x33, sizeof(g_chr0));
    fceu11::mapper_exec::Env env = make_env();

    // ---- op 9: SetMirrorW --------------------------------------------------
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETMIRRORW, 0,
                     0u | (1u << 8) | (2u << 16) | (3u << 24), 0),
              env);
    check(clean(), "kind 9 is applied, not refused");
    check(vnapage[0] == &NTARAM[0x000] && vnapage[1] == &NTARAM[0x400] &&
              vnapage[2] == &NTARAM[0x800] && vnapage[3] == &NTARAM[0xC00],
          "kind 9 unpacks the four page bytes in argument order");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETMIRRORW, 0,
                     1u | (0u << 8) | (0u << 16) | (1u << 24), 0),
              env);
    check(clean() && vnapage[0] == &NTARAM[0x400] && vnapage[1] == &NTARAM[0x000] &&
              vnapage[2] == &NTARAM[0x000] && vnapage[3] == &NTARAM[0x400],
          "kind 9 honours each byte's own position");

    // ---- op 10: SetNtaMem --------------------------------------------------
    SetupCartCHRMapping(0, g_chr0, sizeof(g_chr0), 0);
    check(fceu11::g_bus.chr_ptr()[0] == g_chr0,
          "the CHR chip 0 buffer is the one the test installed");

    // NTARAM source (255): ram=1, page 1 -> vnapage[1] + PPUNTARAM bit 1 set.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 255 /*MEM_NTARAM*/,
                     0x400, 1u | (1u << 8)),
              env);
    check(clean() && vnapage[1] == &NTARAM[0x400],
          "kind 10 maps the NTARAM source at source + offset");
    check((PPUNTARAM & (1u << 1)) != 0, "ram=1 sets the page's PPUNTARAM bit");

    // CHR chip 0 source (254): offset 0x400, ram=0, page 1 -> same slot,
    // now pointing at the CHR buffer, and the bit is cleared again.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 254 /*MEM_CHR0*/,
                     0x400, 1u | (0u << 8)),
              env);
    check(clean() && vnapage[1] == g_chr0 + 0x400,
          "kind 10 maps CHR chip 0's current buffer at source + offset");
    check((PPUNTARAM & (1u << 1)) == 0, "ram=0 clears the page's PPUNTARAM bit");

    // WRAM source (0): offset 0x10, ram=1, page 0.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 0 /*MEM_WRAM*/,
                     0x10, 0u | (1u << 8)),
              env);
    check(clean() && vnapage[0] == g_wram + 0x10 &&
              (PPUNTARAM & (1u << 0)) != 0,
          "kind 10 maps the WRAM source at offset");

    // State cell source: mem_cell(1) == 2 -> cell 1, offset 0x20, page 3.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 2 /*mem_cell(1)*/,
                     0x20, 3u | (0u << 8)),
              env);
    check(clean() && vnapage[3] == g_cell1 + 0x20 &&
              (PPUNTARAM & (1u << 3)) == 0,
          "kind 10 maps a state cell at source + offset");

    // Error paths: a cell id the table does not cover, an unknown id, a
    // page outside 0..=3, a ram flag other than 0 / 1, and stray upper bits.
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 3, 0, 0), env);
    check(refused(), "kind 10 refuses a cell id the context does not own");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 200, 0, 0), env);
    check(refused(), "kind 10 refuses an unknown memory source");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 255, 0, 4u), env);
    check(refused(), "kind 10 refuses a page outside 0..=3");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 255, 0, 2u << 8), env);
    check(refused(), "kind 10 refuses a ram flag other than 0 / 1");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETNTAMEM, 255, 0, (1u << 16)), env);
    check(refused(), "kind 10 refuses stray upper bits in b");

    // ---- op 13: CheatRam sources + offset ---------------------------------
    FCEU_CheatResetRAM();
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, 0 /*MEM_WRAM*/,
                     8u | (0u << 8), 0x6000),
              env);
    check(clean(), "kind 13 accepts the pre-P1-4 WRAM encoding");
    FCEU_CheatSetByte(0x6005, 0xAB);
    check(g_wram[5] == 0xAB, "kind 13 aux=0 still points at the context WRAM");

    FCEU_CheatResetRAM();
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, 1 /*mem_cell(0)*/,
                     1u | (0x100u << 8), 0x5C00),
              env);
    check(clean(), "kind 13 accepts a state cell source with an offset");
    FCEU_CheatSetByte(0x5C03, 0x5A);
    check(g_cell0[0x100 + 3] == 0x5A && g_cell0[3] == 0,
          "kind 13 maps cheat address A to cell + offset + (A - A0)");
    check(g_wram[3] == 0, "the WRAM buffer is untouched by a cell-sourced CheatRam");

    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, 3 /*cell 2 missing*/,
                     1u, 0x6000),
              env);
    check(refused(), "kind 13 refuses a cell id the context does not own");
    apply_one(raw_op(FCEUX11_MAPPER_OP_CHEAT_RAM, 255 /*MEM_NTARAM*/,
                     1u, 0x6000),
              env);
    check(refused(), "kind 13 refuses an engine-only memory source");

    // ---- op 22: SetupPrgMapping -------------------------------------------
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10 /*chip*/,
                     2 /*mem_cell(1)*/, 32768u | 0x80000000u),
              env);
    check(clean(), "kind 22 is applied, not refused");
    check(fceu11::g_bus.prg_ptr()[0x10] == g_cell1 &&
              fceu11::g_bus.prg_size()[0x10] == 32768 &&
              fceu11::g_bus.prg_ram()[0x10] == 1,
          "kind 22 points the chip at the cell with size and ram=1");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x11 /*chip*/,
                     0 /*MEM_WRAM*/, 8192u),
              env);
    check(clean() && fceu11::g_bus.prg_ptr()[0x11] == g_wram &&
              fceu11::g_bus.prg_size()[0x11] == 8192 &&
              fceu11::g_bus.prg_ram()[0x11] == 0,
          "kind 22 points a chip at the context WRAM (ram=0)");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x12,
                     3 /*cell 2 missing*/, 8192u),
              env);
    check(refused(), "kind 22 refuses a cell id the context does not own");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x12,
                     255 /*MEM_NTARAM*/, 8192u),
              env);
    check(refused(), "kind 22 refuses an engine-only memory source");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x12,
                     0x1234 /*wider than a byte*/, 8192u),
              env);
    check(refused(), "kind 22 refuses a source value wider than a byte");

    // ---- op 23: SetupChrMapping -------------------------------------------
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x14 /*chip*/,
                     1 /*mem_cell(0)*/, 4096u | 0x80000000u),
              env);
    check(clean(), "kind 23 is applied, not refused");
    check(fceu11::g_bus.chr_ptr()[0x14] == g_cell0 &&
              fceu11::g_bus.chr_size()[0x14] == 4096 &&
              fceu11::g_bus.chr_ram()[0x14] == 1,
          "kind 23 points the chip at the cell with size and ram=1");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x15 /*chip*/,
                     0 /*MEM_WRAM*/, 0x2000u),
              env);
    check(clean() && fceu11::g_bus.chr_ptr()[0x15] == g_wram &&
              fceu11::g_bus.chr_size()[0x15] == 0x2000 &&
              fceu11::g_bus.chr_ram()[0x15] == 0,
          "kind 23 points a chip at the context WRAM (ram=0)");
    apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x16,
                     254 /*MEM_CHR0*/, 0x2000u),
              env);
    check(refused(), "kind 23 refuses an engine-only memory source");

    // ---- bridge wiring: MapperInit cells -> BridgeState -> Env ------------
    {
        fceu11::mapper_bridge::BridgeState st;
        MapperSpec spec;
        std::memset(&spec, 0, sizeof(spec));
        spec.board = 4;
        spec.mapper_number = 4;
        spec.prg_banks_16k = 32;
        spec.chr_banks_8k = 32;
        spec.prg_kb = 512;
        spec.chr_kb = 256;
        spec.wram_kb = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        const bool created = fceu11::mapper_bridge::create_context(
            st, spec, "op p1-4 lock", &init);
        check(created && init.cell_count > 0,
              "a live MMC3 context reports a non-empty cell table");
        check(st.cells == init.cells && st.cell_count == init.cell_count,
              "create_context copies the cell table into the BridgeState");
        fceu11::mapper_exec::Env benv = fceu11::mapper_bridge::make_env(
            st, "op p1-4 lock", nullptr, 0, nullptr, 0);
        check(benv.cells == init.cells && benv.cell_count == init.cell_count &&
                  benv.wram == st.wram,
              "make_env forwards the cell table and WRAM to the executor");
        // S-31: the executor measures the op's size against the region's
        // length, so the size here is the live cell 0's own length (the
        // point of this leg is that the bridge forwards the cell table, not
        // any particular size).
        apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10,
                         1 /*mem_cell(0)*/, init.cells[0].len),
                  benv);
        check(clean() && init.cells != nullptr &&
                  fceu11::g_bus.prg_ptr()[0x10] == init.cells[0].ptr,
              "a SetupPrgMapping op resolves cell 0 to the live context's buffer");
        fceu11::mapper_bridge::release(st);
        check(st.cells == nullptr && st.cell_count == 0,
              "release clears the borrowed cell table");
    }

    fceu11::Kill();

    std::printf("\n=== Results ===\n");
    std::printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
