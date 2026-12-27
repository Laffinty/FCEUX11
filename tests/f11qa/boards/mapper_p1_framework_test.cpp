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
// mapper_p1_framework_test.cpp — MMC3 framework expansion P1 (ABI rev 4 -> 5)
// capability locks. No MMC3 board is migrated yet, so every new capability is
// driven directly through the C ABI / shared executor.
//
// What it pins (one leg per P1 subphase):
//   * P1-a: op kinds 16..=21 are applied (four mapping ops + IRQ begin/end);
//     handler id 22 installs the engine ANull reader; a 32-op plan applies its
//     last slot and the static_asserts pin capacity; (kinds 9/10 were the D2
//     "stay refused" leftover -- P1-4 wired them; see mapper_op_p1_4_test);
//   * P1-b: process-level cells (mmc3opts / isRevB) are ABI-visible, sized
//     1 / 4, stable across context create/close, and not part of MapperInit's
//     per-context cells; register_cells() writes ex-state chunks in order and
//     follows the live buffer; > MAX_CELLS is a hard error;
//   * P1-c: MapperSpec rev-5 fields compile-time layout is pinned in
//     mapper_rust_bridge.cpp (static_asserts);
//   * P1-d: fceux11_mapper_event accepts kinds 1/2 (empty plans today),
//     refuses unknown kinds, and the HookHolder installs/releases the engine
//     hook slots; IRQ ops drive X.IRQlow;
//   * P1-e: the three-family zero-regression is the ctest suite itself; the
//     shared bridge template is exercised through this test exe's link.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "cpu.h"        // fceu11::cpu_instance()
#include "x6502.h"      // X6502_IRQBegin/End, FCEU_IQEXT
#include "core_api.h"   // fceu11::Initialize
#include "cart.h"
#include "bus.h"        // fceu11::g_bus, SetupCart*Mapping
#include "ines.h"       // VPageR
#include "emufile.h"
#include "ppu.h"        // GameHBIRQHook / PPU_hook
#include "state.h"      // FCEUSS_SaveMS, AddExState, ResetExState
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
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
    }
}

fceu11::mapper_exec::Env make_env() {
    fceu11::mapper_exec::Env env;
    env.tag = "p1 framework lock";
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

void apply(const Plan& plan) {
    g_plan_len = 0;
    g_plan_errors = 0;
    fceu11::mapper_exec::clear_init_failed();
    fceu11::mapper_exec::apply_plan(plan, make_env());
}

MapperSpec nrom_spec() {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 0;
    s.prg_banks_16k = 2;
    s.chr_banks_8k = 1;
    return s;
}

MapperSpec board_spec(uint32_t board) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    return s;
}

uint8_t g_chr0[16384];
uint8_t g_chr1[8192];
uint8_t g_prg[32768];

uint8_t SentinelRead(uint32_t) { return 0x42; }

std::vector<uint8_t> save_state() {
    EMUFILE_MEMORY mem;
    if (!FCEUSS_SaveMS(&mem, 0)) return {};
    const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
    return std::vector<uint8_t>(p, p + mem.size());
}

// Find a 4-char savestate tag <tag><4-byte size><data>; returns the offset of
// the data or SIZE_MAX.
size_t find_chunk(const std::vector<uint8_t>& buf, const char* tag4, uint32_t* size_out = nullptr) {
    for (size_t i = 0; i + 8 <= buf.size(); ++i) {
        if (buf[i] == static_cast<uint8_t>(tag4[0]) &&
            buf[i + 1] == static_cast<uint8_t>(tag4[1]) &&
            buf[i + 2] == static_cast<uint8_t>(tag4[2]) &&
            buf[i + 3] == static_cast<uint8_t>(tag4[3])) {
            const uint32_t size = static_cast<uint32_t>(buf[i + 4]) |
                                  (static_cast<uint32_t>(buf[i + 5]) << 8) |
                                  (static_cast<uint32_t>(buf[i + 6]) << 16) |
                                  (static_cast<uint32_t>(buf[i + 7]) << 24);
            if (size_out) *size_out = size;
            return i + 8;
        }
    }
    return static_cast<size_t>(-1);
}

void DummyHb() {}
void DummyPpu(uint32_t) {}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper P1 framework lock (ABI rev 5) ===\n\n");

    // Compile-time layout locks (also static_assert'ed in the shared bridge).
    static_assert(sizeof(MapperSpec) == 52, "MapperSpec rev 5 size");
    static_assert(sizeof(MapperInit) == 64, "MapperInit rev 5 size");
    static_assert(sizeof(MapperCell) == 24, "MapperCell size");
    static_assert(sizeof(Plan) == 388, "Plan capacity 32 size");

    check(fceux11_mapper_probe() == FCEUX11_MAPPER_ABI_REVISION,
          "probe equals FCEUX11_MAPPER_ABI_REVISION");
    // Rev 6 (full mapper migration, P1-0 ABI freeze): seven new entry points
    // and two new event kinds, no layout change.  Rev 7 (P2-2 vrc6 pilot):
    // additive read-only audio clock entry, no layout change.
    check(FCEUX11_MAPPER_ABI_REVISION == 7u, "ABI revision is 7");
    check(FCEUX11_MAPPER_MAX_PLAN_OPS == 32u, "MAX_PLAN_OPS is 32");
    check(FCEUX11_MAPPER_HANDLER_ANULL == 22u, "handler id 22 is ANull");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- P1-a / P1-d: mapping ops 16..=19 --------------------------------
    std::memset(g_chr0, 0x11, sizeof(g_chr0));
    std::memset(g_chr1, 0x22, sizeof(g_chr1));
    std::memset(g_prg, 0x33, sizeof(g_prg));
    SetupCartCHRMapping(0, g_chr0, sizeof(g_chr0), 0);
    SetupCartCHRMapping(1, g_chr1, sizeof(g_chr1), 0);
    SetupCartPRGMapping(0x10, g_prg, sizeof(g_prg), 1);

    apply(one_op(FCEUX11_MAPPER_OP_SETCHR1R, 1, 0x0400, 2));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 16 (setchr1r) is applied");
    check(VPageR[1] == g_chr1 + (2u << 10) - 0x0400,
          "setchr1r maps the requested chip and bank at the requested 1K page");

    apply(one_op(FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 1));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 17 (setchr2) is applied");
    check(VPageR[4] == g_chr0 + (1u << 11) - 0x1000 &&
              VPageR[5] == VPageR[4],
          "setchr2 maps two 1K pages from the requested 2K bank");

    apply(one_op(FCEUX11_MAPPER_OP_SETCHR4R, 1, 0x0000, 1));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 18 (setchr4r) is applied");
    check(VPageR[0] == g_chr1 + (1u << 12) &&
              VPageR[3] == g_chr1 + (1u << 12),
          "setchr4r maps four 1K pages from the requested chip and 4K bank");

    apply(one_op(FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0x5000, 2));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 19 (setprg4r) is applied");
    check(fceu11::g_bus.page()[0x5000 >> 11] == g_prg + (2u << 12) - 0x5000 &&
              fceu11::g_bus.page()[0x5800 >> 11] == g_prg + (2u << 12) - 0x5000,
          "setprg4r maps a 4K window on PRG chip 0x10");

    // ---- P1-a: handler id 22 = ANull --------------------------------------
    SetReadHandler(0x6000, 0x7FFF, SentinelRead);
    check(GetReadHandler(0x6000) == SentinelRead, "sentinel read handler installed");
    apply(one_op(FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_ANULL,
                 0x6000, 0x7FFF));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "handler id 22 (ANull) is applied, not refused");
    fceu11::cpu_instance().native_layout().DB = 0x5C;
    {
        const readfunc fn = GetReadHandler(0x6000);
        check(fn != nullptr && fn != SentinelRead,
              "ANull replaced the sentinel reader");
        check(fn(0x6000) == 0x5C, "ANull returns the open-bus DB latch");
    }

    // ---- P1-d: IRQ ops 20 / 21 --------------------------------------------
    X6502_IRQEnd(FCEU_IQEXT);
    apply(one_op(FCEUX11_MAPPER_OP_IRQ_BEGIN, static_cast<uint8_t>(FCEU_IQEXT), 0, 0));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 20 (IrqBegin) is applied");
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) != 0,
          "IrqBegin(aux=FCEU_IQEXT) asserts the CPU IRQ line");
    apply(one_op(FCEUX11_MAPPER_OP_IRQ_END, static_cast<uint8_t>(FCEU_IQEXT), 0, 0));
    check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
          "kind 21 (IrqEnd) is applied");
    check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
          "IrqEnd(aux=FCEU_IQEXT) releases the CPU IRQ line");

    // ---- P1-a: the D2 leftover (kinds 9 / 10) is wired by P1-4 -----------
    // The old "keep refusing" ruling was overridden in P1-4, which is why the
    // two refusal legs that used to live here are gone; the applied behaviour
    // of kinds 9 / 10 (and kinds 22 / 23, CheatRam sources) is covered by
    // mapper_op_p1_4_test.  What stays here is the unknown-kind hard error.
    apply(one_op(99, 0, 0, 0));
    check(g_plan_errors == 1 && fceu11::mapper_exec::init_failed(),
          "an unknown op kind is still a hard error");

    // ---- P1-a: 32-op plan applies through its last slot -------------------
    {
        Plan plan = one_op(FCEUX11_MAPPER_OP_IRQ_BEGIN,
                           static_cast<uint8_t>(FCEU_IQEXT), 0, 0);
        // Build a 32-op plan whose last slot is the IRQ begin; the first 31
        // ops are harmless SetPrg8 writes to the same window.
        plan.len = 32;
        for (int i = 0; i < 31; ++i) {
            plan.ops[i].kind = FCEUX11_MAPPER_OP_SETPRG8;
            plan.ops[i].aux = 0;
            plan.ops[i].a = 0xC000;
            plan.ops[i].b = 0;
        }
        plan.ops[31].kind = FCEUX11_MAPPER_OP_IRQ_BEGIN;
        plan.ops[31].aux = static_cast<uint8_t>(FCEU_IQEXT);
        X6502_IRQEnd(FCEU_IQEXT);
        apply(plan);
        check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
              "a 32-op plan is applied entirely");
        check(g_plan_len == 32, "all 32 ops were applied");
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) != 0,
              "slot 31 of a 32-op plan executed");
        X6502_IRQEnd(FCEU_IQEXT);
    }

    // ---- P1-b: process cells via the C ABI --------------------------------
    {
        uint32_t len = 0;
        uint8_t* opts = fceux11_mapper_process_cell(
            FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len);
        check(opts != nullptr && len == 1, "mmc3opts process cell: 1 byte");
        uint32_t len_r = 0;
        uint8_t* rev = fceux11_mapper_process_cell(
            FCEUX11_MAPPER_PROCESS_CELL_ISREVB, &len_r);
        check(rev != nullptr && len_r == 4, "isRevB process cell: 4 bytes");
        check(opts != nullptr && *opts == 0, "mmc3opts starts at 0");
        check(rev != nullptr && *reinterpret_cast<int32_t*>(rev) == 1,
              "isRevB starts at 1 (legacy static int = 1)");

        uint32_t len_bad = 7;
        check(fceux11_mapper_process_cell(99, &len_bad) == nullptr && len_bad == 0,
              "an unknown process-cell id returns null and length 0");
        check(fceux11_mapper_process_cell(FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, nullptr) == opts,
              "a null out_len is tolerated");

        // Mutation through the pointer survives context create/close: the
        // cell is process-global, not context-owned.
        *opts = 0x03;
        *reinterpret_cast<int32_t*>(rev) = 0;
        const MapperSpec s = nrom_spec();
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "context created");
        check(init.cells == nullptr && init.cell_count == 0,
              "the existing families report no per-context cells");
        check(fceux11_mapper_process_cell(FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len) == opts &&
                  len == 1,
              "process-cell address stable across create");
        fceux11_mapper_close(init.ctx);
        check(fceux11_mapper_process_cell(FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len) == opts &&
                  *opts == 0x03,
              "process cell survives close with its value");
        check(fceux11_mapper_process_cell(FCEUX11_MAPPER_PROCESS_CELL_ISREVB, &len_r) == rev &&
                  *reinterpret_cast<int32_t*>(rev) == 0,
              "isRevB survives close with its value");
        *opts = 0;
        *reinterpret_cast<int32_t*>(rev) = 1;
    }

    // ---- P1-d: event ABI ---------------------------------------------------
    {
        const MapperSpec s = nrom_spec();
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "NROM context created for event");
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        plan.len = 4;
        check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 100, 100, &plan) == 0,
              "HBlank event accepted");
        check(plan.len == 0, "HBlank event returns an empty plan for NROM");
        plan.len = 4;
        check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_PPU_CHR_READ, 0x1234, 0, &plan) == 0,
              "PpuChrRead event accepted");
        check(plan.len == 0, "PpuChrRead event returns an empty plan for NROM");
        check(fceux11_mapper_event(init.ctx, 99, 0, 0, &plan) < 0,
              "an unknown event kind is a hard error");
        check(fceux11_mapper_event(nullptr, 1, 0, 0, &plan) < 0,
              "a null context is refused");
        check(fceux11_mapper_event(init.ctx, 1, 0, 0, nullptr) < 0,
              "a null plan is refused");
        fceux11_mapper_close(init.ctx);
    }

    // ---- P1-b: register_cells helper + tag order in the savestate ----------
    {
        uint8_t buf_a[2] = {0x11, 0x22};
        uint8_t buf_b[1] = {0x33};
        MapperCell cells[2];
        std::memset(cells, 0, sizeof(cells));
        cells[0].ptr = buf_a;
        cells[0].len = sizeof(buf_a);
        cells[0].tag = "EXPR";
        cells[1].ptr = buf_b;
        cells[1].len = sizeof(buf_b);
        cells[1].tag = "KTEX";

        MapperInit init;
        std::memset(&init, 0, sizeof(init));

        // Null cells register nothing.
        fceu11::mapper_bridge::register_cells(init);
        {
            const std::vector<uint8_t> state = save_state();
            check(!state.empty(), "the engine writes a savestate");
            check(find_chunk(state, "EXPR") == static_cast<size_t>(-1),
                  "register_cells(null) registers no chunk");
        }

        init.cells = cells;
        init.cell_count = 2;
        fceu11::mapper_bridge::register_cells(init);
        {
            const std::vector<uint8_t> state = save_state();
            uint32_t size_a = 0, size_b = 0;
            const size_t off_a = find_chunk(state, "EXPR", &size_a);
            const size_t off_b = find_chunk(state, "KTEX", &size_b);
            check(off_a != static_cast<size_t>(-1) && size_a == 2,
                  "EXPR cell chunk carries size 2");
            check(off_b != static_cast<size_t>(-1) && size_b == 1,
                  "KTEX cell chunk carries size 1");
            check(off_a < off_b, "cell chunks appear in insertion order");
            check(off_a != static_cast<size_t>(-1) && state[off_a] == 0x11 &&
                      state[off_a + 1] == 0x22,
                  "EXPR chunk points at the live buffer");
            buf_a[0] = 0x99;
            const std::vector<uint8_t> state2 = save_state();
            const size_t off2 = find_chunk(state2, "EXPR");
            check(off2 != static_cast<size_t>(-1) && state2[off2] == 0x99,
                  "the chunk follows the buffer, it is not a copy");
        }

        // Too many cells is a hard error.
        init.cell_count = FCEUX11_MAPPER_MAX_CELLS + 1;
        fceu11::mapper_exec::clear_init_failed();
        fceu11::mapper_bridge::register_cells(init);
        check(fceu11::mapper_exec::init_failed(),
              "a cell_count above MAX_CELLS sets the failure flag");
        fceu11::mapper_exec::clear_init_failed();
    }

    // ---- P1-d: HookHolder lifecycle ----------------------------------------
    {
        void (*prev_hb)(void) = GameHBIRQHook;
        void (*prev_ppu)(uint32_t) = PPU_hook;
        fceu11::mapper_bridge::HookHolder holder;
        holder.install_hb(&DummyHb);
        check(GameHBIRQHook == &DummyHb, "install_hb sets GameHBIRQHook");
        holder.install_ppu(&DummyPpu);
        check(PPU_hook == &DummyPpu, "install_ppu sets PPU_hook");
        holder.release();
        check(GameHBIRQHook == nullptr, "release nulls GameHBIRQHook");
        check(PPU_hook == nullptr, "release nulls PPU_hook");
        holder.release();
        check(GameHBIRQHook == nullptr && PPU_hook == nullptr,
              "release is idempotent");
        GameHBIRQHook = prev_hb;
        PPU_hook = prev_ppu;
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
