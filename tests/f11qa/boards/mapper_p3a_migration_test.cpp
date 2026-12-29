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

void abi_check_f06() {
    std::printf("\n--- direct ABI: origF06 ---\n");
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));

    // 175
    {
        MapperSpec s = make_spec(175, 175);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/175: create rc");
        const ExpectedCell cells[] = {{"REG", 1}, {"MIRR", 1}};
        check_cells(init, cells, 2, "F06/175");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/175: power rc");
        check(plan.len == 8, "F06/175: power plan = 3 windows + 5 Sync");
        check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_F06_M175_READ, 0x8000, 0xFFFF,
                 "F06/175: power install read 169");
        check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1, 0x8000, 0x8000,
                 "F06/175: power install write 170");
        check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2, 0xA000, 0xA000,
                 "F06/175: power install write 171");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F06/175: power chr8(0)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F06/175: power prg16(0x8000, 0)");
        check_op(plan, 7, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/175: power mirror = 1");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x04, 0, &plan) == 0 &&
                  plan.len == 3,
              "F06/175: 0x8000 write delay path = 3 ops");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F06/175: mirror = ((4 & 4) >> 2) ^ 1 = 0");
        check(fceux11_mapper_write(init.ctx, 0xA000, 0x05, 0, &plan) == 0 &&
                  plan.len == 3,
              "F06/175: 0xA000 write delay path = 3 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 5,
                 "F06/175: chr8(reg)");
        check(fceux11_mapper_read(init.ctx, 0xFFFC, 0, &plan) == 0 &&
                  plan.len == 5,
              "F06/175: 0xFFFC read re-syncs = 5 ops");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
                 "F06/175: read prg16(0x8000, 5)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/175: reset plan empty");
        check_snapshot(init.ctx, 175, "F06/175");
        fceux11_mapper_close(init.ctx);
    }

    // 193
    {
        MapperSpec s = make_spec(193, 193);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/193: create rc");
        const ExpectedCell cells[] = {{"CMD", 1}, {"MIRR", 1}, {"BANK", 1}, {"REGS", 8}};
        check_cells(init, cells, 4, "F06/193");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/193: power rc");
        check(plan.len == 11, "F06/193: power plan = 8 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/193: mirror = MIRR ^ 1");
        check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x0000, 0,
                 "F06/193: chr4(0, regs[0] >> 2)");
        check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M193_WRITE, 0x6000, 0x6003,
                 "F06/193: install write 172");
        check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F06/193: install CartBR read");
        check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_CART_BW, 0x8000, 0xFFFF,
                 "F06/193: install CartBW write");
        check(fceux11_mapper_write(init.ctx, 0x6001, 0x40, 0, &plan) == 0 &&
                  plan.len == 8,
              "F06/193: 0x6001 write emits 8 Sync ops");
        check(init.cells && init.cells[3].ptr && init.cells[3].ptr[1] == 0x40,
              "F06/193: REGS[1] latched");
        check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 0x20,
                 "F06/193: chr2(0x1000, regs[1] >> 1)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/193: reset plan empty");
        check_snapshot(init.ctx, 193, "F06/193");
        fceux11_mapper_close(init.ctx);
    }

    // 221 (UNIF N625092)
    {
        MapperSpec s = make_spec(221, 221);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/221: create rc");
        const ExpectedCell cells[] = {{"CMD", 2}, {"BANK", 2}};
        check_cells(init, cells, 2, "F06/221");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/221: power rc");
        check(plan.len == 7, "F06/221: power plan = 4 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/221: power mirror = 1");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F06/221: power prg16(0x8000, 0)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD, 0x8000, 0xBFFF,
                 "F06/221: install write 173");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK, 0xC000, 0xFFFF,
                 "F06/221: install write 174");
        check(fceux11_mapper_write(init.ctx, 0xC005, 0, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/221: 0xC005 bank write");
        check(init.cells && init.cells[1].ptr && init.cells[1].ptr[0] == 5 &&
                  init.cells[1].ptr[1] == 0,
              "F06/221: BANK cell latched 5 (u16 LE)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
                 "F06/221: prg16(0x8000, 5)");
        check(fceux11_mapper_write(init.ctx, 0x8006, 0, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/221: 0x8006 cmd write");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
                 "F06/221: branch prg16(0x8000, 5)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 5,
                 "F06/221: branch prg16(0xC000, 5)");
        check(fceux11_mapper_write(init.ctx, 0x80F8, 0, 0, &plan) == 0 &&
                  plan.len == 2,
              "F06/221: 0x80F8 special write = 2 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F06/221: special prg16(0x8000, ass=0)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/221: reset clears CMD/BANK without Sync");
        check(fceux11_mapper_write(init.ctx, 0x80F8, 0, 0, &plan) == 0 &&
                  plan.len == 2,
              "F06/221: 0x80F8 after reset = 2 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 1,
                 "F06/221: reset bumped ass to 1");
        check_snapshot(init.ctx, 221, "F06/221");
        fceux11_mapper_close(init.ctx);
    }

    // 232
    {
        MapperSpec s = make_spec(232, 232);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/232: create rc");
        const ExpectedCell cells[] = {{"BANK", 1}, {"PREG", 1}};
        check_cells(init, cells, 2, "F06/232");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/232: power rc");
        check(plan.len == 6, "F06/232: power plan = 3 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F06/232: power prg16(0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 3,
                 "F06/232: power prg16(0xC000, 3)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK, 0x8000, 0xBFFF,
                 "F06/232: install write 175");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG, 0xC000, 0xFFFF,
                 "F06/232: install write 176");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x18, 0, &plan) == 0 &&
                  plan.len == 3,
              "F06/232: 0x8000 bank write");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 12,
                 "F06/232: bbank = 12");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 15,
                 "F06/232: prg16(0xC000, 15)");
        check(fceux11_mapper_write(init.ctx, 0xC000, 0x02, 0, &plan) == 0 &&
                  plan.len == 3,
              "F06/232: 0xC000 preg write");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 14,
                 "F06/232: prg16(0x8000, 12 | 2)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/232: reset plan empty");
        check_snapshot(init.ctx, 232, "F06/232");
        fceux11_mapper_close(init.ctx);
    }

    // 234
    {
        MapperSpec s = make_spec(234, 234);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/234: create rc");
        const ExpectedCell cells[] = {{"BANK", 1}, {"PREG", 1}};
        check_cells(init, cells, 2, "F06/234");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/234: power rc");
        check(plan.len == 6, "F06/234: power plan = 3 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 "F06/234: power prg32(0x8000, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/234: power mirror = 1");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK, 0xFF80, 0xFF9F,
                 "F06/234: install read 177");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG, 0xFFE8, 0xFFF7,
                 "F06/234: install read 178");
        check(fceux11_mapper_read(init.ctx, 0xFF80, 0x41, &plan) == 0 &&
                  plan.len == 3,
              "F06/234: 0xFF80 read latches BANK");
        check(init.cells && init.cells[0].ptr && init.cells[0].ptr[0] == 0x41,
              "F06/234: BANK cell latched");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 "F06/234: bank&0x40 prg32(0x8000, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/234: mirror = (0x41 >> 7) ^ 1");
        check(fceux11_mapper_read(init.ctx, 0xFF80, 0x00, &plan) == 0 &&
                  plan.len == 0,
              "F06/234: BANK latch is one-shot while non-zero");
        check(fceux11_mapper_read(init.ctx, 0xFFE8, 0x37, &plan) == 0 &&
                  plan.len == 3,
              "F06/234: 0xFFE8 read latches PREG");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
                 "F06/234: prg32(0x8000, (0x41 & 0xE) | 1)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
                 "F06/234: chr8((preg >> 4) & 7)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 3,
              "F06/234: reset clears BANK/PREG and syncs");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/234: reset mirror = 1");
        check_snapshot(init.ctx, 234, "F06/234");
        fceux11_mapper_close(init.ctx);
    }

    // 601 (UNIF AC08)
    {
        MapperSpec s = make_spec(601, 601);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/601: create rc");
        const ExpectedCell cells[] = {{"REG", 1}, {"MIRR", 1}};
        check_cells(init, cells, 2, "F06/601");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/601: power rc");
        check(plan.len == 7, "F06/601: power plan = 4 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0,
                 "F06/601: power prg8(0x6000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0,
                 "F06/601: power setprg32r(1, 0x8000, 0)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR, 0x4025, 0x4025,
                 "F06/601: install write 179");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE, 0x8000, 0xFFFF,
                 "F06/601: install write 180");
        check(fceux11_mapper_write(init.ctx, 0x4025, 0x08, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/601: 0x4025 write syncs");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F06/601: mirror = ((8 >> 3) & 1) ^ 1 = 0");
        check(fceux11_mapper_write(init.ctx, 0x4025, 0x00, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/601: 0x4025 clear write syncs");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/601: mirror = ((0 >> 3) & 1) ^ 1 = 1");
        check(fceux11_mapper_write(init.ctx, 0x8001, 0x1F, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/601: 0x8001 write syncs");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0x0F,
                 "F06/601: reg = (V >> 1) & 0xF = 0x0F");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0xFF, 0, &plan) == 0 &&
                  plan.len == 4,
              "F06/601: 0x8000 write syncs");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0x0F,
                 "F06/601: reg = V & 0xF = 0x0F");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/601: reset plan empty");
        check_snapshot(init.ctx, 601, "F06/601");
        fceux11_mapper_close(init.ctx);
    }

    // 602 (UNIF 64-in-1 no-repeat)
    {
        MapperSpec s = make_spec(602, 602);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/602: create rc");
        const ExpectedCell cells[] = {{"REGS", 4}};
        check_cells(init, cells, 1, "F06/602");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/602: power rc");
        check(plan.len == 7, "F06/602: power plan = 4 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 7,
                 "F06/602: power prg16(0x8000, 7)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/602: power mirror = MI_V");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO, 0x5000, 0x5003,
                 "F06/602: install write 181");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI, 0x8000, 0xFFFF,
                 "F06/602: install write 182");
        check(fceux11_mapper_write(init.ctx, 0x5000, 0x07, 0, &plan) == 0 &&
                  plan.len == 3,
              "F06/602: 0x5000 write syncs");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
                 "F06/602: prg16(0xC000, 7)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/602: mirror = MI_V");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
                 "F06/602: chr8((0x07 >> 1) & 3)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F06/602: reset plan empty");
        check_snapshot(init.ctx, 602, "F06/602");
        fceux11_mapper_close(init.ctx);
    }

    // 603 (UNIF KS7010)
    {
        MapperSpec s = make_spec(603, 603);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F06/603: create rc");
        const ExpectedCell cells[] = {{"PREG", 4}, {"CREG", 1}, {"MIRR", 1}};
        check_cells(init, cells, 3, "F06/603");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F06/603: power rc");
        check(plan.len == 11, "F06/603: power plan = 7 Sync + 4 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0,
                 "F06/603: power prg8(0x6000, 0)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0x0C,
                 "F06/603: power chr8(0x0C)");
        check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE, 0x4020, 0xFFFF,
                 "F06/603: install write 183");
        check(fceux11_mapper_write(init.ctx, 0x4020, 0x55, 0, &plan) == 0 &&
                  plan.len == 0,
              "F06/603: non-0x4025 write is ignored");
        check(fceux11_mapper_write(init.ctx, 0x4025, 0x00, 0, &plan) == 0 &&
                  plan.len == 7,
              "F06/603: 0x4025 write syncs");
        check_op(plan, 6, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F06/603: mirror = ((0 >> 3) & 1) ^ 1 = 1");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 7,
              "F06/603: reset bumps PREG[0] and syncs");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 1,
                 "F06/603: prg8(0x6000, preg[0])");
        check_snapshot(init.ctx, 603, "F06/603");
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f07() {
    std::printf("\n--- direct ABI: origF07 ---\n");
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));

    // 604 (UNIF KS7013B)
    {
        MapperSpec s = make_spec(604, 604);
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F07/604: create rc");
        const ExpectedCell cells[] = {{"REGS", 1}, {"MIRR", 1}};
        check_cells(init, cells, 2, "F07/604");
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F07/604: power rc");
        check(plan.len == 7, "F07/604: power plan = 4 Sync + 3 windows");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F07/604: power prg16(0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
                 "F07/604: power prg16(0xC000, ~0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F07/604: power mirror = 0");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F07/604: power chr8(0)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE, 0x6000, 0x7FFF,
                 "F07/604: install write 184");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F07/604: install CartBR read");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE, 0x8000, 0xFFFF,
                 "F07/604: install write 185");
        check(fceux11_mapper_write(init.ctx, 0x6000, 0x05, 0, &plan) == 0 &&
                  plan.len == 4,
              "F07/604: 0x6000 write syncs = 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
                 "F07/604: reg = 5 -> prg16(0x8000, 5)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F07/604: mirror stays 0");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x00, 0, &plan) == 0 &&
                  plan.len == 4,
              "F07/604: 0x8000 write syncs = 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
                 "F07/604: reg survives mirror write");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F07/604: mirror = (0 & 1) ^ 1 = 1");
        check(fceux11_mapper_write(init.ctx, 0xFFFF, 0xFF, 0, &plan) == 0 &&
                  plan.len == 4,
              "F07/604: 0xFFFF write syncs");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F07/604: mirror = (0xFF & 1) ^ 1 = 0");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 4,
              "F07/604: reset clears REG only and syncs");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F07/604: reset reg = 0");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F07/604: reset keeps mirror = 0");
        check_snapshot(init.ctx, 604, "F07/604");
        fceux11_mapper_close(init.ctx);
    }
}

}  // namespace

int main() {
    std::printf("=== P3 batch 2 worker A migration gate (origF02 / origF06 / origF07) ===\n");
    abi_check_f02();
    abi_check_f06();
    abi_check_f07();
    std::printf("Passed %d / Failed %d\n", g_pass, g_fail);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
