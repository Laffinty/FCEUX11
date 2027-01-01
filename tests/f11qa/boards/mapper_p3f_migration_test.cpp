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
// mapper_p3f_migration_test.cpp -- P3 batch 3 worker B migration gate for
// origH02 (iNES 35 SC-127 + UNIF SSS-NROM-256 board 631),
// origH03 (iNES 15 + UNIF EDU2000 board 632),
// origH04 (iNES 162/163/164; UNIF FS304 shares UNLFS304_Init -> board 162) and
// origH05 (iNES 112).
//
// Direct Rust mapper C ABI leg: create / cells / begin / power / write /
// reset / resync / event / snapshot are called directly and the returned
// plans, cells and snapshot body are asserted against the legacy behaviour.
// The unchanged behavioural fingerprints (captured from legacy before
// migration) live in mapper_b3b_anchor_test.

#include <cstdio>
#include <cstring>
#include <string>

#include "rust/fceux11_rust.h"

namespace {

int g_pass = 0;
int g_fail = 0;

// Bridge-local handler ids (src/mapper_p3f_rust.cpp constexpr uint32_t; the
// Rust side pins the same names and values in boards/h02..h05.rs).
const uint32_t P3F_SC127_WRITE = 232;
const uint32_t P3F_SSSNROM_WRITE = 233;
const uint32_t P3F_M15_WRITE = 234;
const uint32_t P3F_EDU2000_WRITE = 235;
const uint32_t P3F_FS304_WRITE = 236;
const uint32_t P3F_M163_WRITE = 237;
const uint32_t P3F_M164_WRITE = 238;
const uint32_t P3F_M112_WRITE = 239;
const uint32_t P3F_SC127_PROT_READ = 240;
const uint32_t P3F_SSSNROM_READ = 241;
const uint32_t P3F_M163_READ = 242;

// Legacy PRG chip the WRAM sits on (chip 0x10).
const uint32_t CHIP_WRAM = 0x10;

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

MapperInit create_board(uint32_t board, uint32_t mapper_number,
                        const std::string& who) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = mapper_number;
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

uint16_t cell_u16(const MapperInit& init, uint32_t cell, uint32_t off) {
    if (!init.cells || cell >= init.cell_count || !init.cells[cell].ptr ||
        off + 2 > init.cells[cell].len) {
        return 0xEEEE;
    }
    const uint8_t* p = init.cells[cell].ptr + off;
    return static_cast<uint16_t>(p[0]) |
           static_cast<uint16_t>(static_cast<uint16_t>(p[1]) << 8);
}

void check_cell_u16(const MapperInit& init, uint32_t cell, uint32_t off,
                    uint16_t want, const std::string& what) {
    const uint16_t got = cell_u16(init, cell, off);
    if (got != want) {
        printf("      cell[%u] u16 @%u got 0x%04x, want 0x%04x\n",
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

void write_bus(const MapperInit& init, Plan& plan, uint32_t addr, uint8_t val,
               uint8_t bus, const std::string& what) {
    check(fceux11_mapper_write(init.ctx, addr, val, bus, &plan) == 0,
          what + " write rc");
}

void hblank(const MapperInit& init, Plan& plan, uint32_t scanline,
            const std::string& what) {
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0,
                               scanline, &plan) == 0,
          what + " event rc");
}

// ---------------------------------------------------------------------------
// 35: SC-127 (UNLSC127_Init)
// ---------------------------------------------------------------------------
void test_sc127() {
    const std::string who = "H02/SC-127";
    printf("\n--- direct ABI: %s (35) ---\n", who.c_str());
    MapperInit init = create_board(35, 35, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "REGS", "CHRS", "IRQc", "IRQa"};
    const uint32_t lens[] = {8192, 8, 8, 2, 2};
    check_cells(init, tags, lens, 5, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 20, who + ": power plan has 20 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(wram,0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             who + ": power setprg8(0x8000,reg0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0,
             who + ": power setprg8(0xA000,reg1)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0,
             who + ": power setprg8(0xC000,reg2)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
             who + ": power setprg8(0xE000,~0)");
    for (uint32_t i = 0; i < 8; ++i) {
        check_op(plan, 5 + i, FCEUX11_MAPPER_OP_SETCHR1, 0, i << 10, 0,
                 who + ": power setchr1 page");
    }
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(reg3^1)");
    check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_READ,
             static_cast<uint8_t>(P3F_SC127_PROT_READ), 0x5800, 0x5800,
             who + ": power install PROT_READ at $5800");
    check_op(plan, 15, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power install CartBR read 0x6000-0x7FFF");
    check_op(plan, 16, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power install CartBW write 0x6000-0x7FFF");
    check_op(plan, 17, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power install CartBR read 0x8000-0xFFFF");
    check_op(plan, 18, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_SC127_WRITE), 0x8000, 0xFFFF,
             who + ": power install SC127 write");
    check_op(plan, 19, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");

    // $8000 -> REGS[0] + full Sync (14 ops).
    write_ok(init, plan, 0x8000, 0x2A, who + ": $8000");
    check(plan.len == 14, who + ": $8000 plan = Sync (14 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": $8000 setprg8r");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x2A,
             who + ": $8000 setprg8(0x8000,0x2A)");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $8000 setmirror(1)");
    check_cell_u8(init, 1, 0, 0x2A, who + ": REGS[0] = 0x2A");

    // $9007 -> CHRS[7] + Sync.
    write_ok(init, plan, 0x9007, 0x28, who + ": $9007");
    check(plan.len == 14, who + ": $9007 plan = Sync (14 ops)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x28,
             who + ": $9007 setchr1(0x1C00,0x28)");
    check_cell_u8(init, 2, 7, 0x28, who + ": CHRS[7] = 0x28");

    // $D001 -> REGS[3]; mirror = reg3 ^ 1.
    write_ok(init, plan, 0xD001, 0x01, who + ": $D001=1");
    check(plan.len == 14, who + ": $D001 plan = Sync (14 ops)");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $D001=1 setmirror(0)");
    check_cell_u8(init, 1, 3, 1, who + ": REGS[3] = 1");
    write_ok(init, plan, 0xD001, 0x00, who + ": $D001=0");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $D001=0 setmirror(1)");

    // Unknown addresses still fall through to Sync.
    write_ok(init, plan, 0x9008, 0x77, who + ": $9008");
    check(plan.len == 14, who + ": $9008 still Syncs");
    write_ok(init, plan, 0xFFFF, 0x55, who + ": $FFFF");
    check(plan.len == 14, who + ": $FFFF still Syncs");

    // $C002 disarms and ends the IRQ line, then Syncs.
    write_ok(init, plan, 0xC002, 0x00, who + ": $C002");
    check(plan.len == 15, who + ": $C002 plan = IrqEnd + Sync (15 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0,
             who + ": $C002 irq end(ext)");
    check_cell_u16(init, 3, 0, 0, who + ": IRQc = 0 after $C002");
    check_cell_u16(init, 4, 0, 0, who + ": IRQa = 0 after $C002");

    // HBlank counter: load 3, arm, count down, fire once.
    write_ok(init, plan, 0xC005, 0x03, who + ": $C005=3");
    check_cell_u16(init, 3, 0, 3, who + ": IRQc = 3 after $C005");
    write_ok(init, plan, 0xC003, 0x01, who + ": $C003=1");
    check_cell_u16(init, 4, 0, 1, who + ": IRQa = 1 after $C003");

    hblank(init, plan, 0, who + ": hb1");
    check(plan.len == 0, who + ": hb1 emits nothing");
    check_cell_u16(init, 3, 0, 2, who + ": IRQc = 2 after hb1");
    hblank(init, plan, 0, who + ": hb2");
    check(plan.len == 0, who + ": hb2 emits nothing");
    check_cell_u16(init, 3, 0, 1, who + ": IRQc = 1 after hb2");
    hblank(init, plan, 0, who + ": hb3");
    check(plan.len == 1, who + ": hb3 emits IrqBegin (1 op)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0,
             who + ": hb3 irq begin(ext)");
    check_cell_u16(init, 3, 0, 0, who + ": IRQc = 0 after fire");
    check_cell_u16(init, 4, 0, 0, who + ": IRQa = 0 after fire");
    hblank(init, plan, 0, who + ": hb4");
    check(plan.len == 0, who + ": hb4 inert after fire");

    // Armed with count 0: fires on the very next HBlank.
    write_ok(init, plan, 0xC005, 0x00, who + ": $C005=0");
    write_ok(init, plan, 0xC003, 0x01, who + ": $C003=1 (count 0)");
    check_cell_u16(init, 4, 0, 1, who + ": IRQa = 1 armed at 0");
    hblank(init, plan, 0, who + ": hb immediate");
    check(plan.len == 1, who + ": hb immediate emits IrqBegin");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0,
             who + ": hb immediate irq begin(ext)");
    check_cell_u16(init, 4, 0, 0, who + ": IRQa = 0 after immediate fire");

    // Reset clears the IRQ cells and emits no plan; REGS survive.
    write_ok(init, plan, 0xC005, 0x02, who + ": $C005=2");
    write_ok(init, plan, 0xC003, 0x01, who + ": $C003=1 (pre-reset)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no plan (no Sync)");
    check_cell_u16(init, 3, 0, 0, who + ": IRQc = 0 after reset");
    check_cell_u16(init, 4, 0, 0, who + ": IRQa = 0 after reset");
    check_cell_u8(init, 1, 0, 0x2A, who + ": REGS[0] survives reset");

    // Resync replays Sync from the live registers.
    write_ok(init, plan, 0x8000, 0x2A, who + ": $8000=0x2A");
    write_ok(init, plan, 0x8001, 0x1B, who + ": $8001=0x1B");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 14, who + ": resync plan = Sync (14 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": resync setprg8r");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x2A,
             who + ": resync setprg8(0x8000,0x2A)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x1B,
             who + ": resync setprg8(0xA000,0x1B)");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": resync setmirror(1)");

    check_snapshot(init, 35, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 631: SSS-NROM-256 (SSSNROM_Init, UNIF-only)
// ---------------------------------------------------------------------------
void test_famicombox() {
    const std::string who = "H02/SSS-NROM-256";
    printf("\n--- direct ABI: %s (631) ---\n", who.c_str());
    MapperInit init = create_board(631, 631, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "REGS"};
    const uint32_t lens[] = {16384, 8};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             16384u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 16384)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 15, who + ": power plan has 15 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R,
             static_cast<uint8_t>(CHIP_WRAM), 0x0800, 0,
             who + ": power setprg2r(0x0800,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG2R,
             static_cast<uint8_t>(CHIP_WRAM), 0x1000, 1,
             who + ": power setprg2r(0x1000,1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG2R,
             static_cast<uint8_t>(CHIP_WRAM), 0x1800, 2,
             who + ": power setprg2r(0x1800,2)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 1,
             who + ": power setprg8r(0x6000,1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             who + ": power setprg16(0x8000,0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
             who + ": power setprg16(0xC000,~0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x0800, 0x1FFF,
             who + ": power CartBR read 0x0800-0x1FFF");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x0800, 0x1FFF,
             who + ": power CartBW write 0x0800-0x1FFF");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ,
             static_cast<uint8_t>(P3F_SSSNROM_READ), 0x5000, 0x5FFF,
             who + ": power install SSSNROM read 0x5000-0x5FFF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_SSSNROM_WRITE), 0x5000, 0x5FFF,
             who + ": power install SSSNROM write 0x5000-0x5FFF");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power CartBR read 0x6000-0x7FFF");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power CartBR read 0x8000-0xFFFF");
    check_op(plan, 14, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 16, 0x6000,
             who + ": power cheat_ram(16 pages @0x6000)");
    check_cell_u8(init, 1, 0, 0x00, who + ": REGS[0] = 0 after power");
    check_cell_u8(init, 1, 7, 0xFF, who + ": REGS[7] = 0xFF after power");

    // The $5000-$5FFF write handler is a no-op.
    write_ok(init, plan, 0x5000, 0x12, who + ": $5000");
    check(plan.len == 0, who + ": $5000 emits nothing");
    write_ok(init, plan, 0x5FFF, 0x34, who + ": $5FFF");
    check(plan.len == 0, who + ": $5FFF emits nothing");
    write_ok(init, plan, 0x7FFF, 0x66, who + ": $7FFF");
    check(plan.len == 0, who + ": $7FFF emits nothing");

    // Read side effect lives in the bridge: model it by seeding REGS.
    init.cells[1].ptr[0] = 0xFF;
    init.cells[1].ptr[1] = 0x11;
    init.cells[1].ptr[6] = 0x66;
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no plan");
    check_cell_u8(init, 1, 0, 0xFF, who + ": REGS[0] survives reset");
    check_cell_u8(init, 1, 1, 0x00, who + ": REGS[1] = 0 after reset");
    check_cell_u8(init, 1, 6, 0x00, who + ": REGS[6] = 0 after reset");
    check_cell_u8(init, 1, 7, 0xFF, who + ": REGS[7] survives reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 7, who + ": resync plan = Sync (7 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R,
             static_cast<uint8_t>(CHIP_WRAM), 0x0800, 0,
             who + ": resync setprg2r(0x0800,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": resync setchr8(0)");

    // Hook body is empty: both a HBlank and another event are inert.
    hblank(init, plan, 0, who + ": hblank");
    check(plan.len == 0, who + ": hblank emits nothing");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_PPU_CHR_READ, 0,
                               0, &plan) == 0,
          who + ": chr-read event rc");
    check(plan.len == 0, who + ": chr-read event emits nothing");

    check_snapshot(init, 631, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 15: Mapper 15 (Mapper15_Init)
// ---------------------------------------------------------------------------
void test_m15() {
    const std::string who = "H03/M15";
    printf("\n--- direct ABI: %s (15) ---\n", who.c_str());
    MapperInit init = create_board(15, 15, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "AREG", "DREG"};
    const uint32_t lens[] = {8192, 2, 1};
    check_cells(init, tags, lens, 3, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 12, who + ": power plan has 12 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power CartBR read 0x6000-0x7FFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_M15_WRITE), 0x8000, 0xFFFF,
             who + ": power install M15 write");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power CartBR read 0x8000-0xFFFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": power setmirror(1)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             who + ": power setprg8(0x8000,0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 1,
             who + ": power setprg8(0xA000,1)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 2,
             who + ": power setprg8(0xC000,2)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 3,
             who + ": power setprg8(0xE000,3)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_cell_u16(init, 1, 0, 0x8000, who + ": AREG = 0x8000 after power");
    check_cell_u8(init, 2, 0, 0, who + ": DREG = 0 after power");

    // Mode 0 (latchea & 3 == 0): four PRG8 pages from (V<<1) + i.
    write_ok(init, plan, 0x8000, 0x15, who + ": $8000 mode 0");
    check(plan.len == 7, who + ": mode 0 plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE, 0, 0x2000,
             1, who + ": mode 0 chr mapping writable=1");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": mode 0 setmirror(1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x2A,
             who + ": mode 0 setprg8(0x8000,0x2A)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x2B,
             who + ": mode 0 setprg8(0xA000,0x2B)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x2C,
             who + ": mode 0 setprg8(0xC000,0x2C)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0x2D,
             who + ": mode 0 setprg8(0xE000,0x2D)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": mode 0 setchr8(0)");
    check_cell_u16(init, 1, 0, 0x8000, who + ": AREG = 0x8000 (mode 0)");
    check_cell_u8(init, 2, 0, 0x15, who + ": DREG = 0x15 (mode 0)");

    // Mode 1 (latchea & 3 == 1, bit 1 clear): upper two pages get | 7.
    write_ok(init, plan, 0x8001, 0x2A, who + ": $8001 mode 1");
    check(plan.len == 7, who + ": mode 1 plan has 7 ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x54,
             who + ": mode 1 setprg8(0x8000,0x54)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x55,
             who + ": mode 1 setprg8(0xA000,0x55)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x5E,
             who + ": mode 1 setprg8(0xC000,0x5E)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0x5F,
             who + ": mode 1 setprg8(0xE000,0x5F)");
    check_cell_u16(init, 1, 0, 0x8001, who + ": AREG = 0x8001");
    check_cell_u8(init, 2, 0, 0x2A, who + ": DREG = 0x2A");

    // Mode 3 (latchea & 3 == 3): CHR writes protected, upper two keep V.
    write_ok(init, plan, 0x8003, 0x2A, who + ": $8003 mode 3");
    check(plan.len == 7, who + ": mode 3 plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE, 0, 0x2000,
             0, who + ": mode 3 chr mapping writable=0");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x54,
             who + ": mode 3 setprg8(0xC000,0x54)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0x55,
             who + ": mode 3 setprg8(0xE000,0x55)");
    check_cell_u16(init, 1, 0, 0x8003, who + ": AREG = 0x8003");
    check_cell_u8(init, 2, 0, 0x2A, who + ": DREG = 0x2A");

    // Mode 2: page = ((latched & 0x3F) << 1) | (latched >> 7) for all four.
    write_ok(init, plan, 0x8002, 0xAA, who + ": $8002 mode 2");
    check(plan.len == 7, who + ": mode 2 plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE, 0, 0x2000,
             1, who + ": mode 2 chr mapping writable=1");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": mode 2 setmirror(1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x55,
             who + ": mode 2 setprg8(0x8000,0x55)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0x55,
             who + ": mode 2 setprg8(0xE000,0x55)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": mode 2 setchr8(0)");
    check_cell_u16(init, 1, 0, 0x8002, who + ": AREG = 0x8002");
    check_cell_u8(init, 2, 0, 0xAA, who + ": DREG = 0xAA");

    // Mirror bit: 0x40 -> ((V >> 6) & 1) ^ 1 = 0.
    write_ok(init, plan, 0x8000, 0x40, who + ": $8000=0x40");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $8000=0x40 setmirror(0)");

    // 0xFFFF stores the whole 16-bit address in AREG.
    write_ok(init, plan, 0xFFFF, 0xBF, who + ": $FFFF=0xBF");
    check_cell_u16(init, 1, 0, 0xFFFF, who + ": AREG = 0xFFFF");
    check_cell_u8(init, 2, 0, 0xBF, who + ": DREG = 0xBF");
    write_ok(init, plan, 0x8003, 0xBF, who + ": $8003=0xBF");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE, 0, 0x2000,
             0, who + ": $8003=0xBF chr mapping writable=0");

    // Reset restores the power latch and Syncs (6 ops, no CHR writable op).
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 6, who + ": reset plan = Sync (6 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": reset setmirror(1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             who + ": reset setprg8(0x8000,0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": reset setchr8(0)");
    check_cell_u16(init, 1, 0, 0x8000, who + ": AREG = 0x8000 after reset");
    check_cell_u8(init, 2, 0, 0, who + ": DREG = 0 after reset");

    // Resync replays Sync from the live latch.
    write_ok(init, plan, 0x8000, 0x2A, who + ": $8000=0x2A post-reset");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 6, who + ": resync plan = Sync (6 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": resync setmirror(1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x54,
             who + ": resync setprg8(0x8000,0x54)");

    check_snapshot(init, 15, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 632: EDU2000 (UNLEDU2000_Init, UNIF-only)
// ---------------------------------------------------------------------------
void test_edu2000() {
    const std::string who = "H03/EDU2000";
    printf("\n--- direct ABI: %s (632) ---\n", who.c_str());
    MapperInit init = create_board(632, 632, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "REG"};
    const uint32_t lens[] = {32768, 1};
    check_cells(init, tags, lens, 2, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             32768u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 32768)");

    // A pre-power write seeds REG; Power clears it.
    write_ok(init, plan, 0x8000, 0x05, who + ": $8000 pre-power");
    check(plan.len == 3, who + ": pre-power write plan = Sync (3 ops)");
    check_cell_u8(init, 1, 0, 0x05, who + ": REG = 5 pre-power");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 8, who + ": power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 2, 0,
             who + ": power setmirror(MI_0=2)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power CartBR read 0x6000-0xFFFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0xFFFF,
             who + ": power CartBW write 0x6000-0xFFFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_EDU2000_WRITE), 0x8000, 0xFFFF,
             who + ": power install EDU2000 write");
    check_op(plan, 4, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 32, 0x6000,
             who + ": power cheat_ram(32 pages @0x6000)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": power setprg32(0x8000,0)");
    check_cell_u8(init, 1, 0, 0, who + ": REG = 0 after power");

    // $C5FF: REG = 0xC5; page = 0xC5 & 0x1F = 5; WRAM bank = 0xC5 >> 6 = 3.
    write_ok(init, plan, 0xC5FF, 0xC5, who + ": $C5FF");
    check(plan.len == 3, who + ": $C5FF plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $C5FF setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 3,
             who + ": $C5FF setprg8r(0x6000,3)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
             who + ": $C5FF setprg32(0x8000,5)");
    check_cell_u8(init, 1, 0, 0xC5, who + ": REG = 0xC5");

    // $8000=0x14: page 0x14, WRAM bank 0; Sync never touches the mirror.
    write_ok(init, plan, 0x8000, 0x14, who + ": $8000");
    check(plan.len == 3, who + ": $8000 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $8000 setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": $8000 setprg8r(0x6000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x14,
             who + ": $8000 setprg32(0x8000,0x14)");
    check_cell_u8(init, 1, 0, 0x14, who + ": REG = 0x14");
    bool touched_mirror = false;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (plan.ops[i].kind == FCEUX11_MAPPER_OP_SETMIRROR) touched_mirror = true;
    }
    check(!touched_mirror, who + ": Sync never touches the mirror");

    // Resync replays Sync: 0x54 -> page 0x14, WRAM bank 1.
    write_ok(init, plan, 0x8000, 0x54, who + ": $8000=0x54");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 3, who + ": resync plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": resync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 1,
             who + ": resync setprg8r(0x6000,1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x14,
             who + ": resync setprg32(0x8000,0x14)");

    // EDU2000 has no Reset callback.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits nothing");

    check_snapshot(init, 632, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 162: FS304 (UNLFS304_Init)
// ---------------------------------------------------------------------------
void test_fs304() {
    const std::string who = "H04/FS304";
    printf("\n--- direct ABI: %s (162) ---\n", who.c_str());
    MapperInit init = create_board(162, 162, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "STB", "TRG", "REGS"};
    const uint32_t lens[] = {8192, 1, 1, 8};
    check_cells(init, tags, lens, 4, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 7, who + ": power plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_FS304_WRITE), 0x5000, 0x5FFF,
             who + ": power install FS304 write 0x5000-0x5FFF");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power CartBR read 0x6000-0xFFFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3,
             who + ": power setprg32(0x8000,3)");
    check_cell_u8(init, 3, 0, 3, who + ": REGS[0] = 3 after power");
    check_cell_u8(init, 3, 1, 0, who + ": REGS[1] = 0 after power");
    check_cell_u8(init, 3, 2, 0, who + ": REGS[2] = 0 after power");
    check_cell_u8(init, 3, 3, 7, who + ": REGS[3] = 7 after power");

    // Sync3 from the power state: (r0 & 0x0F) | ((r2 & 0x0F) << 4) = 3.
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 3, who + ": resync plan = Sync3 (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": resync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": resync setprg8r(0x6000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3,
             who + ": resync setprg32(0x8000,3)");

    // $5400 -> reg[(A >> 8) & 3] = reg[0]; case 7 -> r0 = 5.
    write_ok(init, plan, 0x5400, 0x05, who + ": $5400");
    check(plan.len == 3, who + ": $5400 plan = Sync3 (3 ops)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
             who + ": $5400 setprg32(0x8000,5)");
    check_cell_u8(init, 3, 0, 0x05, who + ": REGS[0] = 5");

    // $5F00 -> reg[3]; case 1|3: (r0 & 0x0C) = 4.
    write_ok(init, plan, 0x5F00, 0x09, who + ": $5F00");
    check(plan.len == 3, who + ": $5F00 plan = Sync3 (3 ops)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 4,
             who + ": $5F00 setprg32(0x8000,4)");
    check_cell_u8(init, 3, 3, 0x09, who + ": REGS[3] = 9");

    // $5FFF -> reg[3] (same masked index).
    write_ok(init, plan, 0x5FFF, 0x0B, who + ": $5FFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 4,
             who + ": $5FFF setprg32(0x8000,4)");
    check_cell_u8(init, 3, 3, 0x0B, who + ": REGS[3] = 0x0B");

    // case 2: (r0 & 0x0C) | (r1 & 2) | ((r2 & 0x0F) << 4).
    write_ok(init, plan, 0x5300, 0x02, who + ": $5300=2");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 4,
             who + ": $5300=2 setprg32(0x8000,4)");
    write_ok(init, plan, 0x5100, 0x02, who + ": $5100=2");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 6,
             who + ": $5100=2 setprg32(0x8000,6)");
    check_cell_u8(init, 3, 1, 2, who + ": REGS[1] = 2");
    write_ok(init, plan, 0x5300, 0x00, who + ": $5300=0");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 6,
             who + ": $5300=0 setprg32(0x8000,6)");

    // case 4|6: (r0 & 0x0E) | ((r1 >> 1) & 1) | ((r2 & 0x0F) << 4).
    write_ok(init, plan, 0x5300, 0x04, who + ": $5300=4");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
             who + ": $5300=4 setprg32(0x8000,5)");
    write_ok(init, plan, 0x5300, 0x06, who + ": $5300=6");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
             who + ": $5300=6 setprg32(0x8000,5)");

    // case 5|7: (r0 & 0x0F) | ((r2 & 0x0F) << 4).
    write_ok(init, plan, 0x5300, 0x05, who + ": $5300=5");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
             who + ": $5300=5 setprg32(0x8000,5)");
    write_ok(init, plan, 0x5300, 0x08, who + ": $5300=8");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 6,
             who + ": $5300=8 setprg32(0x8000,6)");
    check_cell_u8(init, 3, 3, 8, who + ": REGS[3] = 8");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits nothing");

    check_snapshot(init, 162, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 163: Mapper 163 (Mapper163_Init)
// ---------------------------------------------------------------------------
void test_m163() {
    const std::string who = "H04/M163";
    printf("\n--- direct ABI: %s (163) ---\n", who.c_str());
    MapperInit init = create_board(163, 163, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "STB", "TRG", "REGS"};
    const uint32_t lens[] = {8192, 1, 1, 8};
    check_cells(init, tags, lens, 4, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    // Seed a register and the strobe before Power.
    write_ok(init, plan, 0x5200, 0x11, who + ": $5200 pre-power");
    write_bus(init, plan, 0x5101, 0x01, 0, who + ": $5101 pre-power");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 8, who + ": power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_READ,
             static_cast<uint8_t>(P3F_M163_READ), 0x5000, 0x5FFF,
             who + ": power install M163 read 0x5000-0x5FFF");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_M163_WRITE), 0x5000, 0x5FFF,
             who + ": power install M163 write 0x5000-0x5FFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power CartBR read 0x6000-0xFFFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             who + ": power setprg32(0x8000,0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_cell_u8(init, 3, 0, 0, who + ": REGS[0] = 0 after power");
    check_cell_u8(init, 3, 1, 0, who + ": REGS[1] = 0 after power");
    check_cell_u8(init, 3, 2, 0, who + ": REGS[2] = 0 after power");
    check_cell_u8(init, 3, 3, 0, who + ": REGS[3] = 0 after power");
    check_cell_u8(init, 1, 0, 1, who + ": STB = 1 after power");
    check_cell_u8(init, 2, 0, 0, who + ": TRG = 0 after power");

    // $5101 falling edge toggles the trigger; holding 0 or writing 1 does not.
    write_ok(init, plan, 0x5101, 0x00, who + ": $5101=0");
    check(plan.len == 0, who + ": $5101=0 emits nothing");
    check_cell_u8(init, 1, 0, 0, who + ": STB = 0");
    check_cell_u8(init, 2, 0, 1, who + ": TRG = 1 after falling edge");
    write_ok(init, plan, 0x5101, 0x00, who + ": $5101=0 again");
    check(plan.len == 0, who + ": $5101=0 again emits nothing");
    check_cell_u8(init, 2, 0, 1, who + ": TRG held at 1");
    write_ok(init, plan, 0x5101, 0x01, who + ": $5101=1");
    check(plan.len == 0, who + ": $5101=1 emits nothing");
    check_cell_u8(init, 1, 0, 1, who + ": STB = 1");
    check_cell_u8(init, 2, 0, 1, who + ": TRG still 1");
    write_ok(init, plan, 0x5101, 0x00, who + ": $5101=0 toggles back");
    check(plan.len == 0, who + ": second falling edge emits nothing");
    check_cell_u8(init, 2, 0, 0, who + ": TRG = 0");

    // $5200 -> reg[0] + Sync (3 ops): r0=1, r1=0 -> page 0x10.
    write_ok(init, plan, 0x5200, 0x01, who + ": $5200");
    check(plan.len == 3, who + ": $5200 plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": $5200 setprg8r(0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x10,
             who + ": $5200 setprg32(0x8000,0x10)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $5200 setchr8(0)");
    check_cell_u8(init, 3, 0, 1, who + ": REGS[0] = 1");

    // $5000 -> reg[1] + Sync; bit 7 clear and bus_value=1 (scanline < 128)
    // appends a second setchr8(0).
    write_bus(init, plan, 0x5000, 0x02, 1, who + ": $5000 active-scanline");
    check(plan.len == 4, who + ": $5000 bus=1 plan = Sync + setchr8 (4 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": $5000 setprg8r(0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             who + ": $5000 setprg32(0x8000,0x12)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $5000 setchr8(0) #1");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": $5000 setchr8(0) #2");
    check_cell_u8(init, 3, 1, 2, who + ": REGS[1] = 2");

    write_bus(init, plan, 0x5000, 0x02, 0, who + ": $5000 vblank");
    check(plan.len == 3, who + ": $5000 bus=0 plan = Sync only (3 ops)");

    // Resync replays Sync: r0=1, r1=2 -> page 0x12.
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 3, who + ": resync plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": resync setprg8r(0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             who + ": resync setprg32(0x8000,0x12)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": resync setchr8(0)");

    // Bit 7 set: no extra setchr8 even at bus_value=1.
    write_bus(init, plan, 0x5000, 0x82, 1, who + ": $5000=0x82");
    check(plan.len == 3, who + ": $5000=0x82 plan = Sync only (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             who + ": $5000=0x82 setprg32(0x8000,0x12)");
    check_cell_u8(init, 3, 1, 0x82, who + ": REGS[1] = 0x82");

    // $5300 -> reg[2] only, no Sync.
    write_ok(init, plan, 0x5300, 0x04, who + ": $5300");
    check(plan.len == 0, who + ": $5300 emits nothing");
    check_cell_u8(init, 3, 2, 4, who + ": REGS[2] = 4");

    // $5100 V != 6 -> reg[3] + Sync.
    write_ok(init, plan, 0x5100, 0x08, who + ": $5100=8");
    check(plan.len == 3, who + ": $5100=8 plan = Sync (3 ops)");
    check_cell_u8(init, 3, 3, 8, who + ": REGS[3] = 8");

    // $5100 V == 6 -> direct setprg32(0x8000,3), no Sync, reg[3] untouched.
    write_ok(init, plan, 0x5100, 0x06, who + ": $5100=6");
    check(plan.len == 1, who + ": $5100=6 plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3,
             who + ": $5100=6 setprg32(0x8000,3)");
    check_cell_u8(init, 3, 3, 8, who + ": REGS[3] stays 8");

    // Outside the masked windows: nothing.
    write_ok(init, plan, 0x6000, 0xAA, who + ": $6000");
    check(plan.len == 0, who + ": $6000 emits nothing");

    // HBlank hook: bit 7 of reg[1] set -> CHR4 pages by scanline_ref.
    write_bus(init, plan, 0x5000, 0x80, 1, who + ": $5000=0x80");
    check_cell_u8(init, 3, 1, 0x80, who + ": REGS[1] = 0x80");
    hblank(init, plan, 127, who + ": hblank 127");
    check(plan.len == 2, who + ": hblank 127 emits 2 CHR4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x0000, 1,
             who + ": hblank 127 setchr4(0x0000,1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x1000, 1,
             who + ": hblank 127 setchr4(0x1000,1)");
    hblank(init, plan, 239, who + ": hblank 239");
    check(plan.len == 2, who + ": hblank 239 emits 2 CHR4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x0000, 0,
             who + ": hblank 239 setchr4(0x0000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x1000, 0,
             who + ": hblank 239 setchr4(0x1000,0)");
    const uint32_t inert_lines[] = {0, 126, 128, 238, 240};
    for (uint32_t sl : inert_lines) {
        hblank(init, plan, sl, who + ": hblank inert");
        check(plan.len == 0, who + ": hblank inert at scanline");
    }

    // Bit 7 clear: the hook is inert even on 127 / 239.
    write_bus(init, plan, 0x5000, 0x02, 1, who + ": $5000=0x02");
    check_cell_u8(init, 3, 1, 0x02, who + ": REGS[1] = 0x02");
    hblank(init, plan, 127, who + ": hblank 127 bit7 clear");
    check(plan.len == 0, who + ": hblank 127 inert with bit 7 clear");
    hblank(init, plan, 239, who + ": hblank 239 bit7 clear");
    check(plan.len == 0, who + ": hblank 239 inert with bit 7 clear");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits nothing");

    check_snapshot(init, 163, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 164: Mapper 164 (Mapper164_Init)
// ---------------------------------------------------------------------------
void test_m164() {
    const std::string who = "H04/M164";
    printf("\n--- direct ABI: %s (164) ---\n", who.c_str());
    MapperInit init = create_board(164, 164, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "STB", "TRG", "REGS"};
    const uint32_t lens[] = {8192, 1, 1, 8};
    check_cells(init, tags, lens, 4, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 7, who + ": power plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_M164_WRITE), 0x5000, 0x5FFF,
             who + ": power install M164 write 0x5000-0x5FFF");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF,
             who + ": power CartBR read 0x6000-0xFFFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x0F,
             who + ": power setprg32(0x8000,0x0F)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": power setchr8(0)");
    check_cell_u8(init, 3, 0, 0, who + ": REGS[0] = 0 after power");
    check_cell_u8(init, 3, 1, 0xFF, who + ": REGS[1] = 0xFF after power");
    check_cell_u8(init, 3, 2, 0, who + ": REGS[2] = 0 after power");
    check_cell_u8(init, 3, 3, 0, who + ": REGS[3] = 0 after power");

    // $5100 -> reg[0] + Sync; page = (r0 << 4) | (r1 & 0x0F) = 0x2F.
    write_ok(init, plan, 0x5100, 0x02, who + ": $5100");
    check(plan.len == 3, who + ": $5100 plan = Sync (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x2F,
             who + ": $5100 setprg32(0x8000,0x2F)");
    check_cell_u8(init, 3, 0, 2, who + ": REGS[0] = 2");

    // $5000 -> reg[1] + Sync.
    write_ok(init, plan, 0x5000, 0x03, who + ": $5000");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x23,
             who + ": $5000 setprg32(0x8000,0x23)");
    check_cell_u8(init, 3, 1, 3, who + ": REGS[1] = 3");

    // $5200 -> reg[3] + Sync (Sync ignores reg[3]).
    write_ok(init, plan, 0x5200, 0x05, who + ": $5200");
    check(plan.len == 3, who + ": $5200 plan = Sync (3 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x23,
             who + ": $5200 setprg32(0x8000,0x23)");
    check_cell_u8(init, 3, 3, 5, who + ": REGS[3] = 5");

    // $5300 -> reg[2] only, no Sync.
    write_ok(init, plan, 0x5300, 0xAA, who + ": $5300");
    check(plan.len == 0, who + ": $5300 emits nothing");
    check_cell_u8(init, 3, 2, 0xAA, who + ": REGS[2] = 0xAA");

    // Aliases: $5101 / $5500 -> reg[0]; $5400 / $5800 / $5C00 -> reg[1];
    // $5301 -> reg[2].
    write_ok(init, plan, 0x5101, 0x04, who + ": $5101");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x43,
             who + ": $5101 setprg32(0x8000,0x43)");
    check_cell_u8(init, 3, 0, 4, who + ": REGS[0] = 4 (alias)");
    write_ok(init, plan, 0x5500, 0x06, who + ": $5500");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x63,
             who + ": $5500 setprg32(0x8000,0x63)");
    check_cell_u8(init, 3, 0, 6, who + ": REGS[0] = 6 (alias)");
    write_ok(init, plan, 0x5400, 0x07, who + ": $5400");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x67,
             who + ": $5400 setprg32(0x8000,0x67)");
    check_cell_u8(init, 3, 1, 7, who + ": REGS[1] = 7 (alias)");
    write_ok(init, plan, 0x5800, 0x08, who + ": $5800");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x68,
             who + ": $5800 setprg32(0x8000,0x68)");
    write_ok(init, plan, 0x5C00, 0x09, who + ": $5C00");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x69,
             who + ": $5C00 setprg32(0x8000,0x69)");
    check_cell_u8(init, 3, 1, 9, who + ": REGS[1] = 9 (alias)");
    write_ok(init, plan, 0x5301, 0x55, who + ": $5301");
    check(plan.len == 0, who + ": $5301 emits nothing");
    check_cell_u8(init, 3, 2, 0x55, who + ": REGS[2] = 0x55 (alias)");

    // Outside every window: nothing.
    write_ok(init, plan, 0x4FFF, 0xEE, who + ": $4FFF");
    check(plan.len == 0, who + ": $4FFF emits nothing");
    write_ok(init, plan, 0x6000, 0xCC, who + ": $6000");
    check(plan.len == 0, who + ": $6000 emits nothing");

    // reg[0] is shifted as a full integer before OR-ing reg[1] & 0x0F.
    write_ok(init, plan, 0x5100, 0xFF, who + ": $5100=0xFF");
    check_cell_u8(init, 3, 0, 0xFF, who + ": REGS[0] = 0xFF");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFF9,
             who + ": $5100=0xFF setprg32(0x8000,0xFF9)");

    // Resync replays Sync: r0=0xFF, r1=9 -> 0xFF9.
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 3, who + ": resync plan = Sync (3 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": resync setprg8r(0x6000,0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFF9,
             who + ": resync setprg32(0x8000,0xFF9)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             who + ": resync setchr8(0)");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits nothing");
    // HBlank is inert on 164.
    hblank(init, plan, 127, who + ": hblank 127 on 164");
    check(plan.len == 0, who + ": hblank 127 inert on 164");
    hblank(init, plan, 239, who + ": hblank 239 on 164");
    check(plan.len == 0, who + ": hblank 239 inert on 164");

    check_snapshot(init, 164, who);
    fceux11_mapper_close(init.ctx);
}

// ---------------------------------------------------------------------------
// 112: Mapper 112 (Mapper112_Init)
// ---------------------------------------------------------------------------
void test_m112() {
    const std::string who = "H05/M112";
    printf("\n--- direct ABI: %s (112) ---\n", who.c_str());
    MapperInit init = create_board(112, 112, who);
    if (!init.ctx) return;
    const char* tags[] = {"WRAM", "CMD", "MIRR", "BANK", "REGS"};
    const uint32_t lens[] = {8192, 1, 1, 1, 8};
    check_cells(init, tags, lens, 5, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, who + ": begin rc");
    check(plan.len == 1, who + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING,
             static_cast<uint8_t>(CHIP_WRAM), FCEUX11_MAPPER_MEM_CELL_BASE,
             8192u | 0x80000000u,
             who + ": begin setup_prg_mapping(0x10, cell0, 8192)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    check(plan.len == 8, who + ": power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
             who + ": power setprg16(0xC000,~0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R,
             static_cast<uint8_t>(CHIP_WRAM), 0x6000, 0,
             who + ": power setprg8r(0x6000,0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             who + ": power CartBR read 0x8000-0xFFFF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_M112_WRITE), 0x8000, 0xFFFF,
             who + ": power install M112 write 0x8000-0xFFFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             static_cast<uint8_t>(P3F_M112_WRITE), 0x4020, 0x5FFF,
             who + ": power install M112 write 0x4020-0x5FFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             who + ": power CartBR read 0x6000-0x7FFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             who + ": power CartBW write 0x6000-0x7FFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_CHEAT_RAM,
             FCEUX11_MAPPER_MEM_CELL_BASE, 8, 0x6000,
             who + ": power cheat_ram(8 pages @0x6000)");

    // $8000 selects cmd (masked to 3 bits) with no plan.
    write_ok(init, plan, 0x8000, 0x00, who + ": $8000=0");
    check(plan.len == 0, who + ": $8000 emits nothing");
    check_cell_u8(init, 1, 0, 0, who + ": CMD = 0");

    // $A000 writes reg[cmd] and Syncs: 9 ops.
    write_ok(init, plan, 0xA000, 0x11, who + ": $A000=0x11");
    check(plan.len == 9, who + ": $A000 plan = Sync (9 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": Sync setmirror(1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11,
             who + ": Sync setprg8(0x8000,0x11)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0,
             who + ": Sync setprg8(0xA000,0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             who + ": Sync setchr2(0x0000,0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 0,
             who + ": Sync setchr2(0x0800,0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0,
             who + ": Sync setchr1(0x1000,0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0,
             who + ": Sync setchr1(0x1400,0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0,
             who + ": Sync setchr1(0x1800,0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0,
             who + ": Sync setchr1(0x1C00,0)");
    check_cell_u8(init, 4, 0, 0x11, who + ": REGS[0] = 0x11");

    // cmd 1 -> reg[1]; the $A000 page slot follows the selected register.
    write_ok(init, plan, 0x8000, 0x01, who + ": $8000=1");
    write_ok(init, plan, 0xA000, 0x22, who + ": $A000=0x22");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22,
             who + ": cmd 1 setprg8(0xA000,0x22)");
    check_cell_u8(init, 4, 1, 0x22, who + ": REGS[1] = 0x22");

    // cmd 2 / 3 -> the two 2 KiB CHR registers (reg >> 1).
    write_ok(init, plan, 0x8000, 0x02, who + ": $8000=2");
    write_ok(init, plan, 0xA000, 0x07, who + ": $A000=0x07");
    check_cell_u8(init, 4, 2, 0x07, who + ": REGS[2] = 0x07");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 3,
             who + ": cmd 2 setchr2(0x0000,3)");
    write_ok(init, plan, 0x8000, 0x03, who + ": $8000=3");
    write_ok(init, plan, 0xA000, 0x0D, who + ": $A000=0x0D");
    check_cell_u8(init, 4, 3, 0x0D, who + ": REGS[3] = 0x0D");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 6,
             who + ": cmd 3 setchr2(0x0800,6)");

    // cmd 4..7 -> the four 1 KiB CHR registers.
    write_ok(init, plan, 0x8000, 0x04, who + ": $8000=4");
    write_ok(init, plan, 0xA000, 0x15, who + ": $A000=0x15");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0x15,
             who + ": cmd 4 setchr1(0x1000,0x15)");
    write_ok(init, plan, 0x8000, 0x05, who + ": $8000=5");
    write_ok(init, plan, 0xA000, 0x26, who + ": $A000=0x26");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0x26,
             who + ": cmd 5 setchr1(0x1400,0x26)");
    write_ok(init, plan, 0x8000, 0x06, who + ": $8000=6");
    write_ok(init, plan, 0xA000, 0x37, who + ": $A000=0x37");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0x37,
             who + ": cmd 6 setchr1(0x1800,0x37)");
    write_ok(init, plan, 0x8000, 0x07, who + ": $8000=7");
    write_ok(init, plan, 0xA000, 0x48, who + ": $A000=0x48");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x48,
             who + ": cmd 7 setchr1(0x1C00,0x48)");

    // cmd is masked with 7: 0x08 -> 0, 0x0F -> 7.
    write_ok(init, plan, 0x8000, 0x08, who + ": $8000=8");
    check(plan.len == 0, who + ": $8000=8 emits nothing");
    check_cell_u8(init, 1, 0, 0, who + ": CMD = 0 (masked)");
    write_ok(init, plan, 0x8000, 0x0F, who + ": $8000=0x0F");
    check_cell_u8(init, 1, 0, 7, who + ": CMD = 7 (masked)");
    write_ok(init, plan, 0xA000, 0x50, who + ": $A000=0x50");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x50,
             who + ": masked cmd 7 setchr1(0x1C00,0x50)");

    // $C000 sets bank: 0xFF lifts all four 1 KiB pages by 0x100.
    write_ok(init, plan, 0xC000, 0xFF, who + ": $C000=0xFF");
    check(plan.len == 9, who + ": $C000 plan = Sync (9 ops)");
    check_cell_u8(init, 3, 0, 0xFF, who + ": BANK = 0xFF");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $C000 setmirror(1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11,
             who + ": $C000 setprg8(0x8000,0x11)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22,
             who + ": $C000 setprg8(0xA000,0x22)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 3,
             who + ": $C000 setchr2(0x0000,3)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 6,
             who + ": $C000 setchr2(0x0800,6)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0x115,
             who + ": $C000 setchr1(0x1000,0x115)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0x126,
             who + ": $C000 setchr1(0x1400,0x126)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0x137,
             who + ": $C000 setchr1(0x1800,0x137)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x150,
             who + ": $C000 setchr1(0x1C00,0x150)");

    // bank 0 clears the high bits again.
    write_ok(init, plan, 0xC000, 0x00, who + ": $C000=0");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0x15,
             who + ": bank 0 setchr1(0x1000,0x15)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x50,
             who + ": bank 0 setchr1(0x1C00,0x50)");

    // bank 0x50 sets bits 0x10 and 0x40 only.
    write_ok(init, plan, 0xC000, 0x50, who + ": $C000=0x50");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0x115,
             who + ": bank 0x50 setchr1(0x1000,0x115)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0x26,
             who + ": bank 0x50 setchr1(0x1400,0x26)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0x137,
             who + ": bank 0x50 setchr1(0x1800,0x137)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0x50,
             who + ": bank 0x50 setchr1(0x1C00,0x50)");

    // $E000 sets mirror (masked to 1 bit) and Syncs.
    write_ok(init, plan, 0xE000, 0x01, who + ": $E000=1");
    check_cell_u8(init, 2, 0, 1, who + ": MIRR = 1");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $E000=1 setmirror(0)");
    write_ok(init, plan, 0xE000, 0x00, who + ": $E000=0");
    check_cell_u8(init, 2, 0, 0, who + ": MIRR = 0");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             who + ": $E000=0 setmirror(1)");
    write_ok(init, plan, 0xE000, 0xFF, who + ": $E000=0xFF");
    check_cell_u8(init, 2, 0, 1, who + ": MIRR = 1 (masked)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": $E000=0xFF setmirror(0)");

    // Only the four exact addresses act; everything else is a no-op.
    write_ok(init, plan, 0x8000, 0x04, who + ": $8000=4");
    write_ok(init, plan, 0xA000, 0x20, who + ": $A000=0x20");
    const uint32_t noop_addrs[] = {0x8001, 0xA001, 0xC001, 0xE001, 0x4020,
                                   0x4021, 0x5000, 0x5FFF, 0x6000, 0x7FFF,
                                   0xFFFF};
    for (uint32_t addr : noop_addrs) {
        write_ok(init, plan, addr, 0x99, who + ": noop addr");
        check(plan.len == 0, who + ": noop addr emits nothing");
    }
    check_cell_u8(init, 1, 0, 4, who + ": CMD unchanged by no-ops");
    check_cell_u8(init, 2, 0, 1, who + ": MIRR unchanged by no-ops");
    check_cell_u8(init, 3, 0, 0x50, who + ": BANK unchanged by no-ops");
    check_cell_u8(init, 4, 0, 0x11, who + ": REGS[0] unchanged by no-ops");
    check_cell_u8(init, 4, 4, 0x20, who + ": REGS[4] unchanged by no-ops");

    // Resync replays Sync: cmd 4 -> reg[4]=0x15; bank 0x10 -> page 0x115.
    // MIRR is still 1 here (from the $E000=0xFF write above), so Sync emits
    // setmirror(MIRR ^ 1) = setmirror(0).
    write_ok(init, plan, 0x8000, 0x04, who + ": $8000=4 (resync)");
    write_ok(init, plan, 0xA000, 0x15, who + ": $A000=0x15 (resync)");
    write_ok(init, plan, 0xC000, 0x10, who + ": $C000=0x10 (resync)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 9, who + ": resync plan = Sync (9 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             who + ": resync setmirror(0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0x115,
             who + ": resync setchr1(0x1000,0x115)");

    // Mapper 112 has no Reset callback.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits nothing");

    check_snapshot(init, 112, who);
    fceux11_mapper_close(init.ctx);

    // Second instance: Power leaves cmd / mirror / regs untouched and only
    // clears bank; Power does not Sync.
    printf("\n--- direct ABI: %s (112, power preservation) ---\n", who.c_str());
    MapperInit init2 = create_board(112, 112, who + "/power");
    if (!init2.ctx) return;
    write_ok(init2, plan, 0x8000, 0x02, who + ": pre-power $8000=2");
    write_ok(init2, plan, 0xE000, 0x01, who + ": pre-power $E000=1");
    write_ok(init2, plan, 0xA000, 0x07, who + ": pre-power $A000=0x07");
    check_cell_u8(init2, 1, 0, 2, who + ": CMD = 2 pre-power");
    check_cell_u8(init2, 2, 0, 1, who + ": MIRR = 1 pre-power");
    check_cell_u8(init2, 4, 2, 7, who + ": REGS[2] = 7 pre-power");
    check(fceux11_mapper_power(init2.ctx, &plan) == 0,
          who + ": second power rc");
    check(plan.len == 8, who + ": second power plan has 8 ops");
    bool power_touched_mirror = false;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (plan.ops[i].kind == FCEUX11_MAPPER_OP_SETMIRROR) {
            power_touched_mirror = true;
        }
    }
    check(!power_touched_mirror, who + ": power does not Sync");
    check_cell_u8(init2, 3, 0, 0, who + ": BANK = 0 after power");
    check_cell_u8(init2, 1, 0, 2, who + ": CMD survives power");
    check_cell_u8(init2, 2, 0, 1, who + ": MIRR survives power");
    check_cell_u8(init2, 4, 2, 7, who + ": REGS survive power");
    fceux11_mapper_close(init2.ctx);
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper P3 batch 3 worker B migration: "
           "origH02 (35/631) + origH03 (15/632) + "
           "origH04 (162/163/164) + origH05 (112) ===\n");
    test_sc127();
    test_famicombox();
    test_m15();
    test_edu2000();
    test_fs304();
    test_m163();
    test_m164();
    test_m112();
    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
