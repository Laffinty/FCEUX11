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
// mapper_p3g_migration_test.cpp -- P3 batch 3 worker C migration gate for
// origH06 (UNIF-only KS7037 633 / LH10 634), origH07 (iNES 257), origH08
// (iNES 190), origH09 (iNES 32) and origH10 (iNES 186).
//
// Direct Rust mapper C ABI leg: create / cells / begin / power / write /
// reset / resync / snapshot are called directly and the returned plans, cells
// and snapshot body are asserted against the legacy behaviour.  The unchanged
// behavioural fingerprints (captured from legacy before migration) live in
// mapper_b3c_anchor_test.

#include <cstdio>
#include <cstring>
#include <string>

#include "rust/fceux11_rust.h"

namespace {

int g_pass = 0;
int g_fail = 0;

// Handler ids of the mapper_p3g bridge (frozen per-table allocation).
constexpr uint8_t kPec586Read = 232;
constexpr uint8_t kPec586ReadHi = 233;
constexpr uint8_t kM186Read = 234;
constexpr uint8_t kM186SwramRead = 235;
constexpr uint8_t kKs7037Write = 236;
constexpr uint8_t kPec586Write = 237;
constexpr uint8_t kM190Write89 = 238;
constexpr uint8_t kM190WriteAb = 239;
constexpr uint8_t kM190WriteCd = 240;
constexpr uint8_t kM32Write0 = 241;
constexpr uint8_t kM32Write1 = 242;
constexpr uint8_t kM32Write2 = 243;
constexpr uint8_t kM32Write3 = 244;
constexpr uint8_t kM186Write = 245;
constexpr uint8_t kM186SwramWrite = 246;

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

MapperInit create_board(uint32_t board, uint32_t mapper_number, uint32_t prg_kb,
                        const std::string& who) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = mapper_number;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    s.prg_kb = prg_kb;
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
// origH06: UNIF-only KS7037 (633) and LH10 (634)
// ---------------------------------------------------------------------------
void test_h06_ks7037() {
    const std::string who = "H06/KS7037";
    printf("\n--- direct ABI: %s (633) ---\n", who.c_str());
    MapperInit init = create_board(633, 633, 0, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "CMD", "REGS"};
    const uint32_t lens[] = {8192, 1, 8};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             8192u | (1u << 31), who + ": begin setup_prg_mapping");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 14, who + ": power plan has 14 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0x6000, 0, who + ": sync setprg4r(10,6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x7000, 15, who + ": sync setprg4r(0,7000,15)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0, who + ": sync setprg8(8000,reg6)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xA000, 0xFFFFFFFCu, who + ": sync setprg4r(0,A000,~3)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0xB000, 1, who + ": sync setprg4r(10,B000,1)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0, who + ": sync setprg8(C000,reg7)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu, who + ": sync setprg8(E000,~0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": sync setchr8(0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETMIRRORW, 0, 0, 0, who + ": sync setmirrorw");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF, who + ": install CartBR 6000-FFFF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF, who + ": install CartBW 6000-7FFF");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE, kKs7037Write, 0x8000, 0x9FFF, who + ": install write 236 8000-9FFF");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW, 0xA000, 0xBFFF, who + ": install CartBW A000-BFFF");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE, kKs7037Write, 0xC000, 0xFFFF, who + ": install write 236 C000-FFFF");

    // $8000: cmd = V & 7, no Sync.
    write_ok(init, plan, 0x8000, 0x0F, who + ": $8000");
    check(plan.len == 0, who + ": $8000 emits no ops");
    check_cell_u8(init, 1, 0, 7, who + ": CMD = 0x0F & 7");
    // $8001: regs[cmd] = V and Sync -> SetPrg8(0x8000, reg[6]) = 0x21.
    write_ok(init, plan, 0x8000, 0x06, who + ": $8000 cmd=6");
    write_ok(init, plan, 0x8001, 0x21, who + ": $8001");
    check(plan.len == 9, who + ": $8001 plan = Sync (9 ops)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x21, who + ": $8001 setprg8(8000,21)");
    check_cell_u8(init, 2, 6, 0x21, who + ": REGS[6] = 0x21");
    // reg[2] & 1 feeds setmirrorw v0.
    write_ok(init, plan, 0x8000, 0x02, who + ": $8000 cmd=2");
    write_ok(init, plan, 0x8001, 0x01, who + ": $8001 reg2");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETMIRRORW, 0, 1, 0, who + ": setmirrorw v0=1");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 9,
          who + ": resync plan = Sync (9 ops)");
    check_snapshot(init, 633, who);
    fceux11_mapper_close(init.ctx);
}

void test_h06_lh10() {
    const std::string who = "H06/LH10";
    printf("\n--- direct ABI: %s (634) ---\n", who.c_str());
    MapperInit init = create_board(634, 634, 0, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "CMD", "REGS"};
    const uint32_t lens[] = {8192, 1, 8};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 12, who + ": power plan has 12 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0xFFFFFFFEu, who + ": sync setprg8(6000,~1)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0xC000, 0, who + ": sync setprg8r(10,C000,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0, who + ": sync setmirror(0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF, who + ": install CartBR 6000-FFFF");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE, kKs7037Write, 0x8000, 0xBFFF, who + ": install write 236 8000-BFFF");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW, 0xC000, 0xDFFF, who + ": install CartBW C000-DFFF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE, kKs7037Write, 0xE000, 0xFFFF, who + ": install write 236 E000-FFFF");
    check_op(plan, 11, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, 8, 0x6000, who + ": cheat_ram(WRAM,8,6000)");

    write_ok(init, plan, 0x8000, 0x07, who + ": $8000 cmd=7");
    write_ok(init, plan, 0x8001, 0x42, who + ": $8001");
    check(plan.len == 7, who + ": $8001 plan = Sync (7 ops)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x42, who + ": setprg8(A000,reg7)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 7,
          who + ": resync plan = Sync (7 ops)");
    check_snapshot(init, 634, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// origH07: iNES 257 (PEC-586), 4 MiB and 512 KiB profiles
// ---------------------------------------------------------------------------
void test_h07_pec586() {
    const std::string who = "H07/257";
    printf("\n--- direct ABI: %s (257, 4 MiB) ---\n", who.c_str());
    MapperInit init = create_board(257, 257, 4096, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "REG", "LNT"};
    const uint32_t lens[] = {8192, 2, 4};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             8192u | (1u << 31), who + ": begin setup_prg_mapping");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 11, who + ": power plan has 11 ops");
    // reg[0] = 0x0E -> bs_tbl[0x0E] = 0x23 -> setprg16(0x8000,2)/(0xC000,3).
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": sync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0, who + ": sync setprg8r(10,6000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 2, who + ": sync setprg16(8000,bs>>4)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 3, who + ": sync setprg16(C000,bs&F)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + ": sync setmirror(1)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF, who + ": install CartBR 6000-7FFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF, who + ": install CartBW 6000-7FFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF, who + ": install CartBR 8000-FFFF");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE, kPec586Write, 0x5000, 0x5FFF, who + ": install write 237 5000-5FFF");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ, kPec586Read, 0x5000, 0x5FFF, who + ": install read 232 5000-5FFF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, 8, 0x6000, who + ": cheat_ram(WRAM,8,6000)");
    check_cell_u8(init, 1, 0, 0x0E, who + ": REG[0] = 0x0E");

    // $5400 is reg[4]: the value lands in the 8-byte backing past the
    // 2-byte exposed prefix, and the Sync uses reg[0].
    write_ok(init, plan, 0x5400, 0x10, who + ": $5400");
    check(plan.len == 5, who + ": $5400 plan = Sync (5 ops)");
    check(init.cells[1].ptr[4] == 0x10, who + ": REG backing byte 4 = 0x10");
    // reg[0] = 0x40 -> bs_tbl[0x40] = 0x02 -> setprg16(0x8000,0)/(0xC000,2).
    write_ok(init, plan, 0x5000, 0x40, who + ": $5000 reg0=0x40");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0, who + ": setprg16(8000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 2, who + ": setprg16(C000,2)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 5,
          who + ": resync plan = Sync (5 ops)");
    check_snapshot(init, 257, who);
    fceux11_mapper_close(init.ctx);
}

void test_h07_pec586_512k() {
    const std::string who = "H07/257_512k";
    printf("\n--- direct ABI: %s (257, 512 KiB) ---\n", who.c_str());
    MapperInit init = create_board(257, 257, 512, who);
    if (!init.ctx) return;
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 9, who + ": 512K power plan has 9 ops");
    check_cell_u8(init, 1, 0, 0x00, who + ": 512K REG[0] = 0x00");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + ": sync setmirror(V)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ, kPec586ReadHi, 0x8000, 0xFFFF, who + ": install read 233 8000-FFFF");
    // reg[0] = 0x13: bit 0x10 -> setprg32(0x8000, 0x13 & 7 = 3).
    write_ok(init, plan, 0x5000, 0x13, who + ": $5000 reg0=0x13");
    check(plan.len == 4, who + ": 0x13 plan has 4 ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3, who + ": setprg32(8000,3)");
    // reg[0] = 0x18: bit 0x10 too, and (0x18 & 0x18)==0x18 -> mirror H.
    write_ok(init, plan, 0x5000, 0x18, who + ": $5000 reg0=0x18");
    check(plan.len == 4, who + ": 0x18 plan has 4 ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0, who + ": setprg32(8000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0, who + ": setmirror(H)");
    // reg[0] = 0x60: (0x60 & 0x0F) | 0x20 | ((0x60 & 0x20) >> 1) = 0x30.
    write_ok(init, plan, 0x5000, 0x60, who + ": $5000 reg0=0x60");
    check(plan.len == 4, who + ": 0x60 plan has 4 ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x30, who + ": setprg8(8000,0x30)");
    check_snapshot(init, 257, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// origH08: iNES 190
// ---------------------------------------------------------------------------
void test_h08_190() {
    const std::string who = "H08/190";
    printf("\n--- direct ABI: %s (190) ---\n", who.c_str());
    MapperInit init = create_board(190, 190, 0, who);
    if (!init.ctx) return;
    const char* tags[] = {"PRGR", "CHRR", "WRAM"};
    const uint32_t lens[] = {1, 4, 8192};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 3,
             0x2000u | (1u << 31), who + ": begin setup_prg_mapping(10,cell2,2000)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 14, who + ": power plan has 14 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_CHEAT_RAM, 3, 2, 0x6000, who + ": cheat_ram(WRAM,2,6000)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM190Write89, 0x8000, 0x9FFF, who + ": install write 238 8000-9FFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM190WriteAb, 0xA000, 0xBFFF, who + ": install write 239 A000-BFFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM190WriteCd, 0xC000, 0xDFFF, who + ": install write 240 C000-DFFF");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + ": power setmirror(V) after Sync");

    // $8000: prgr = V & 7.
    write_ok(init, plan, 0x8000, 0x03, who + ": $8000");
    check(plan.len == 7, who + ": $8000 plan = Sync (7 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 3, who + ": setprg16(8000,3)");
    check_cell_u8(init, 0, 0, 3, who + ": PRGR = 3");
    // $9000 is inside the 0x8000-0x9FFF Write89 window.
    write_ok(init, plan, 0x9000, 0x77, who + ": $9000");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 7, who + ": setprg16(8000,7)");
    // $C000: prgr = 8 | (V & 7).
    write_ok(init, plan, 0xC000, 0x02, who + ": $C000");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 10, who + ": setprg16(8000,10)");
    // $A000: chrr[A & 3] = V & 63.
    write_ok(init, plan, 0xA000, 0x11, who + ": $A000");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0x11, who + ": setchr2(0000,0x11)");
    check_cell_u8(init, 1, 0, 0x11, who + ": CHRR[0] = 0x11");
    write_ok(init, plan, 0xA3FF, 0xFF, who + ": $A3FF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0x3F, who + ": setchr2(1800,0x3F)");
    check_cell_u8(init, 1, 3, 0x3F, who + ": CHRR[3] = 0x3F");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 7,
          who + ": resync plan = Sync (7 ops)");
    bool mirror_in_resync = false;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (plan.ops[i].kind == FCEUX11_MAPPER_OP_SETMIRROR) mirror_in_resync = true;
    }
    check(!mirror_in_resync, who + ": resync leaves mirror untouched");
    check_snapshot(init, 190, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// origH09: iNES 32
// ---------------------------------------------------------------------------
void test_h09_32() {
    const std::string who = "H09/32";
    printf("\n--- direct ABI: %s (32) ---\n", who.c_str());
    MapperInit init = create_board(32, 32, 0, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "PREG", "CREG", "MIRR"};
    const uint32_t lens[] = {8192, 4, 8, 1};
    check_cells(init, tags, lens, 4, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             8192u | (1u << 31), who + ": begin setup_prg_mapping");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 22, who + ": power plan has 22 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + ": sync setmirror(0^1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0, who + ": sync setprg8r(10,6000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0, who + ": sync setprg8(8000,preg0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0, who + ": sync setprg8(A000,preg1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu, who + ": sync setprg8(C000,~1)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu, who + ": sync setprg8(E000,~0)");
    for (uint32_t i = 0; i < 8; ++i) {
        check_op(plan, 6 + i, FCEUX11_MAPPER_OP_SETCHR1, 0, i << 10, 0,
                 who + ": power setchr1 " + std::to_string(i));
    }
    check_op(plan, 17, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM32Write0, 0x8000, 0x8FFF, who + ": install write 241 8000-8FFF");
    check_op(plan, 18, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM32Write1, 0x9000, 0x9FFF, who + ": install write 242 9000-9FFF");
    check_op(plan, 19, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM32Write2, 0xA000, 0xAFFF, who + ": install write 243 A000-AFFF");
    check_op(plan, 20, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM32Write3, 0xB000, 0xBFFF, who + ": install write 244 B000-BFFF");
    check_op(plan, 21, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, 8, 0x6000, who + ": cheat_ram(WRAM,8,6000)");

    // $8000/$A000 store PREG[0]/PREG[1]; the two trailing PREG bytes stay 0
    // (the Release legacy oracle reads 05ff0000).
    write_ok(init, plan, 0x8000, 0x05, who + ": $8000");
    write_ok(init, plan, 0xA000, 0xFF, who + ": $A000");
    check_cell_u8(init, 1, 0, 0x05, who + ": PREG[0] = 0x05");
    check_cell_u8(init, 1, 1, 0xFF, who + ": PREG[1] = 0xFF");
    check_cell_u8(init, 1, 2, 0x00, who + ": PREG[2] = 0x00");
    check_cell_u8(init, 1, 3, 0x00, who + ": PREG[3] = 0x00");
    check_cell_u8(init, 3, 0, 0x00, who + ": MIRR = 0x00");
    // $9000: mirr = 0x02 -> swap = (2 & 2) << 13 = 0x4000; mirror stays 1.
    write_ok(init, plan, 0x9000, 0x02, who + ": $9000");
    check(plan.len == 14, who + ": $9000 plan = Sync (14 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + ": setmirror(1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x05, who + ": setprg8(C000,0x05) after swap");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFFFFFFFEu, who + ": setprg8(8000,~1) after swap");
    // $B000: creg[A & 7].
    write_ok(init, plan, 0xB000, 0x11, who + ": $B000");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR1, 0, 0, 0x11, who + ": setchr1(0,0x11)");
    check_cell_u8(init, 2, 0, 0x11, who + ": CREG[0] = 0x11");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 14,
          who + ": resync plan = Sync (14 ops)");
    check_snapshot(init, 32, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// origH10: iNES 186
// ---------------------------------------------------------------------------
void test_h10_186() {
    const std::string who = "H10/186";
    printf("\n--- direct ABI: %s (186) ---\n", who.c_str());
    MapperInit init = create_board(186, 186, 0, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "DREG", "SWRM"};
    const uint32_t lens[] = {32768, 4, 3072};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             32768u | (1u << 31), who + ": begin setup_prg_mapping");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 11, who + ": power plan has 11 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ, kM186Read, 0x4200, 0x43FF, who + ": install read 234 4200-43FF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM186Write, 0x4200, 0x43FF, who + ": install write 245 4200-43FF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ, kM186SwramRead, 0x4400, 0x4FFF, who + ": install read 235 4400-4FFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE, kM186SwramWrite, 0x4400, 0x4FFF, who + ": install write 246 4400-4FFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, 32, 0x6000, who + ": cheat_ram(WRAM,32,6000)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0, who + ": sync setprg8r(10,6000,regs0>>6)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0, who + ": sync setprg16(8000,regs1)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0, who + ": sync setprg16(C000,0)");
    bool mirror_in_power = false;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (plan.ops[i].kind == FCEUX11_MAPPER_OP_SETMIRROR) mirror_in_power = true;
    }
    check(!mirror_in_power, who + ": power never sets mirror");

    // $4200: regs[0] = 0x80 -> WRAM bank = 0x80 >> 6 = 2.
    write_ok(init, plan, 0x4200, 0x80, who + ": $4200");
    check(plan.len == 3, who + ": $4200 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 2, who + ": setprg8r(10,6000,2)");
    check_cell_u8(init, 1, 0, 0x80, who + ": DREG[0] = 0x80");
    // $4201: regs[1] = 0x05 -> setprg16(0x8000, 5).
    write_ok(init, plan, 0x4201, 0x05, who + ": $4201");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5, who + ": setprg16(8000,5)");
    // $4203: regs[3] = 0x07; a second power copies stale regs[3] into regs[0..2].
    write_ok(init, plan, 0x4203, 0x07, who + ": $4203");
    check_cell_u8(init, 1, 3, 0x07, who + ": DREG[3] = 0x07");
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": second power rc");
    check_cell_u8(init, 1, 0, 0x07, who + ": power copied DREG[3] to DREG[0]");
    check_cell_u8(init, 1, 1, 0x07, who + ": power copied DREG[3] to DREG[1]");
    check_cell_u8(init, 1, 2, 0x07, who + ": power copied DREG[3] to DREG[2]");
    check_cell_u8(init, 1, 3, 0x07, who + ": DREG[3] unchanged");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0, who + ": setprg8r(10,6000,7>>6=0)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 7, who + ": setprg16(8000,7)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          who + ": reset plan is empty");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          who + ": resync plan = Sync (3 ops)");
    check_snapshot(init, 186, who);
    fceux11_mapper_close(init.ctx);
}

}  // namespace

int main() {
    printf("mapper_p3g_migration_test: P3 batch 3 worker C direct ABI gate\n");
    test_h06_ks7037();
    test_h06_lh10();
    test_h07_pec586();
    test_h07_pec586_512k();
    test_h08_190();
    test_h09_32();
    test_h10_186();
    printf("\nPassed: %d / Failed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
