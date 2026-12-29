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
// mapper_p3d_migration_test.cpp -- P3 batch 2 worker D migration gate for
// origF03 (eight UNIF-only boards 617..=624: 80013-B, AX5705, BB, BS-5,
// EH8813A, GS-2004, GS-2013, HP898F) and origF04 (five UNIF-only boards
// 625..=629: KS7016, KS7031, KS7057, LE05, T-262).
//
// Direct Rust mapper C ABI leg: create / cells / power / write / reset /
// resync / snapshot are called directly and the returned plans, cells and
// snapshot body are asserted against the legacy behaviour.  The unchanged
// behavioural fingerprints (captured from legacy before migration) live in
// mapper_p3d_anchor_test.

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
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what.c_str());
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
        printf("      op[%u] got kind=%u aux=%u a=0x%08x b=0x%08x,"
               " want kind=%u aux=%u a=0x%08x b=0x%08x\n",
               static_cast<unsigned>(idx), static_cast<unsigned>(op.kind),
               static_cast<unsigned>(op.aux), static_cast<unsigned>(op.a),
               static_cast<unsigned>(op.b), static_cast<unsigned>(kind),
               static_cast<unsigned>(aux), static_cast<unsigned>(a),
               static_cast<unsigned>(b));
    }
    check(ok, what);
}

MapperInit create_board(uint32_t board, const std::string& who) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = board;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, who + ": create rc");
    check(init.ctx != nullptr, who + ": ctx non-null");
    return init;
}

void check_cells(const MapperInit& init, const char* const* tags,
                 const uint32_t* lens, uint32_t n, const std::string& who) {
    check(init.cell_count == n, who + ": cell count");
    if (init.cell_count != n || !init.cells) return;
    for (uint32_t i = 0; i < n; ++i) {
        check(init.cells[i].tag &&
                  std::strcmp(init.cells[i].tag, tags[i]) == 0,
              who + ": cell tag " + tags[i]);
        check(init.cells[i].len == lens[i],
              who + ": cell len " + tags[i]);
    }
}

uint8_t cell_at(const MapperInit& init, uint32_t cell, uint32_t off) {
    if (!init.cells || cell >= init.cell_count || !init.cells[cell].ptr ||
        off >= init.cells[cell].len) {
        return 0xEE;
    }
    return init.cells[cell].ptr[off];
}

void check_cell_u8(const MapperInit& init, uint32_t cell, uint32_t off,
                   uint8_t want, const std::string& what) {
    const uint8_t got = cell_at(init, cell, off);
    if (got != want) {
        printf("      cell[%u][%u] got 0x%02x, want 0x%02x\n",
               static_cast<unsigned>(cell), static_cast<unsigned>(off),
               static_cast<unsigned>(got), static_cast<unsigned>(want));
    }
    check(got == want, what);
}

void check_snapshot(const MapperInit& init, uint32_t mapper,
                    const std::string& who) {
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(init.ctx, snap, sizeof(snap));
    check(n == 16, who + ": snapshot length is 16");
    if (n != 16) return;
    const uint32_t m = static_cast<uint32_t>(snap[0]) |
                       (static_cast<uint32_t>(snap[1]) << 8) |
                       (static_cast<uint32_t>(snap[2]) << 16) |
                       (static_cast<uint32_t>(snap[3]) << 24);
    check(m == mapper, who + ": snapshot mapper_number");
}

void write_ok(const MapperInit& init, Plan& plan, uint32_t addr, uint8_t val,
              const std::string& what) {
    check(fceux11_mapper_write(init.ctx, addr, val, 0, &plan) == 0,
          what + " write rc");
}

// ---------------------------------------------------------------------------
// 617: 80013-B (BREG/RREG/RMODE)
// ---------------------------------------------------------------------------
void test_80013b() {
    const std::string who = "F03/80013-B";
    printf("\n--- direct ABI: %s (617) ---\n", who.c_str());
    MapperInit init = create_board(617, who);
    if (!init.ctx) return;
    const char* tags[] = {"BREG", "RREG", "RMODE"};
    const uint32_t lens[] = {1, 1, 1};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 1, 0x8000, 0,
             who + ": power setprg16r(1,0x8000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0xC000, 0,
             who + ": power setprg16r(0,0xC000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 155");
    check_cell_u8(init, 0, 0, 0, who + ": BREG = 0 after power");
    check_cell_u8(init, 1, 0, 0, who + ": RREG = 0 after power");
    check_cell_u8(init, 2, 0, 0, who + ": RMODE = 0 after power");

    // $8000 (reg 0): bios_prg = V; mode stays 0 -> setprg16r(1,0x8000,V&3).
    write_ok(init, plan, 0x8000, 0x05, who + ": $8000");
    check(plan.len == 4, who + ": $8000 plan = Sync (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $8000 setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 1, 0x8000, 1,
             who + ": $8000 setprg16r(1,0x8000,5&3)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0xC000, 0,
             who + ": $8000 setprg16r(0,0xC000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $8000 setmirror(1)");
    check_cell_u8(init, 0, 0, 0x05, who + ": BREG = 0x05");

    // $4000 (reg 2): rom_prg = V, rom_mode = 2 -> (bios&0xF)|(rom&0x70).
    write_ok(init, plan, 0x4000, 0x71, who + ": $4000");
    check(plan.len == 4, who + ": $4000 plan = Sync (4 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 0x75,
             who + ": $4000 setprg16r(0,0x8000,0x75)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0xC000, 0x71,
             who + ": $4000 setprg16r(0,0xC000,0x71)");
    check_cell_u8(init, 1, 0, 0x71, who + ": RREG = 0x71");
    check_cell_u8(init, 2, 0, 2, who + ": RMODE = 2");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 4, who + ": reset plan = Sync (4 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 1, 0x8000, 0,
             who + ": reset setprg16r(1,0x8000,0)");
    check_cell_u8(init, 0, 0, 0, who + ": BREG = 0 after reset");
    check_cell_u8(init, 1, 0, 0, who + ": RREG = 0 after reset");
    check_cell_u8(init, 2, 0, 0, who + ": RMODE = 0 after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          who + ": resync plan = Sync (4 ops)");
    check_snapshot(init, 617, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 618: AX5705 (IRQC/IRQA/PRG/CHR/MIRR)
// ---------------------------------------------------------------------------
void test_ax5705() {
    const std::string who = "F03/AX5705";
    printf("\n--- direct ABI: %s (618) ---\n", who.c_str());
    MapperInit init = create_board(618, who);
    if (!init.ctx) return;
    const char* tags[] = {"IRQC", "IRQA", "PRG", "CHR", "MIRR"};
    const uint32_t lens[] = {1, 1, 2, 8, 1};
    check_cells(init, tags, lens, 5, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 15, who + ": power plan has 15 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             who + ": power setprg8(0x8000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0,
             who + ": power setprg8(0xA000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu,
             who + ": power setprg8(0xC000,~1)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
             who + ": power setprg8(0xE000,~0)");
    for (int i = 0; i < 8; ++i) {
        check_op(plan, static_cast<uint32_t>(4 + i),
                 FCEUX11_MAPPER_OP_SETCHR1, 0,
                 static_cast<uint32_t>(i) << 10, 0,
                 who + ": power setchr1 page " + std::to_string(i));
    }
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(mirr ^ 1 = 1)");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE, 0x8000, 0x8000 + 0x7FFF,
             who + ": power install write handler 156");

    // $A009: chr_reg[0] high nibble = swapped V bits.
    write_ok(init, plan, 0xA009, 0x03, who + ": $A009");
    check(plan.len == 13, who + ": $A009 plan = Sync (13 ops)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR1, 0, 0, 0x50,
             who + ": $A009 chr_reg[0] = 0x50");
    check_cell_u8(init, 3, 0, 0x50, who + ": CHR[0] = 0x50");

    // $A008: chr_reg[0] low nibble = V & 0x0F.
    write_ok(init, plan, 0xA008, 0x0A, who + ": $A008");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR1, 0, 0, 0x5A,
             who + ": $A008 chr_reg[0] = 0x5A");
    check_cell_u8(init, 3, 0, 0x5A, who + ": CHR[0] = 0x5A");

    // $8008: mirr = V & 1 -> setmirror(mirr ^ 1).
    write_ok(init, plan, 0x8008, 0x01, who + ": $8008");
    check(plan.len == 13, who + ": $8008 plan = Sync (13 ops)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $8008 setmirror(0)");
    check_cell_u8(init, 4, 0, 1, who + ": MIRR = 1");

    // No-case address still Syncs and leaves cells alone.
    write_ok(init, plan, 0x8004, 0x77, who + ": $8004");
    check(plan.len == 13, who + ": $8004 plan = Sync (13 ops)");
    check_cell_u8(init, 3, 0, 0x5A, who + ": $8004 leaves CHR[0]");

    // No legacy Reset: empty plan, no state change.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty (no legacy Reset)");
    check_cell_u8(init, 3, 0, 0x5A, who + ": reset leaves CHR[0]");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 13,
          who + ": resync plan = Sync (13 ops)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": resync setmirror(0)");
    check_snapshot(init, 618, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 619: BB (REG/CHR)
// ---------------------------------------------------------------------------
void test_bb() {
    const std::string who = "F03/BB";
    printf("\n--- direct ABI: %s (619) ---\n", who.c_str());
    MapperInit init = create_board(619, who);
    if (!init.ctx) return;
    const char* tags[] = {"REG", "CHR"};
    const uint32_t lens[] = {1, 1};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 3,
             who + ": power setprg8(0x6000,~0&3)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFFFFFFFFu,
             who + ": power setprg32(0x8000,~0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power install CartBR $6000-$7FFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR $8000-$FFFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 157");
    check_cell_u8(init, 0, 0, 0xFF, who + ": REG = 0xFF after power");
    check_cell_u8(init, 1, 0, 0, who + ": CHR = 0 after power");

    write_ok(init, plan, 0x8000, 0x05, who + ": $8000");
    check(plan.len == 3, who + ": $8000 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 1,
             who + ": $8000 setprg8(0x6000,5&3)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 1,
             who + ": $8000 setchr8(5&3)");
    check_cell_u8(init, 0, 0, 5, who + ": REG = 5");
    check_cell_u8(init, 1, 0, 5, who + ": CHR = 5");

    write_ok(init, plan, 0x9000, 0x02, who + ": $9000");
    check(plan.len == 3, who + ": $9000 plan = Sync (3 ops)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $9000 setchr8(V&1)");
    check_cell_u8(init, 0, 0, 5, who + ": REG untouched by $9000");
    check_cell_u8(init, 1, 0, 0, who + ": CHR = 0 after $9000");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty (no legacy Reset)");
    check_cell_u8(init, 0, 0, 5, who + ": reset leaves REG");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          who + ": resync plan = Sync (3 ops)");
    check_snapshot(init, 619, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 620: BS-5 (PREG/CREG, dip_switch not saved)
// ---------------------------------------------------------------------------
void test_bs5() {
    const std::string who = "F03/BS-5";
    printf("\n--- direct ABI: %s (620) ---\n", who.c_str());
    MapperInit init = create_board(620, who);
    if (!init.ctx) return;
    const char* tags[] = {"PREG", "CREG"};
    const uint32_t lens[] = {4, 4};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 11, who + ": power plan has 11 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFF,
             who + ": power setprg8(0x8000,0xFF)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFF,
             who + ": power setprg8(0xE000,0xFF)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             who + ": power setchr2(0,0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0,
             who + ": power setchr2(0x1800,0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(MI_V)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 158");

    // $8000 -> reg_chr[0] = A & 0x1F.
    write_ok(init, plan, 0x8000, 0x00, who + ": $8000");
    check(plan.len == 9, who + ": $8000 plan = Sync (9 ops)");
    check_cell_u8(init, 1, 0, 0, who + ": CREG[0] = 0");
    // $A010 with dip 0 (gate 0x10) -> reg_prg[0] = A & 0x0F = 0.
    write_ok(init, plan, 0xA010, 0x00, who + ": $A010");
    check_cell_u8(init, 0, 0, 0, who + ": PREG[0] = 0");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             who + ": $A010 setprg8(0x8000,0)");
    // $A020 with dip 0 (gate 0x10) -> gate bit clear, no PREG write.
    write_ok(init, plan, 0xA020, 0x00, who + ": $A020");
    check_cell_u8(init, 0, 0, 0, who + ": $A020 leaves PREG[0]");

    // Reset advances dip_switch to 1 and rewrites PREG = ~0.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 9, who + ": reset plan = Sync (9 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFF,
             who + ": reset setprg8(0x8000,0xFF)");
    check_cell_u8(init, 0, 0, 0xFF, who + ": PREG[0] = 0xFF after reset");
    // dip 1 -> gate 0x20: $A020 writes PREG[0] = 0; $A010 no longer does.
    write_ok(init, plan, 0xA020, 0x00, who + ": $A020 after reset");
    check_cell_u8(init, 0, 0, 0, who + ": dip 1 gate accepts $A020");
    write_ok(init, plan, 0xA010, 0x00, who + ": $A010 after reset");
    check_cell_u8(init, 0, 0, 0, who + ": dip 1 gate rejects $A010");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 9,
          who + ": resync plan = Sync (9 ops)");
    check_snapshot(init, 620, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 621: EH8813A (ADRL/DATL/HWMO)
// ---------------------------------------------------------------------------
void test_eh8813a() {
    const std::string who = "F03/EH8813A";
    printf("\n--- direct ABI: %s (621) ---\n", who.c_str());
    MapperInit init = create_board(621, who);
    if (!init.ctx) return;
    const char* tags[] = {"ADRL", "DATL", "HWMO"};
    const uint32_t lens[] = {2, 1, 1};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 5, who + ": power plan has 5 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": power setprg32(0x8000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(MI_V)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ, 0x8000, 0x8000 + 0x7FFF,
             who + ": power install read handler 160");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 159");

    // $8000: latch = A & 0x1FF = 0; datalatch = V & 0xF.
    write_ok(init, plan, 0x8000, 0x05, who + ": $8000");
    check(plan.len == 3, who + ": $8000 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 5,
             who + ": $8000 setchr8(5)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": $8000 setprg32(0x8000,0)");
    check_cell_u8(init, 1, 0, 5, who + ": DATL = 5");

    // $9F80: latch = 0x180 (bit7 set -> 16K mode, bit8 set -> locks writes).
    write_ok(init, plan, 0x9F80, 0x0A, who + ": $9F80");
    check(plan.len == 4, who + ": $9F80 plan = Sync (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 10,
             who + ": $9F80 setchr8(10)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             who + ": $9F80 setprg16(0x8000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0,
             who + ": $9F80 setprg16(0xC000,0)");
    check_cell_u8(init, 0, 0, 0x80, who + ": ADRL low = 0x80");
    check_cell_u8(init, 0, 1, 0x01, who + ": ADRL high = 0x01");
    check_cell_u8(init, 1, 0, 10, who + ": DATL = 10");

    // Locked (latch bit8 set): writes change neither latch nor datalatch.
    write_ok(init, plan, 0x8001, 0xFF, who + ": $8001 locked");
    check_cell_u8(init, 0, 0, 0x80, who + ": locked keeps ADRL low");
    check_cell_u8(init, 0, 1, 0x01, who + ": locked keeps ADRL high");
    check_cell_u8(init, 1, 0, 10, who + ": locked keeps DATL");

    // Reset: latch = 0, datalatch = 0, hw_mode = (hw_mode + 1) & 0xF.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 3, who + ": reset plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": reset setchr8(0)");
    check_cell_u8(init, 0, 0, 0, who + ": ADRL low = 0 after reset");
    check_cell_u8(init, 0, 1, 0, who + ": ADRL high = 0 after reset");
    check_cell_u8(init, 1, 0, 0, who + ": DATL = 0 after reset");
    check_cell_u8(init, 2, 0, 1, who + ": HWMO = 1 after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          who + ": resync plan = Sync (3 ops)");
    check_snapshot(init, 621, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 622: GS-2004 (REGS/MIRR; Reset writes reg but does not Sync)
// ---------------------------------------------------------------------------
void test_gs2004() {
    const std::string who = "F03/GS-2004";
    printf("\n--- direct ABI: %s (622) ---\n", who.c_str());
    MapperInit init = create_board(622, who);
    if (!init.ctx) return;
    const char* tags[] = {"REGS", "MIRR"};
    const uint32_t lens[] = {1, 1};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 1, 0x6000, 0,
             who + ": power setprg8r(1,0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFF,
             who + ": power setprg32(0x8000,~0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power install CartBR $6000-$7FFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR $8000-$FFFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 161");
    check_cell_u8(init, 0, 0, 0xFF, who + ": REGS = 0xFF after power");

    write_ok(init, plan, 0x8000, 0x12, who + ": $8000");
    check(plan.len == 3, who + ": $8000 plan = Sync (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             who + ": $8000 setprg32(0x8000,0x12)");
    check_cell_u8(init, 0, 0, 0x12, who + ": REGS = 0x12");

    // Reset writes reg = ~0 and deliberately does not Sync.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty (no Sync in legacy Reset)");
    check_cell_u8(init, 0, 0, 0xFF, who + ": REGS = 0xFF after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          who + ": resync plan = Sync (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFF,
             who + ": resync setprg32(0x8000,0xFF)");
    check_snapshot(init, 622, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 623: GS-2013 (REGS/MIRR; Reset writes reg but does not Sync)
// ---------------------------------------------------------------------------
void test_gs2013() {
    const std::string who = "F03/GS-2013";
    printf("\n--- direct ABI: %s (623) ---\n", who.c_str());
    MapperInit init = create_board(623, who);
    if (!init.ctx) return;
    const char* tags[] = {"REGS", "MIRR"};
    const uint32_t lens[] = {1, 1};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 0, 0x6000, 0xFFFFFFFFu,
             who + ": power setprg8r(0,0x6000,~0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0xFF,
             who + ": power setprg32r(1,0x8000,~0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE, 0x8000, 0x8000 + 0x7FFF,
             who + ": power install write handler 162");
    check_cell_u8(init, 0, 0, 0xFF, who + ": REGS = 0xFF after power");

    write_ok(init, plan, 0x8000, 0x07, who + ": $8000");
    check(plan.len == 3, who + ": $8000 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 0, 0x6000, 0xFFFFFFFFu,
             who + ": $8000 setprg8r(0,0x6000,~0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32R, 0, 0x8000, 0x07,
             who + ": $8000 setprg32r(0,0x8000,0x07)");
    check_cell_u8(init, 0, 0, 0x07, who + ": REGS = 0x07");

    write_ok(init, plan, 0x8000, 0x0F, who + ": $8000 = 0x0F");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0x0F,
             who + ": bit3 selects PRG chip 1");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty (no Sync in legacy Reset)");
    check_cell_u8(init, 0, 0, 0xFF, who + ": REGS = 0xFF after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          who + ": resync plan = Sync (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0xFF,
             who + ": resync setprg32r(1,0x8000,0xFF)");
    check_snapshot(init, 623, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 624: HP898F (REGS[2])
// ---------------------------------------------------------------------------
void test_hp898f() {
    const std::string who = "F03/HP898F";
    printf("\n--- direct ABI: %s (624) ---\n", who.c_str());
    MapperInit init = create_board(624, who);
    if (!init.ctx) return;
    const char* tags[] = {"REGS"};
    const uint32_t lens[] = {2};
    check_cells(init, tags, lens, 1, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             who + ": power setprg16(0x8000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0,
             who + ": power setprg16(0xC000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": power setmirror(0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0x8000 + 0x7FFF,
             who + ": power install CartBR read");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE, 0x6000, 0xFFFF,
             who + ": power install write handler 163 ($6000-$FFFF)");

    // $6000 (idx 0): chr = (0xB0 >> 4) & 7 = 3; mask = 0.
    write_ok(init, plan, 0x6000, 0xB0, who + ": $6000");
    check(plan.len == 4, who + ": $6000 plan = Sync (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
             who + ": $6000 setchr8(3)");
    check_cell_u8(init, 0, 0, 0xB0, who + ": REGS[0] = 0xB0");

    // $6004 (idx 1): prg = (0xD0 >> 3) & 7 = 2; dec = (0xD0 >> 4) & 4 = 4.
    write_ok(init, plan, 0x6004, 0xD0, who + ": $6004");
    check(plan.len == 4, who + ": $6004 plan = Sync (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
             who + ": $6004 setchr8(3)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 2,
             who + ": $6004 setprg16(0x8000, prg & ~dec)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 6,
             who + ": $6004 setprg16(0xC000, prg | dec)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $6004 setmirror(1)");
    check_cell_u8(init, 0, 1, 0xD0, who + ": REGS[1] = 0xD0");

    // Gate: (A & 0x6000) != 0x6000 -> no write, no Sync.
    write_ok(init, plan, 0x4000, 0xAA, who + ": $4000");
    check(plan.len == 0, who + ": $4000 outside the gate is an empty plan");
    check_cell_u8(init, 0, 0, 0xB0, who + ": $4000 leaves REGS[0]");
    check_cell_u8(init, 0, 1, 0xD0, who + ": $4000 leaves REGS[1]");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 4, who + ": reset plan = Sync (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": reset setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": reset setmirror(0)");
    check_cell_u8(init, 0, 0, 0, who + ": REGS[0] = 0 after reset");
    check_cell_u8(init, 0, 1, 0, who + ": REGS[1] = 0 after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          who + ": resync plan = Sync (4 ops)");
    check_snapshot(init, 624, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 625: KS7016 (PREG)
// ---------------------------------------------------------------------------
void test_ks7016() {
    const std::string who = "F04/KS7016";
    printf("\n--- direct ABI: %s (625) ---\n", who.c_str());
    MapperInit init = create_board(625, who);
    if (!init.ctx) return;
    const char* tags[] = {"PREG"};
    const uint32_t lens[] = {1};
    check_cells(init, tags, lens, 1, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 8, who + ": power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 8,
             who + ": power setprg8(0x6000, 8)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xC,
             who + ": power setprg8(0x8000, 0xC)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xD,
             who + ": power setprg8(0xA000, 0xD)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xE,
             who + ": power setprg8(0xC000, 0xE)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xF,
             who + ": power setprg8(0xE000, 0xF)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 164");
    check_cell_u8(init, 0, 0, 8, who + ": PREG = 8 after power");

    // $D973: A & 0xD943 == 0xD943, mask (A & 0x30) == 0x30 -> preg = 8|3.
    write_ok(init, plan, 0xD973, 0x00, who + ": $D973");
    check(plan.len == 6, who + ": $D973 plan = Sync (6 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0x0B,
             who + ": $D973 setprg8(0x6000, 0x0B)");
    check_cell_u8(init, 0, 0, 0x0B, who + ": PREG = 0x0B");

    // $D947: mask 0 -> preg = (A >> 2) & 0xF = 1.
    write_ok(init, plan, 0xD947, 0x00, who + ": $D947");
    check(plan.len == 6, who + ": $D947 plan = Sync (6 ops)");
    check_cell_u8(init, 0, 0, 1, who + ": PREG = 1");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 1,
             who + ": $D947 setprg8(0x6000, 1)");

    // $D903: mask 0 -> preg = 8|3.
    write_ok(init, plan, 0xD903, 0x00, who + ": $D903");
    check(plan.len == 6, who + ": $D903 plan = Sync (6 ops)");
    check_cell_u8(init, 0, 0, 0x0B, who + ": PREG = 0x0B");

    // $D933: & 0xD943 == 0xD903, mask 0x30 -> preg = 8 | ((A>>2)&3) = 8.
    write_ok(init, plan, 0xD933, 0x00, who + ": $D933");
    check_cell_u8(init, 0, 0, 8, who + ": PREG = 8");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 8,
             who + ": $D933 setprg8(0x6000, 8)");

    // Unmatched address: empty plan, no state change.
    write_ok(init, plan, 0x8000, 0x55, who + ": $8000");
    check(plan.len == 0, who + ": $8000 is an empty plan");
    check_cell_u8(init, 0, 0, 8, who + ": PREG unchanged by $8000");

    // Legacy installs no Reset: empty plan, no state change.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset plan is empty (no legacy Reset)");
    check_cell_u8(init, 0, 0, 8, who + ": PREG unchanged by reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 6,
          who + ": resync plan = Sync (6 ops)");
    check_snapshot(init, 625, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 626: KS7031 (REGS[4])
// ---------------------------------------------------------------------------
void test_ks7031() {
    const std::string who = "F04/KS7031";
    printf("\n--- direct ABI: %s (626) ---\n", who.c_str());
    MapperInit init = create_board(626, who);
    if (!init.ctx) return;
    const char* tags[] = {"REGS"};
    const uint32_t lens[] = {4};
    check_cells(init, tags, lens, 1, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 23, who + ": power plan has 23 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x6000, 0,
             who + ": power setprg2r(0x6000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x7800, 0,
             who + ": power setprg2r(0x7800, 0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x8000, 15,
             who + ": power setprg2r(0x8000, 15)");
    check_op(plan, 19, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0xF800, 0,
             who + ": power setprg2r(0xF800, 0)");
    check_op(plan, 20, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 21, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 22, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 165");

    // $8000 -> index 0.
    write_ok(init, plan, 0x8000, 0x07, who + ": $8000");
    check(plan.len == 21, who + ": $8000 plan = Sync (21 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x6000, 7,
             who + ": $8000 setprg2r(0x6000, 7)");
    check_cell_u8(init, 0, 0, 7, who + ": REGS[0] = 7");
    // $9000 -> index 2.
    write_ok(init, plan, 0x9000, 0x09, who + ": $9000");
    check_cell_u8(init, 0, 2, 9, who + ": REGS[2] = 9");
    // $F800 -> index 3.
    write_ok(init, plan, 0xF800, 0x0B, who + ": $F800");
    check_cell_u8(init, 0, 3, 0x0B, who + ": REGS[3] = 0x0B");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x7800, 0x0B,
             who + ": $F800 setprg2r(0x7800, 0x0B)");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset plan is empty (no legacy Reset)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 21,
          who + ": resync plan = Sync (21 ops)");
    check_snapshot(init, 626, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 627: KS7057 (PRG[8], MIRR)
// ---------------------------------------------------------------------------
void test_ks7057() {
    const std::string who = "F04/KS7057";
    printf("\n--- direct ABI: %s (627) ---\n", who.c_str());
    MapperInit init = create_board(627, who);
    if (!init.ctx) return;
    const char* tags[] = {"PRG", "MIRR"};
    const uint32_t lens[] = {8, 1};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 14, who + ": power plan has 14 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x6000, 0,
             who + ": power setprg2r(0x6000, 0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x9800, 0,
             who + ": power setprg2r(0x9800, 0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xD,
             who + ": power setprg8(0xA000, 0xD)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
             who + ": power setprg16(0xC000, 7)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": power setmirror(0)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 166");

    // Mirror write: $8000 -> mirror = V & 1.
    write_ok(init, plan, 0x8000, 0x03, who + ": $8000");
    check(plan.len == 12, who + ": $8000 plan = Sync (12 ops)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $8000 setmirror(1)");
    check_cell_u8(init, 1, 0, 1, who + ": MIRR = 1");

    // $B000 low nibble / $B001 high nibble -> PRG[0].
    write_ok(init, plan, 0xB000, 0x05, who + ": $B000");
    check_cell_u8(init, 0, 0, 0x05, who + ": PRG[0] = 0x05");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x8000, 0x05,
             who + ": $B000 setprg2r(0x8000, 0x05)");
    write_ok(init, plan, 0xB001, 0x03, who + ": $B001");
    check_cell_u8(init, 0, 0, 0x35, who + ": PRG[0] = 0x35");

    // $C002 / $C003 -> PRG[3].
    write_ok(init, plan, 0xC002, 0x01, who + ": $C002");
    write_ok(init, plan, 0xC003, 0x02, who + ": $C003");
    check_cell_u8(init, 0, 3, 0x21, who + ": PRG[3] = 0x21");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x9800, 0x21,
             who + ": $C003 setprg2r(0x9800, 0x21)");

    // $D000 / $D001 -> PRG[4]; $E002 / $E003 -> PRG[7].
    write_ok(init, plan, 0xD000, 0x0A, who + ": $D000");
    write_ok(init, plan, 0xD001, 0x04, who + ": $D001");
    check_cell_u8(init, 0, 4, 0x4A, who + ": PRG[4] = 0x4A");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x6000, 0x4A,
             who + ": $D001 setprg2r(0x6000, 0x4A)");
    write_ok(init, plan, 0xE002, 0x0F, who + ": $E002");
    write_ok(init, plan, 0xE003, 0x0F, who + ": $E003");
    check_cell_u8(init, 0, 7, 0xFF, who + ": PRG[7] = 0xFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0x7800, 0xFF,
             who + ": $E003 setprg2r(0x7800, 0xFF)");

    // Unmatched address: empty plan, no Sync.
    write_ok(init, plan, 0xA000, 0x77, who + ": $A000");
    check(plan.len == 0, who + ": $A000 is an empty plan");

    // Reset = Sync only (state preserved).
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 12, who + ": reset plan = Sync (12 ops)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": reset setmirror(1)");
    check_cell_u8(init, 0, 0, 0x35, who + ": PRG[0] preserved by reset");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 12,
          who + ": resync plan = Sync (12 ops)");
    check_snapshot(init, 627, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 628: LE05 (CHR)
// ---------------------------------------------------------------------------
void test_le05() {
    const std::string who = "F04/LE05";
    printf("\n--- direct ABI: %s (628) ---\n", who.c_str());
    MapperInit init = create_board(628, who);
    if (!init.ctx) return;
    const char* tags[] = {"CHR"};
    const uint32_t lens[] = {1};
    check_cells(init, tags, lens, 1, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 12, who + ": power plan has 12 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0xE000, 0,
             who + ": power setprg2r(0xE000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG2R, 0, 0xF800, 0,
             who + ": power setprg2r(0xF800, 0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8R, 1, 0x6000, 3,
             who + ": power setprg8r(1, 0x6000, 3)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8R, 1, 0x8000, 0,
             who + ": power setprg8r(1, 0x8000, 0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG8R, 1, 0xA000, 1,
             who + ": power setprg8r(1, 0xA000, 1)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG8R, 1, 0xC000, 2,
             who + ": power setprg8r(1, 0xC000, 2)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(MI_V)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power install CartBR read");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 167");

    write_ok(init, plan, 0x8000, 0x03, who + ": $8000");
    check(plan.len == 10, who + ": $8000 plan = Sync (10 ops)");
    check_cell_u8(init, 0, 0, 3, who + ": CHR = 3");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 1,
             who + ": $8000 setchr8(3 & 1)");
    write_ok(init, plan, 0xFFFF, 0x02, who + ": $FFFF");
    check_cell_u8(init, 0, 0, 2, who + ": CHR = 2");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $FFFF setchr8(2 & 1)");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset plan is empty (no legacy Reset)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 10,
          who + ": resync plan = Sync (10 ops)");
    check_snapshot(init, 628, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 629: T-262 (BANK, BASE, LOCK, MIRR, MODE)
// ---------------------------------------------------------------------------
void test_t262() {
    const std::string who = "F04/T-262";
    printf("\n--- direct ABI: %s (629) ---\n", who.c_str());
    MapperInit init = create_board(629, who);
    if (!init.ctx) return;
    const char* tags[] = {"BANK", "BASE", "LOCK", "MIRR", "MODE"};
    const uint32_t lens[] = {1, 1, 1, 1, 1};
    check_cells(init, tags, lens, 5, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 6, who + ": power plan has 6 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             who + ": power setprg16(0x8000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
             who + ": power setprg16(0xC000, 7)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": power setmirror(0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE, 0x8000, 0xFFFF,
             who + ": power install write handler 168");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0x8000 + 0x7FFF,
             who + ": power install CartBR read");

    // Unlocked write at $A3A2, V=5: base=0x28, mode=0x80, mirr=0, lock=1.
    write_ok(init, plan, 0xA3A2, 0x05, who + ": $A3A2");
    check(plan.len == 4, who + ": $A3A2 plan = Sync (4 ops)");
    check_cell_u8(init, 0, 0, 5, who + ": BANK = 5");
    check_cell_u8(init, 1, 0, 0x28, who + ": BASE = 0x28");
    check_cell_u8(init, 2, 0, 1, who + ": LOCK = 1");
    check_cell_u8(init, 3, 0, 0, who + ": MIRR = 0");
    check_cell_u8(init, 4, 0, 0x80, who + ": MODE = 0x80");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $A3A2 setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x2D,
             who + ": $A3A2 setprg16(0x8000, 0x28|5)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x2D,
             who + ": $A3A2 setprg16(0xC000, 0x28|5)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $A3A2 setmirror(0)");

    // Locked write: only BANK updates; Sync still runs.
    write_ok(init, plan, 0x8000, 0x02, who + ": $8000 locked");
    check_cell_u8(init, 0, 0, 2, who + ": BANK = 2");
    check_cell_u8(init, 1, 0, 0x28, who + ": BASE held by LOCK");
    check_cell_u8(init, 2, 0, 1, who + ": LOCK = 1");
    check_cell_u8(init, 4, 0, 0x80, who + ": MODE held by LOCK");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x2A,
             who + ": $8000 setprg16(0x8000, 0x28|2)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x2A,
             who + ": $8000 setprg16(0xC000, 0x28|2)");

    // Reset clears lock/bank/base/mode (mirr untouched), Sync.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 4, who + ": reset plan = Sync (4 ops)");
    check_cell_u8(init, 0, 0, 0, who + ": BANK = 0 after reset");
    check_cell_u8(init, 1, 0, 0, who + ": BASE = 0 after reset");
    check_cell_u8(init, 2, 0, 0, who + ": LOCK = 0 after reset");
    check_cell_u8(init, 4, 0, 0, who + ": MODE = 0 after reset");
    check_cell_u8(init, 3, 0, 0, who + ": MIRR preserved by reset");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
             who + ": reset setprg16(0xC000, 7)");

    // Mode 0 write at $8000 with V=6: base=0, mode=0, mirr=1, lock=0.
    write_ok(init, plan, 0x8000, 0x06, who + ": $8000 mode 0");
    check_cell_u8(init, 1, 0, 0, who + ": BASE = 0");
    check_cell_u8(init, 4, 0, 0, who + ": MODE = 0");
    check_cell_u8(init, 3, 0, 1, who + ": MIRR = 1");
    check_cell_u8(init, 2, 0, 0, who + ": LOCK = 0");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 6,
             who + ": $8000 setprg16(0x8000, 6)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7,
             who + ": $8000 setprg16(0xC000, 7)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $8000 setmirror(1)");

    // $A180 with V=1: base=0x20, mode=0x80, mirr=1, lock=1.
    write_ok(init, plan, 0xA180, 0x01, who + ": $A180");
    check_cell_u8(init, 0, 0, 1, who + ": BANK = 1");
    check_cell_u8(init, 1, 0, 0x20, who + ": BASE = 0x20");
    check_cell_u8(init, 2, 0, 1, who + ": LOCK = 1");
    check_cell_u8(init, 3, 0, 1, who + ": MIRR = 1");
    check_cell_u8(init, 4, 0, 0x80, who + ": MODE = 0x80");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x21,
             who + ": $A180 setprg16(0x8000, 0x20|1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x21,
             who + ": $A180 setprg16(0xC000, 0x20|1)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $A180 setmirror(1)");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          who + ": resync plan = Sync (4 ops)");
    check_snapshot(init, 629, who);
    fceux11_mapper_close(init.ctx);
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper P3 batch 2 migration: origF03 (617..624) + origF04 (625..629) ===\n");
    test_80013b();
    test_ax5705();
    test_bb();
    test_bs5();
    test_eh8813a();
    test_gs2004();
    test_gs2013();
    test_hp898f();
    test_ks7016();
    test_ks7031();
    test_ks7057();
    test_le05();
    test_t262();
    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
