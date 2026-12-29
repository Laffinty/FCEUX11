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
// mapper_p3a_migration_test.cpp -- P3 batch 2 worker A migration gate
// (stable keys origF02 / origF06 / origF07).
//
// The behavioural fingerprint is pinned by mapper_p3a_anchor_test against the
// frozen legacy fixtures (tests/fixtures/golden_origF02_fingerprint.txt,
// golden_origF06_fingerprint.txt, golden_origF07_fingerprint.txt).  This gate
// drives the Rust mapper C ABI directly and pins the backend contract:
// cell table order/lengths, the legacy Power / write / Reset / resync plans
// and the 16-byte StrategyA snapshot body.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>

#include "rust/fceux11_rust.h"

namespace {

int g_pass = 0;
int g_fail = 0;

void check(bool ok, const std::string& what) {
    if (ok) {
        ++g_pass;
        std::printf("      ok: %s\n", what.c_str());
    } else {
        ++g_fail;
        std::printf("      FAIL: %s\n", what.c_str());
    }
}

struct ExpectedCell {
    const char* tag;
    uint32_t len;
};

MapperSpec make_spec(uint32_t board, uint32_t mapper_number,
                     uint8_t submapper = 0, uint32_t chr_kb = 2048) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = mapper_number;
    s.prg_banks_16k = 32;
    s.chr_banks_8k = 16;
    s.submapper = submapper;
    s.chr_kb = chr_kb;
    return s;
}

void check_cells(const MapperInit& init, const ExpectedCell* cells, int n,
                 const std::string& who) {
    check(init.cell_count == static_cast<uint32_t>(n),
          who + ": cell count");
    if (init.cell_count != static_cast<uint32_t>(n) || !init.cells) return;
    for (int i = 0; i < n; ++i) {
        const MapperCell& c = init.cells[i];
        check(c.tag != nullptr && std::strcmp(c.tag, cells[i].tag) == 0,
              who + ": cell tag " + cells[i].tag);
        check(c.len == cells[i].len,
              who + ": cell len " + cells[i].tag);
    }
}

void check_op(const Plan& plan, uint32_t idx, uint8_t kind, uint8_t aux,
              uint32_t a, uint32_t b, const std::string& what) {
    if (idx >= plan.len) {
        check(false, what + " (op index out of range)");
        return;
    }
    const PlanOp& op = plan.ops[idx];
    const bool ok = op.kind == kind && op.aux == aux && op.a == a && op.b == b;
    if (!ok) {
        std::printf("      op[%u] got kind=%u aux=%u a=0x%08x b=0x%08x,"
                    " want kind=%u aux=%u a=0x%08x b=0x%08x\n",
                    static_cast<unsigned>(idx), static_cast<unsigned>(op.kind),
                    static_cast<unsigned>(op.aux), static_cast<unsigned>(op.a),
                    static_cast<unsigned>(op.b), static_cast<unsigned>(kind),
                    static_cast<unsigned>(aux), static_cast<unsigned>(a),
                    static_cast<unsigned>(b));
    }
    check(ok, what);
}

void check_snapshot(MapperCtx* ctx, uint32_t mapper_number,
                    const std::string& who) {
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(ctx, snap, sizeof(snap));
    check(n == 16, who + ": snapshot length is 16");
    if (n != 16) return;
    const uint32_t m = static_cast<uint32_t>(snap[0]) |
                       (static_cast<uint32_t>(snap[1]) << 8) |
                       (static_cast<uint32_t>(snap[2]) << 16) |
                       (static_cast<uint32_t>(snap[3]) << 24);
    check(m == mapper_number, who + ": snapshot mapper_number");
}

void abi_check_f02() {
    std::printf("\n--- direct ABI: origF02 ---\n");
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));

    // 151
    {
        MapperSpec s = make_spec(151, 151);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/151: create rc");
        const ExpectedCell cells[] = {{"REGS", 8}};
        check_cells(init, cells, 1, "F02/151");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F02/151: power rc");
        check(plan.len == 8, "F02/151: power plan = 6 Sync + 2 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
                 "F02/151: power prg8(0x8000, 0)");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F02/151: power install CartBR read");
        check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F02_M151_WRITE, 0x8000, 0xFFFF,
                 "F02/151: power install write 147");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x0C, 0, &plan) == 0,
              "F02/151: write rc");
        check(plan.len == 6, "F02/151: write emits 6 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x0C,
                 "F02/151: write prg8(0x8000, 0x0C)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F02/151: reset plan empty");
        check_snapshot(init.ctx, 151, "F02/151");
        fceux11_mapper_close(init.ctx);
    }

    // 166 / 167
    for (uint32_t board : {166u, 167u}) {
        const std::string who = "F02/" + std::to_string(board);
        MapperSpec s = make_spec(board, board);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, who + ": create rc");
        const ExpectedCell cells[] = {{"DREG", 4}};
        check_cells(init, cells, 1, who);
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        check(plan.len == 5, who + ": power plan = 3 Sync + 2 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 who + ": power prg16(0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000,
                 board == 167 ? 0x20u : 0x07u,
                 who + ": power prg16(0xC000, default)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power install CartBR read");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F02_M166_WRITE, 0x8000, 0xFFFF,
                 who + ": power install write 148");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x10, 0, &plan) == 0 &&
                  plan.len == 3,
              who + ": write emits 3 Sync ops");
        check_snapshot(init.ctx, board, who);
        fceux11_mapper_close(init.ctx);
    }

    // 206
    {
        MapperSpec s = make_spec(206, 206);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/206: create rc");
        const ExpectedCell cells[] = {{"CMD", 1}, {"DREG", 8}};
        check_cells(init, cells, 2, "F02/206");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F02/206: power rc");
        check(plan.len == 12, "F02/206: power plan = 10 Sync + 2 windows");
        check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 1,
                 "F02/206: power prg8(0xA000, 1)");
        check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu,
                 "F02/206: power prg8(0xC000, ~1)");
        check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
                 "F02/206: power prg8(0xE000, ~0)");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x00, 0, &plan) == 0 &&
                  plan.len == 0,
              "F02/206: cmd write emits nothing");
        check(fceux11_mapper_write(init.ctx, 0x8001, 0xFF, 0, &plan) == 0 &&
                  plan.len == 10,
              "F02/206: data write emits 10 Sync ops");
        check(init.cells && init.cells[1].ptr && init.cells[1].ptr[0] == 0x1F,
              "F02/206: cmd 0 masks 0xFF -> 0x3F >> 1 = 0x1F");
        check_snapshot(init.ctx, 206, "F02/206");
        fceux11_mapper_close(init.ctx);
    }

    // 226 / 233
    for (uint32_t board : {226u, 233u}) {
        const std::string who = "F02/" + std::to_string(board);
        MapperSpec s = make_spec(board, board);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, who + ": create rc");
        const ExpectedCell cells[] = {{"RST", 1}, {"LATC", 2}};
        check_cells(init, cells, 2, who);
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        check(plan.len == 5, who + ": power plan = 3 Sync + 2 windows");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F02_M226_WRITE, 0x8000, 0xFFFF,
                 who + ": power install write 150");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power install CartBR read");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x20, 0, &plan) == 0 &&
                  plan.len == 4,
              who + ": write 0x20 emits 4 Sync ops");
        if (board == 233) {
            check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 4,
                  "F02/233: reset plan = 4 Sync ops");
            check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 1,
                  "F02/233: reset toggles RST cell");
        } else {
            check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
                  "F02/226: reset plan empty");
        }
        check_snapshot(init.ctx, board, who);
        fceux11_mapper_close(init.ctx);
    }

    // 230
    {
        MapperSpec s = make_spec(230, 230);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/230: create rc");
        const ExpectedCell cells[] = {{"RST", 1}, {"LATC", 1}};
        check_cells(init, cells, 2, "F02/230");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F02/230: power rc");
        check(plan.len == 5, "F02/230: power plan = 3 Sync + 2 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 4,
                 "F02/230: power prg32(0x8000, 4)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 4,
              "F02/230: reset plan = 4 Sync ops");
        check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 1,
              "F02/230: reset toggles RST cell");
        check_snapshot(init.ctx, 230, "F02/230");
        fceux11_mapper_close(init.ctx);
    }

    // 244
    {
        MapperSpec s = make_spec(244, 244);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/244: create rc");
        const ExpectedCell cells[] = {{"PREG", 1}, {"CREG", 1}};
        check_cells(init, cells, 2, "F02/244");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F02/244: power rc");
        check(plan.len == 4, "F02/244: power plan = 2 Sync + 2 windows");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x2B, 0, &plan) == 0 &&
                  plan.len == 2,
              "F02/244: write emits 2 Sync ops");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 5,
                 "F02/244: V 0x2B selects chr_perm[2][3] = 5");
        check_snapshot(init.ctx, 244, "F02/244");
        fceux11_mapper_close(init.ctx);
    }

    // 354 (submapper 1 -> write window $E000-$FFFF)
    {
        MapperSpec s = make_spec(354, 354, 1, 2048);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/354s1: create rc");
        const ExpectedCell cells[] = {{"ADDR", 2}, {"DATA", 1}};
        check_cells(init, cells, 2, "F02/354s1");
        check(fceux11_mapper_power(init.ctx, &plan) == 0,
              "F02/354s1: power rc");
        check(plan.len == 6, "F02/354s1: power plan = 2 windows + 4 Sync");
        check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F02_M354_WRITE, 0xE000, 0xFFFF,
                 "F02/354s1: write window starts at 0xE000");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE, 0,
                 2048u * 1024u, 1,
                 "F02/354s1: SetupCartCHRMapping op15 size/writable");
        check(fceux11_mapper_write(init.ctx, 0xF001, 0x25, 0, &plan) == 0 &&
                  plan.len == 5,
              "F02/354s1: write emits 5 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0xA5,
                 "F02/354s1: prg16(0x8000, 0xA5)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 4,
              "F02/354s1: reset plan = 4 Sync ops");
        check(init.cells && init.cells[0].ptr &&
                  init.cells[0].ptr[0] == 0 && init.cells[0].ptr[1] == 0,
              "F02/354s1: reset clears ADDR");
        check_snapshot(init.ctx, 354, "F02/354s1");
        fceux11_mapper_close(init.ctx);
    }

    // 600 (BMC 12-in-1)
    {
        MapperSpec s = make_spec(600, 0);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F02/600: create rc");
        const ExpectedCell cells[] = {{"REGS", 2}, {"CTRL", 1}};
        check_cells(init, cells, 2, "F02/600");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F02/600: power rc");
        check(plan.len == 7, "F02/600: power plan = 5 Sync + 2 windows");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F02/600: power prg16(0x8000, 0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
                 "F02/600: power prg16(0xC000, 7)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F02/600: power mirror = 1");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE, 0x8000, 0xFFFF,
                 "F02/600: power install write 154");
        check(fceux11_mapper_write(init.ctx, 0xA000, 0x40, 0, &plan) == 0 &&
                  plan.len == 5,
              "F02/600: 0xA000 write emits 5 Sync ops");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0xFF, 0, &plan) == 0 &&
                  plan.len == 0,
              "F02/600: 0x8000 write is a no-op");
        check_snapshot(init.ctx, 0, "F02/600");
        fceux11_mapper_close(init.ctx);
    }
}

}  // namespace

int main() {
    std::printf("=== P3 batch 2 worker A migration gate (origF02) ===\n");
    abi_check_f02();
    std::printf("Passed %d / Failed %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
