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
// mapper_p3h_migration_test.cpp -- P3 batch 3 worker D migration gate for
// origH11 (src/boards/68.cpp: iNES 68 / UNIF NTBROM) and origH12
// (src/boards/sachen.cpp: iNES 133,136,137,138,139,141,143,145,146,147,148,
// 149,150,160,243).
//
// Direct Rust mapper C ABI leg: create / cells / begin / power / write / read
// / reset / resync / snapshot are called directly and the returned plans,
// cells and snapshot headers are asserted against the legacy behaviour.  The
// unchanged behavioural fingerprints live in mapper_b3d_anchor_test.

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

MapperInit create_board(uint32_t board, const std::string& who,
                        uint32_t chr_kb = 8) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = board;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    s.chr_kb = chr_kb;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, who + ": create rc");
    check(init.ctx != nullptr, who + ": ctx non-null");
    return init;
}

void check_cells(const MapperInit& init, const char* const* tags,
                 const uint32_t* lens, uint32_t n, const std::string& who) {
    check(init.cell_count == n, who + ": cell count");
    if (init.cell_count != n || (!init.cells && n != 0)) return;
    for (uint32_t i = 0; i < n; ++i) {
        check(init.cells[i].tag && std::strcmp(init.cells[i].tag, tags[i]) == 0,
              who + ": cell tag " + tags[i]);
        check(init.cells[i].len == lens[i], who + ": cell len " + tags[i]);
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

void power_ok(const MapperInit& init, Plan& plan, const std::string& who) {
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
}

uint32_t write_ok(const MapperInit& init, Plan& plan, uint32_t addr, uint8_t val,
                  const std::string& what) {
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_write(init.ctx, addr, val, 0, &plan) == 0,
          what + ": write rc");
    return plan.len;
}

void read_ok(const MapperInit& init, Plan& plan, uint32_t addr,
             const std::string& what) {
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_read(init.ctx, addr, 0, &plan) == 0, what + ": read rc");
}

// ---------------------------------------------------------------------------
// origH11: board 68 (iNES 68 / UNIF NTBROM)
// ---------------------------------------------------------------------------
void test_68() {
    const std::string who = "H11/68";
    printf("\n--- direct ABI: %s (68) ---\n", who.c_str());
    MapperInit init = create_board(68, who, 8);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "NT1", "NT2", "MIRR", "PRG", "KGME", "CNT", "CHR"};
    const uint32_t lens[] = {8192, 1, 1, 1, 1, 1, 4, 4};
    check_cells(init, tags, lens, 8, who);

    Plan plan;
    // begin: SetupCartPRGMapping(0x10, cell 0, 8192, ram=1).
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             8192u | 0x80000000u, who + ": begin setup_prg_mapping(0x10)");

    power_ok(init, plan, who);
    check(plan.len == 19, who + ": power plan has 19 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             who + ": power setchr2(0x0000)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 0,
             who + ": power setchr2(0x0800)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 0,
             who + ": power setchr2(0x1000)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0,
             who + ": power setchr2(0x1800)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             who + ": power setprg8r(0x10,0x6000,0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 0,
             who + ": power setprg16r(0,0x8000,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
             who + ": power setprg16(0xC000,~0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(MI_V)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power read CartBR 0x6000");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ, 232, 0x8000, 0xBFFF,
             who + ": power read M68Read 0x8000");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0xC000, 0xFFFF,
             who + ": power read CartBR 0xC000");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE, 233, 0x8000, 0xBFFF,
             who + ": power write CHR 0x8000");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_WRITE, 234, 0xC000, 0xCFFF,
             who + ": power write NT1 0xC000");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE, 235, 0xD000, 0xDFFF,
             who + ": power write NT2 0xD000");
    check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_WRITE, 236, 0xE000, 0xEFFF,
             who + ": power write MIR 0xE000");
    check_op(plan, 15, FCEUX11_MAPPER_OP_INSTALL_WRITE, 237, 0xF000, 0xFFFF,
             who + ": power write ROM 0xF000");
    check_op(plan, 16, FCEUX11_MAPPER_OP_INSTALL_WRITE, 232, 0x6000, 0x6000,
             who + ": power write LO 0x6000");
    check_op(plan, 17, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6001, 0x7FFF,
             who + ": power write CartBW 0x6001");
    check_op(plan, 18, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, 8, 0x6000,
             who + ": power cheat_ram(cell 0, 8 pages, 0x6000)");

    // $8000-$BFFF write -> chr_reg[(A >> 12) & 3] = V; Sync() (7 ops).
    check(write_ok(init, plan, 0x8000, 0x11, who) == 7, who + ": chr write plan 7");
    check_cell_u8(init, 7, 0, 0x11, who + ": CHR[0] = 0x11");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0x11,
             who + ": chr write sync uses chr_reg[0]");
    // $C000 -> NT1 = V; M68NTfix with mirr=0 -> setmirror(MI_V) only.
    check(write_ok(init, plan, 0xC000, 0x06, who) == 1, who + ": NT1 write 1 op");
    check_cell_u8(init, 1, 0, 0x06, who + ": NT1 = 0x06");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": NT1 write re-mirrors MI_V");
    // $E000 = 0x10 -> unif_chrram==0 && mirr&0x10 -> 4 SetNtaMem on CHR0.
    // chr_kb=8 -> mask 7; nt1=6 -> (6|128)&7=6 -> 0x1800; nt2=0 -> 0.
    check(write_ok(init, plan, 0xE000, 0x10, who) == 4, who + ": mirr 0x10 -> 4 nta ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETNTAMEM, 254, 0x1800, 0,
             who + ": nta page0 = nt1");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETNTAMEM, 254, 0x0000, 1,
             who + ": nta page1 = nt2");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETNTAMEM, 254, 0x1800, 2,
             who + ": nta page2 = nt1");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETNTAMEM, 254, 0x0000, 3,
             who + ": nta page3 = nt2");
    // $F000 = 0x03: prg_reg=3, kogame=((0x03>>3)&1)^1=1; Sync() 7 ops.
    check(write_ok(init, plan, 0xF000, 0x03, who) == 7, who + ": ROM write 7 ops");
    check_cell_u8(init, 4, 0, 3, who + ": PRG = 3");
    check_cell_u8(init, 5, 0, 1, who + ": KGME = 1");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 3,
             who + ": ROM write sync setprg16r bank 3");
    // $F000 = 0x0B: prg_reg=3, kogame=((0x0B>>3)&1)^1=0.
    write_ok(init, plan, 0xF000, 0x0B, who);
    check_cell_u8(init, 4, 0, 3, who + ": PRG still 3");
    check_cell_u8(init, 5, 0, 0, who + ": KGME = 0");
    // $6000 write 0 -> count = 0 + setprg16r(0, 0x8000, prg_reg).
    check(write_ok(init, plan, 0x6000, 0x00, who) == 1, who + ": write 0x6000 -> 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 3,
             who + ": 0x6000 write repoints 0x8000 to bank 3");
    check_cell_u8(init, 6, 0, 0, who + ": CNT byte0 = 0");
    // $6000 write non-zero leaves the plan empty.
    check(write_ok(init, plan, 0x6000, 0x55, who) == 0,
          who + ": write 0x6000 with V!=0 is empty");

    // M68Read: while (kogame & 8) == 0 the counter increments; the 1784th
    // read emits setprg16r(0, 0x8000, prg_reg) (chip literal 0).
    check(cell_at(init, 5, 0) == 0, who + ": counter test starts with kogame 0");
    for (int i = 1; i <= 1784; ++i) {
        read_ok(init, plan, 0x8000, who);
        if (i < 1784) {
            check(plan.len == 0, who + ": read before 1784 is empty");
        } else {
            check(plan.len == 1, who + ": read 1784 emits 1 op");
            check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 3,
                     who + ": read 1784 repoints 0x8000 to bank 3");
        }
    }
    check_cell_u8(init, 6, 0, 0xF8, who + ": CNT[0] = 0xF8 (1784 LE)");
    check_cell_u8(init, 6, 1, 0x06, who + ": CNT[1] = 0x06");
    check_cell_u8(init, 6, 2, 0x00, who + ": CNT[2] = 0x00");
    check_cell_u8(init, 6, 3, 0x00, who + ": CNT[3] = 0x00");
    read_ok(init, plan, 0x8000, who);
    check(plan.len == 0, who + ": read after 1784 is empty");
    check_cell_u8(init, 6, 0, 0xF9, who + ": CNT[0] = 0xF9 after 1785 reads");

    // Reset is not installed: empty plan, state untouched.
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset plan is empty");

    // StateRestore = Sync() + M68NTfix() (mirr is still 0x10 -> 4 nta ops).
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 11, who + ": resync = 7 sync + 4 nta");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0x11,
             who + ": resync sync chr_reg[0]");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETNTAMEM, 254, 0x0000, 3,
             who + ": resync last op is nta page3");

    check_snapshot(init, 68, who);
}

// ---------------------------------------------------------------------------
// origH12: sachen family helpers
// ---------------------------------------------------------------------------
void check_one_latc_face(uint32_t board, const char* name, uint32_t write_gate,
                         uint8_t wval, uint32_t want_prg, uint32_t want_chr) {
    const std::string who = std::string("H12/") + name;
    printf("\n--- direct ABI: %s (%u) ---\n", who.c_str(), board);
    MapperInit init = create_board(board, who);
    if (!init.ctx) return;
    const char* tags[] = {"LATC"};
    const uint32_t lens[] = {1};
    check_cells(init, tags, lens, 1, who);
    Plan plan;
    power_ok(init, plan, who);
    check(plan.len == 4, who + ": power plan has 4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": power setprg32(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power read CartBR");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE, 241, 0x4100, 0x5FFF,
             who + ": power write SA 0x4100-0x5FFF");
    // Writes without bit 0x100 are ignored.
    check(write_ok(init, plan, 0x4200, 0xFF, who) == 0,
          who + ": write without 0x100 is empty");
    check_cell_u8(init, 0, 0, 0, who + ": LATC still 0");
    // Write with bit 0x100 latches and re-runs WSync.
    (void)write_gate;
    check(write_ok(init, plan, 0x4100, wval, who) == 2, who + ": write -> 2 ops");
    check_cell_u8(init, 0, 0, wval, who + ": LATC = written value");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, want_prg,
             who + ": WSync prg32");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, want_chr,
             who + ": WSync chr8");
    // Restore re-applies the same WSync.
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 2, who + ": resync re-runs WSync");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, want_prg,
             who + ": resync prg32");
    check_snapshot(init, board, who);
}

void check_sad_face(uint32_t board, const char* name, uint32_t waddr,
                    uint8_t wval, uint32_t want_prg, uint32_t want_chr) {
    const std::string who = std::string("H12/") + name;
    printf("\n--- direct ABI: %s (%u) ---\n", who.c_str(), board);
    MapperInit init = create_board(board, who);
    if (!init.ctx) return;
    const char* tags[] = {"LATC"};
    const uint32_t lens[] = {1};
    check_cells(init, tags, lens, 1, who);
    Plan plan;
    power_ok(init, plan, who);
    check(plan.len == 4, who + ": power plan has 4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": power setprg32(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power read CartBR");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE, 242, 0x8000, 0xFFFF,
             who + ": power write SAD 0x8000-0xFFFF");
    // Outside 0x8000-0xFFFF the write window returns an empty plan.
    check(write_ok(init, plan, 0x7FFF, 0xFF, who) == 0,
          who + ": write 0x7FFF is out of window");
    check(write_ok(init, plan, waddr, wval, who) == 2, who + ": write -> 2 ops");
    check_cell_u8(init, 0, 0, wval, who + ": LATC = written value");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, want_prg,
             who + ": WSync prg32");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, want_chr,
             who + ": WSync chr8");
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 2, who + ": resync re-runs WSync");
    check_snapshot(init, board, who);
}

void check_one_latc_face_dispatch() {
    // 133 SA72008: prg32=(v>>2)&1, chr8=v&3.
    check_one_latc_face(133, "SA72008", 0x100, 0x07, 1, 3);
    // 145 SA72007: prg32=0, chr8=v>>7.
    check_one_latc_face(145, "SA72007", 0x100, 0x80, 0, 1);
    // 146 SA0161M: prg32=(v>>3)&1, chr8=v&7.
    check_one_latc_face(146, "SA0161M", 0x100, 0x24, 0, 4);
    // 160 SA009: prg32=0, chr8=v&1.
    check_one_latc_face(160, "SA009", 0x100, 0x07, 0, 1);
    // 148 SA0037: SADWrite, prg32=(v>>3)&1, chr8=v&7.
    check_sad_face(148, "SA0037", 0x8000, 0x08, 1, 0);
    // 149 SA0036: SADWrite, prg32=0, chr8=v>>7.
    check_sad_face(149, "SA0036", 0xFFFF, 0x80, 0, 1);
}

void test_tcu_faces() {
    // 147 TCU01
    {
        const std::string who = "H12/TCU01";
        printf("\n--- direct ABI: %s (147) ---\n", who.c_str());
        MapperInit init = create_board(147, who);
        if (!init.ctx) return;
        const char* tags[] = {"LATC"};
        const uint32_t lens[] = {1};
        check_cells(init, tags, lens, 1, who);
        Plan plan;
        power_ok(init, plan, who);
        check(plan.len == 4, who + ": power plan has 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power read CartBR");
        check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_WRITE, 243, 0x4100, 0xFFFF,
                 who + ": power write TCU01 0x4100-0xFFFF");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": power setprg32(0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
        // Gate: (A & 0x103) == 0x102.
        check(write_ok(init, plan, 0x4100, 0x80, who) == 0,
              who + ": write 0x4100 fails the 0x102 gate");
        check(write_ok(init, plan, 0x4103, 0x00, who) == 0,
              who + ": write 0x4103 fails the 0x102 gate");
        check(write_ok(init, plan, 0x4102, 0x24, who) == 2, who + ": write -> 2 ops");
        check_cell_u8(init, 0, 0, 0x24, who + ": LATC = 0x24");
        // prg32 = ((0x24 & 0x80) >> 6) | ((0x24 >> 2) & 1) = 0 | 1 = 1
        // chr8 = (0x24 >> 3) & 0xF = 4
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
                 who + ": TCU01 prg32 = 1");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 4, who + ": TCU01 chr8 = 4");
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == 2, who + ": resync re-runs TCU01Synco");
        check_snapshot(init, 147, who);
    }
    // 136 TCU02
    {
        const std::string who = "H12/TCU02";
        printf("\n--- direct ABI: %s (136) ---\n", who.c_str());
        MapperInit init = create_board(136, who);
        if (!init.ctx) return;
        const char* tags[] = {"LATC"};
        const uint32_t lens[] = {1};
        check_cells(init, tags, lens, 1, who);
        Plan plan;
        power_ok(init, plan, who);
        check(plan.len == 5, who + ": power plan has 5 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power read CartBR");
        check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ, 234, 0x4100, 0x4100,
                 who + ": power read TCU02Read 0x4100");
        check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE, 244, 0x4100, 0xFFFF,
                 who + ": power write TCU02 0x4100-0xFFFF");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": power setprg32(0)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
        // latch = V + 3 (uint8 wrap), chr8 = latch & 3.
        check(write_ok(init, plan, 0x4102, 0x00, who) == 2, who + ": write -> 2 ops");
        check_cell_u8(init, 0, 0, 3, who + ": LATC = 0 + 3");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": TCU02 prg32 = 0");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3, who + ": TCU02 chr8 = 3");
        check(write_ok(init, plan, 0x4102, 0x3C, who) == 2, who + ": write 0x3C -> 2 ops");
        check_cell_u8(init, 0, 0, 0x3F, who + ": LATC = 0x3C + 3");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
                 who + ": TCU02 chr8 = 0x3F & 3");
        check(write_ok(init, plan, 0x4102, 0xFF, who) == 2, who + ": write 0xFF wraps");
        check_cell_u8(init, 0, 0, 0x02, who + ": LATC = 0xFF + 3 wraps to 2");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 2, who + ": TCU02 chr8 = 2");
        check(write_ok(init, plan, 0x4103, 0x00, who) == 0, who + ": write gate");
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == 2, who + ": resync re-runs TCU02Synco");
        check_snapshot(init, 136, who);
    }
}

void test_s8259_faces() {
    struct Face {
        uint32_t board;
        const char* name;
        uint32_t power_len;
        uint8_t kind_note;
    };
    const Face faces[] = {
        {141, "S8259A", 9, 0},
        {138, "S8259B", 9, 1},
        {139, "S8259C", 9, 2},
        {137, "S8259D", 13, 3},
    };
    for (const Face& f : faces) {
        const std::string who = std::string("H12/") + f.name;
        printf("\n--- direct ABI: %s (%u) ---\n", who.c_str(),
               static_cast<unsigned>(f.board));
        MapperInit init = create_board(f.board, who);
        if (!init.ctx) continue;
        const char* tags[] = {"LATC", "CMD"};
        const uint32_t lens[] = {8, 1};
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        power_ok(init, plan, who);
        check(plan.len == f.power_len, who + ": power plan length");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": power setprg32(0)");
        if (f.kind_note == 3) {
            // Type 3 writes SetChr1(0x400*x, bank) + SetChr4(0x1000, ~0) per x.
            check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0,
                     who + ": power setchr1(0x0000)");
            check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x1000, 0xFFFFFFFFu,
                     who + ": power setchr4(0x1000,~0)");
            check_op(plan, 10, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                     who + ": power setmirror(MI_V)");
            check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_READ,
                     FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                     who + ": power read CartBR");
            check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_WRITE, 240, 0x4100, 0x7FFF,
                     who + ": power write S8259 0x4100-0x7FFF");
        } else {
            const uint32_t want[4] = {
                0u,
                1u,
                2u,
                3u,
            };
            for (uint32_t x = 0; x < 4; ++x) {
                uint32_t b = 0;
                if (f.kind_note == 0) b = (0u << 1) | (x & 1);
                if (f.kind_note == 1) b = 0;
                if (f.kind_note == 2) b = (0u << 2) | (x & 3);
                (void)want;
                check_op(plan, 2 + x, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x800u * x, b,
                         who + ": power type CHR2 bank");
            }
            check_op(plan, 6, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                     who + ": power setmirror(MI_V)");
            check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_READ,
                     FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                     who + ": power read CartBR");
            check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE, 240, 0x4100, 0x7FFF,
                     who + ": power write S8259 0x4100-0x7FFF");
        }
        // $4100 sets cmd (full byte) with no sync; $4101 latches latch[cmd&7].
        check(write_ok(init, plan, 0x4100, 0x00, who) == 0, who + ": cmd write empty");
        check_cell_u8(init, 1, 0, 0x00, who + ": CMD = 0");
        const uint32_t wl = write_ok(init, plan, 0x4101, 0x01, who);
        check(wl == (f.kind_note == 3 ? 10u : 6u), who + ": data write plan length");
        check_cell_u8(init, 0, 0, 0x01, who + ": LATC[0] = 1");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": write setprg32(latch5&7)");
        if (f.kind_note == 3) {
            // type 3: x=0 bank = (latch0&7)=1; x=1..3 bank = (latch[x]&7)=0.
            check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 1,
                     who + ": write type3 chr1 x=0 = 1");
            check_op(plan, 9, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                     who + ": write type3 setmirror");
        } else {
            uint32_t b0 = 0;
            if (f.kind_note == 0) b0 = (1u << 1) | 0u;   // type 0: bank=latch0|...=1
            if (f.kind_note == 1) b0 = 1u;              // type 1
            if (f.kind_note == 2) b0 = (1u << 2) | 0u;  // type 2
            check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, b0,
                     who + ": write type CHR2 x=0");
            check_op(plan, 5, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                     who + ": write setmirror");
        }
        // $4100 alias $4500 (A & 0x4101 == 0x4100); cmd is the full byte.
        check(write_ok(init, plan, 0x4500, 0xFF, who) == 0, who + ": alias cmd write");
        check_cell_u8(init, 1, 0, 0xFF, who + ": CMD = 0xFF");
        check(write_ok(init, plan, 0x4101, 0xAB, who) > 0, who + ": latch[7] write");
        check_cell_u8(init, 0, 7, 0xAB, who + ": LATC[7] = 0xAB");
        // Mirror selection follows latch[7]: odd -> MI_V.
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == (f.kind_note == 3 ? 10u : 6u),
              who + ": resync runs S8259Synco");
        check_op(plan, plan.len - 1, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 who + ": resync latch7 odd -> MI_V");
        check_snapshot(init, f.board, who);
    }
}

void test_150_and_243() {
    {
        const std::string who = "H12/S74LS374N";
        printf("\n--- direct ABI: %s (150) ---\n", who.c_str());
        MapperInit init = create_board(150, who);
        if (!init.ctx) return;
        const char* tags[] = {"LATC", "CMD", "DIP"};
        const uint32_t lens[] = {5, 1, 1};
        check_cells(init, tags, lens, 3, who);
        Plan plan;
        power_ok(init, plan, who);
        check(plan.len == 6, who + ": power plan has 6 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": power setprg32(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 who + ": power setmirror(MI_V)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power read CartBR");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE, 238, 0x4100, 0x7FFF,
                 who + ": power write S74LS374N 0x4100-0x7FFF");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ, 233, 0x4100, 0x5FFF,
                 who + ": power read S74LS374N 0x4100-0x5FFF");
        // $4100: cmd = V & 7, no sync.
        check(write_ok(init, plan, 0x4100, 0x02, who) == 0, who + ": cmd write empty");
        check_cell_u8(init, 1, 0, 2, who + ": CMD = 2");
        // cmd 2: latch[0] = V&1, latch[3] = (V&1)<<3, Synco.
        check(write_ok(init, plan, 0x4101, 0x01, who) == 3, who + ": data write 3 ops");
        check_cell_u8(init, 0, 0, 1, who + ": LATC[0] = 1");
        check_cell_u8(init, 0, 3, 8, who + ": LATC[3] = 8");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
                 who + ": Synco prg32 = 1");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 8,
                 who + ": Synco chr8 = latch1|latch3|latch4 = 8");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 who + ": Synco mirror = MI_V");
        // cmd 7: latch[2] = V >> 1; 0x04 -> 2 -> setmirrorw(0,1,1,1).
        write_ok(init, plan, 0x4100, 0x07, who);
        check(write_ok(init, plan, 0x4101, 0x04, who) == 3, who + ": cmd7 data 3 ops");
        check_cell_u8(init, 0, 2, 2, who + ": LATC[2] = 2");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRRORW, 0, 0x01010100u, 0,
                 who + ": Synco mirrorw(0,1,1,1)");
        // Out-of-window write is ignored.
        check(write_ok(init, plan, 0x4000, 0x99, who) == 0,
              who + ": write 0x4000 is out of window");
        // Reset: dip ^= 1, latch[0..4] = 0, cmd untouched, Synco.
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        check(plan.len == 3, who + ": reset plan 3 ops");
        check_cell_u8(init, 2, 0, 1, who + ": DIP = 1 after reset");
        check_cell_u8(init, 1, 0, 7, who + ": CMD untouched by reset");
        for (uint32_t i = 0; i < 5; ++i) {
            check_cell_u8(init, 0, i, 0, who + ": LATC cleared by reset");
        }
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": reset Synco prg32 = 0");
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc 2");
        check_cell_u8(init, 2, 0, 0, who + ": DIP toggles back to 0");
        // Restore = N Synco.
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == 3, who + ": resync N Synco");
        check_snapshot(init, 150, who);
    }
    {
        const std::string who = "H12/S74LS374NA";
        printf("\n--- direct ABI: %s (243) ---\n", who.c_str());
        MapperInit init = create_board(243, who);
        if (!init.ctx) return;
        const char* tags[] = {"LATC", "CMD"};
        const uint32_t lens[] = {5, 1};
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        power_ok(init, plan, who);
        check(plan.len == 5, who + ": power plan has 5 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 who + ": power setprg32(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
                 who + ": power setchr8(3)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 who + ": power setmirror(MI_V)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 who + ": power read CartBR");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE, 239, 0x4100, 0x7FFF,
                 who + ": power write S74LS374NA 0x4100-0x7FFF");
        // cmd 2: latch[3] = (V&1)<<3; NA Synco ignores latch[3] for chr8.
        check(write_ok(init, plan, 0x4100, 0x02, who) == 0, who + ": cmd write empty");
        check_cell_u8(init, 1, 0, 2, who + ": CMD = 2");
        check(write_ok(init, plan, 0x4101, 0x01, who) == 3, who + ": data write 3 ops");
        check_cell_u8(init, 0, 3, 8, who + ": LATC[3] = 8");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 3,
                 who + ": NA Synco chr8 = latch1 only (3)");
        // Restore uses the N Synco (the 243 quirk): chr8 = latch1|latch3|latch4.
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == 3, who + ": resync runs N Synco");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 11,
                 who + ": N Synco chr8 = 3 | 8");
        // Reset is not installed on 243.
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        check(plan.len == 0, who + ": reset not installed on 243");
        check_snapshot(init, 243, who);
    }
}

void test_143() {
    const std::string who = "H12/TCA01";
    printf("\n--- direct ABI: %s (143) ---\n", who.c_str());
    MapperInit init = create_board(143, who);
    if (!init.ctx) return;
    check(init.cell_count == 0, who + ": no state cells");
    Plan plan;
    power_ok(init, plan, who);
    check(plan.len == 5, who + ": power plan has 5 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             who + ": power setprg16(0x8000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1,
             who + ": power setprg16(0xC000, 1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0, who + ": power setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power read CartBR");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ, 235, 0x4100, 0x5FFF,
             who + ": power read TCA01Read 0x4100-0x5FFF");
    check(write_ok(init, plan, 0x4100, 0x12, who) == 0, who + ": no write handler");
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset plan is empty");
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 0, who + ": 143 installs no restore");
    check_snapshot(init, 143, who);
}

}  // namespace

int main() {
    printf("=== P3 batch 3 worker D migration gate (origH11 / origH12) ===\n");
    test_68();
    check_one_latc_face_dispatch();
    test_tcu_faces();
    test_s8259_faces();
    test_150_and_243();
    test_143();
    printf("\nchecks passed: %d, failed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
