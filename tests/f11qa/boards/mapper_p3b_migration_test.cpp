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
// mapper_p3b_migration_test.cpp -- P3 batch 2 worker B direct Rust mapper
// C ABI gate for origF11 (current generator F09): boards 28 / 132 (+ UNIF
// 22211) / 172 / 173 / 216 / 225 / 255 / 228.
//
// The behavioural fingerprints live in mapper_p3b_anchor_test; this file
// pins the Rust state machine contract directly: cell layout (legacy SFORMAT
// order and tags), Power/Reset/Resync plans, every write branch, the
// correct handler ids (186..=199) and the 16-byte snapshot body.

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
    } else {
        ++g_fail;
        printf("FAIL: %s\n", what.c_str());
    }
}

struct OpWant {
    uint8_t kind;
    uint8_t aux;
    uint32_t a;
    uint32_t b;
};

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

void check_plan(const Plan& plan, const OpWant* want, uint32_t n,
                const std::string& label) {
    if (plan.len != n) {
        printf("      %s: plan.len=%u want %u\n", label.c_str(),
               static_cast<unsigned>(plan.len), static_cast<unsigned>(n));
        check(false, label + ": plan length");
        return;
    }
    for (uint32_t i = 0; i < n; ++i) {
        check_op(plan, i, want[i].kind, want[i].aux, want[i].a, want[i].b,
                 label + ": op[" + std::to_string(i) + "]");
    }
}

bool create_board(uint32_t board, MapperInit& init) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = board;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    s.prg_kb = 2048;
    s.chr_kb = 1024;
    std::memset(&init, 0, sizeof(init));
    return fceux11_mapper_create(&s, &init) == 0 && init.ctx != nullptr;
}

void check_cells(const MapperInit& init, const char* const* tags,
                 const uint32_t* lens, uint32_t count,
                 const std::string& who) {
    check(init.cell_count == count, who + ": cell count");
    if (init.cell_count != count || !init.cells) return;
    for (uint32_t i = 0; i < count; ++i) {
        check(init.cells[i].tag && std::strcmp(init.cells[i].tag, tags[i]) == 0,
              who + ": cell tag " + tags[i]);
        check(init.cells[i].len == lens[i], who + ": cell len " + tags[i]);
    }
}

const MapperCell* find_cell(const MapperInit& init, const char* tag) {
    if (!init.cells) return nullptr;
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        if (init.cells[i].tag && std::strcmp(init.cells[i].tag, tag) == 0) {
            return &init.cells[i];
        }
    }
    return nullptr;
}

uint8_t cell_u8(const MapperInit& init, const char* tag, const std::string& who) {
    const MapperCell* c = find_cell(init, tag);
    if (!c || !c->ptr || c->len < 1) {
        check(false, who + ": cell " + tag + " missing");
        return 0xFF;
    }
    return *c->ptr;
}

uint16_t cell_u16(const MapperInit& init, const char* tag, const std::string& who) {
    const MapperCell* c = find_cell(init, tag);
    if (!c || !c->ptr || c->len < 2) {
        check(false, who + ": cell " + tag + " missing");
        return 0xFFFF;
    }
    return static_cast<uint16_t>(c->ptr[0]) |
           static_cast<uint16_t>(static_cast<uint16_t>(c->ptr[1]) << 8);
}

void check_cell_u8(const MapperInit& init, const char* tag, uint8_t want,
                   const std::string& what) {
    const uint8_t got = cell_u8(init, tag, what);
    if (got != want) {
        printf("      %s: cell %s = 0x%02x want 0x%02x\n", what.c_str(), tag,
               static_cast<unsigned>(got), static_cast<unsigned>(want));
    }
    check(got == want, what);
}

void check_snapshot(MapperCtx* ctx, uint32_t board, const std::string& who) {
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(ctx, snap, sizeof(snap));
    check(n == 16, who + ": snapshot length is 16");
    if (n != 16) return;
    const uint32_t m = static_cast<uint32_t>(snap[0]) |
                       (static_cast<uint32_t>(snap[1]) << 8) |
                       (static_cast<uint32_t>(snap[2]) << 16) |
                       (static_cast<uint32_t>(snap[3]) << 24);
    check(m == board, who + ": snapshot mapper_number");
}

// ---------------------------------------------------------------------------
// origF11 (boards 28 / 132 / 172 / 173 / 216 / 225 / 255 / 228)
// ---------------------------------------------------------------------------

void abi_check_f11_m28() {
    printf("\n--- direct ABI: origF11 / board 28 ---\n");
    const std::string who = "F11/28";
    MapperInit init;
    check(create_board(28, init), who + ": create rc");
    if (!init.ctx) return;
    const char* tags[] = {"REG", "CHR", "PRG", "MODE", "OUTR"};
    const uint32_t lens[] = {1, 1, 1, 1, 1};
    check_cells(init, tags, lens, 5, who);

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP, 0x5000, 0x5FFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x7E},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x7F},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, pw, 8, who + " power");
    check_cell_u8(init, "OUTR", 63, who + " power: OUTR = 63");
    check_cell_u8(init, "PRG", 15, who + " power: PRG = 15");
    check_cell_u8(init, "REG", 0, who + " power: REG = 0");

    // $5000 write: EXP register only, no ops.
    check(fceux11_mapper_write(init.ctx, 0x5000, 0x01, 0, &plan) == 0,
          who + ": write $5000 rc");
    check(plan.len == 0, who + ": EXP write emits no ops");
    check_cell_u8(init, "REG", 1, who + ": REG = 01");

    // reg = 0x01, value 0x1F: prg = 15, mirror bit0 = 1 (mode bit1 clear)
    // -> MI_1 (3), Sync mode&3C = 0x10: outb 0x7E, prglo 0x7E, prghi 0x7F.
    check(fceux11_mapper_write(init.ctx, 0x8000, 0x1F, 0, &plan) == 0,
          who + ": write $8000 (reg 01) rc");
    const OpWant w1[] = {
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 3, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x7E},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x7F},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, w1, 4, who + " write $8000 (reg 01)");
    check_cell_u8(init, "PRG", 15, who + ": PRG = 15");
    check_cell_u8(init, "MODE", 1, who + ": MODE = 01");

    // reg = 0x80: mode = 0x3F -> SyncMirror mode&3 = 3 -> MI_H (0);
    // Sync mode&3C = 0x3C top-fixed: prglo = (0x7E & ~14) | (15)
    // = 0x70 | 0x0F = 0x7F, prghi = 0x7F | 1 = 0x7F.
    check(fceux11_mapper_write(init.ctx, 0x5000, 0x80, 0, &plan) == 0,
          who + ": write $5000 (EXP 80) rc");
    check(fceux11_mapper_write(init.ctx, 0x8000, 0x3F, 0, &plan) == 0,
          who + ": write $8000 (reg 80) rc");
    const OpWant w2[] = {
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x7F},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x7F},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, w2, 4, who + " write $8000 (reg 80)");
    check_cell_u8(init, "MODE", 0x3F, who + ": MODE = 3F");

    // reg = 0x81: outer = 0x22 -> outb 0x44, Sync top-fixed with prg 15.
    check(fceux11_mapper_write(init.ctx, 0x5000, 0x81, 0, &plan) == 0,
          who + ": write $5000 (EXP 81) rc");
    check(fceux11_mapper_write(init.ctx, 0x8000, 0x22, 0, &plan) == 0,
          who + ": write $8000 (reg 81) rc");
    const OpWant w3[] = {
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x4F},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x45},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, w3, 3, who + " write $8000 (reg 81)");
    check_cell_u8(init, "OUTR", 0x22, who + ": OUTR = 22");

    // Reset: outer = 63, prg = 15, Sync (mode kept at 0x3F, chr 0).
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    const OpWant rs[] = {
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x7F},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x7F},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, rs, 3, who + " reset");
    check_cell_u8(init, "OUTR", 63, who + ": reset OUTR = 63");
    check_cell_u8(init, "PRG", 15, who + ": reset PRG = 15");

    // Resync = Sync only (no mirror op).
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check_plan(plan, rs, 3, who + " resync");
    check_snapshot(init.ctx, 28, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f11_m132_family() {
    printf("\n--- direct ABI: origF11 / boards 132, 172, 173 ---\n");
    const char* tags[] = {"REGS", "CMD"};
    const uint32_t lens[] = {4, 1};

    {
        const std::string who = "F11/132";
        MapperInit init;
        check(create_board(132, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO, 0x4100, 0x4100},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO, 0x4100, 0x4103},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI, 0x8000, 0xFFFF},
        };
        check_plan(plan, pw, 6, who + " power");
        // Low write only stores REGS[2].
        check(fceux11_mapper_write(init.ctx, 0x4102, 0x0E, 0, &plan) == 0,
              who + ": write $4102 rc");
        check(plan.len == 0, who + ": low write emits no ops");
        const MapperCell* regs = find_cell(init, "REGS");
        check(regs && regs->ptr && regs->ptr[2] == 0x0E,
              who + ": REGS[2] = 0E");
        // High write latches CMD and Syncs: prg32 = bit2 of regs[2] = 1,
        // chr8 = regs[2] & 3 = 2.
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x55, 0, &plan) == 0,
              who + ": write $8000 rc");
        const OpWant sy[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 2},
        };
        check_plan(plan, sy, 2, who + " write $8000");
        check_cell_u8(init, "CMD", 0x55, who + ": CMD = 55");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, sy, 2, who + " resync");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        check(plan.len == 0, who + ": reset emits no ops (no legacy Reset)");
        check_snapshot(init.ctx, 132, who);
        fceux11_mapper_close(init.ctx);
    }

    {
        const std::string who = "F11/172";
        MapperInit init;
        check(create_board(172, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        check(fceux11_mapper_write(init.ctx, 0x4102, 0x33, 0, &plan) == 0,
              who + ": write $4102 rc");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x20, 0, &plan) == 0,
              who + ": write $8000 rc");
        // x = cmd ^ regs[2] = 0x20 ^ 0x33 = 0x13:
        // chr = ((x >> 3) & 2) | ((x >> 5) & 1) = 2; prg32 = (0x33 >> 2) & 1 = 0.
        const OpWant sy[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 2},
        };
        check_plan(plan, sy, 2, who + " write $8000");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, sy, 2, who + " resync");
        check_snapshot(init.ctx, 172, who);
        fceux11_mapper_close(init.ctx);
    }

    {
        const std::string who = "F11/173";
        MapperInit init;
        check(create_board(173, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        check(fceux11_mapper_write(init.ctx, 0x4102, 0x0E, 0, &plan) == 0,
              who + ": write $4102 rc");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x00, 0, &plan) == 0,
              who + ": write $8000 rc");
        // 173 is not the 172 scrambled variant: chr = regs[2] & 3 = 2.
        const OpWant sy[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 2},
        };
        check_plan(plan, sy, 2, who + " write $8000");
        check_snapshot(init.ctx, 173, who);
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f11_m216() {
    printf("\n--- direct ABI: origF11 / board 216 ---\n");
    const std::string who = "F11/216";
    MapperInit init;
    check(create_board(216, init), who + ": create rc");
    if (!init.ctx) return;
    const char* tags[] = {"PREG", "CREG"};
    const uint32_t lens[] = {1, 1};
    check_cells(init, tags, lens, 2, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000, 0x5000, 0x5000},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000, 0x5000, 0x5000},
    };
    check_plan(plan, pw, 6, who + " power");
    check(fceux11_mapper_write(init.ctx, 0x5000, 0xAB, 0, &plan) == 0,
          who + ": write $5000 rc");
    check(plan.len == 0, who + ": $5000 write is a no-op");
    // Address-driven: A = 0x8005 -> prg_reg = 1, chr_reg = (5 & 0x0E) >> 1 = 2.
    check(fceux11_mapper_write(init.ctx, 0x8005, 0x00, 0, &plan) == 0,
          who + ": write $8005 rc");
    const OpWant sy[] = {
        {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 2},
    };
    check_plan(plan, sy, 2, who + " write $8005");
    check_cell_u8(init, "PREG", 1, who + ": PREG = 1");
    check_cell_u8(init, "CREG", 2, who + ": CREG = 2");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check_plan(plan, sy, 2, who + " resync");
    check_snapshot(init.ctx, 216, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f11_m225() {
    printf("\n--- direct ABI: origF11 / boards 225, 255 ---\n");
    const char* tags[] = {"PROT", "PRG", "CHR", "MODE", "MIRR"};
    const uint32_t lens[] = {4, 1, 1, 1, 1};

    {
        const std::string who = "F11/225";
        MapperInit init;
        check(create_board(225, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 5, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO, 0x5000, 0x5FFF},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO, 0x5000, 0x5FFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE, 0x8000, 0xFFFF},
        };
        check_plan(plan, pw, 7, who + " power");
        // Low window: only A & 0x800 stores PROT[A & 3] = V & 0x0F.
        check(fceux11_mapper_write(init.ctx, 0x5801, 0x0F, 0, &plan) == 0,
              who + ": write $5801 rc");
        check(plan.len == 0, who + ": low write emits no ops");
        const MapperCell* prot = find_cell(init, "PROT");
        check(prot && prot->ptr && prot->ptr[1] == 0x0F, who + ": PROT[1] = 0F");
        check(fceux11_mapper_write(init.ctx, 0x5000, 0x07, 0, &plan) == 0,
              who + ": write $5000 rc");
        check(prot && prot->ptr && prot->ptr[0] == 0x00,
              who + ": A & 0x800 clear leaves PROT alone");
        // A = 0x9234: bank 0, mirr 0, mode 1, chr 0x34, prg 0x08.
        check(fceux11_mapper_write(init.ctx, 0x9234, 0x00, 0, &plan) == 0,
              who + ": write $9234 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x08},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x08},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0x34},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, w1, 4, who + " write $9234");
        check_cell_u8(init, "PRG", 8, who + ": PRG = 08");
        check_cell_u8(init, "CHR", 0x34, who + ": CHR = 34");
        check_cell_u8(init, "MODE", 1, who + ": MODE = 1");
        check_cell_u8(init, "MIRR", 0, who + ": MIRR = 0");
        // Reset clears prg/mode but keeps chr/mirr/PROT.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0x34},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, rs, 3, who + " reset");
        check_cell_u8(init, "PRG", 0, who + ": reset PRG = 0");
        check_cell_u8(init, "MODE", 0, who + ": reset MODE = 0");
        check(prot && prot->ptr && prot->ptr[1] == 0x0F,
              who + ": reset keeps PROT[1] = 0F");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, rs, 3, who + " resync");
        check_snapshot(init.ctx, 225, who);
        fceux11_mapper_close(init.ctx);
    }

    {
        const std::string who = "F11/255";
        MapperInit init;
        check(create_board(255, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 5, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0 &&
                  plan.len == 7,
              who + ": power (255 shares the 225 variant)");
        check_snapshot(init.ctx, 255, who);
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f11_m228() {
    printf("\n--- direct ABI: origF11 / board 228 ---\n");
    const std::string who = "F11/228";
    MapperInit init;
    check(create_board(228, init), who + ": create rc");
    if (!init.ctx) return;
    const char* tags[] = {"MRAM", "AREG", "VREG"};
    const uint32_t lens[] = {4, 2, 1};
    check_cells(init, tags, lens, 3, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM, 0x5000, 0x5FFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM, 0x5000, 0x5FFF},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE, 0x8000, 0xFFFF},
    };
    check_plan(plan, pw, 8, who + " power");
    check_cell_u8(init, "AREG", 0x00, who + ": power AREG low = 00");
    const MapperCell* areg = find_cell(init, "AREG");
    check(areg && areg->ptr && areg->ptr[0] == 0x00 && areg->ptr[1] == 0x80,
          who + ": power AREG = 0x8000 LE");

    check(fceux11_mapper_write(init.ctx, 0x5001, 0x0A, 0, &plan) == 0,
          who + ": write $5001 rc");
    check(plan.len == 0, who + ": RAM write emits no ops");
    const MapperCell* mram = find_cell(init, "MRAM");
    check(mram && mram->ptr && mram->ptr[1] == 0x0A, who + ": MRAM[1] = 0A");

    // A = 0x8123: page = 2 -> prgl = 4, prgh = 4, mirror = 1,
    // chr8 = (3 & 3) | ((3 & 0xF) << 2) = 15.
    check(fceux11_mapper_write(init.ctx, 0x8123, 0x03, 0, &plan) == 0,
          who + ": write $8123 rc");
    const OpWant w1[] = {
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 4},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 4},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 15},
    };
    check_plan(plan, w1, 4, who + " write $8123");
    const uint16_t areg_now = cell_u16(init, "AREG", who);
    if (areg_now != 0x8123) {
        printf("      AREG = 0x%04x want 0x8123\n", static_cast<unsigned>(areg_now));
    }
    check(areg_now == 0x8123, who + ": AREG = 0x8123 LE");
    check_cell_u8(init, "VREG", 3, who + ": VREG = 3");
    check(mram && mram->ptr && mram->ptr[1] == 0x0A, who + ": MRAM[1] persists");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check_plan(plan, w1, 4, who + " resync");

    // Reset: AREG = 0x8000, VREG = 0, MRAM zeroed.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    const OpWant rs[] = {
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1},
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
    };
    check_plan(plan, rs, 4, who + " reset");
    check(cell_u16(init, "AREG", who) == 0x8000, who + ": reset AREG = 0x8000");
    check_cell_u8(init, "VREG", 0, who + ": reset VREG = 0");
    check(mram && mram->ptr && mram->ptr[0] == 0 && mram->ptr[1] == 0 &&
              mram->ptr[2] == 0 && mram->ptr[3] == 0,
          who + ": reset clears MRAM");
    check_snapshot(init.ctx, 228, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f11() {
    abi_check_f11_m28();
    abi_check_f11_m132_family();
    abi_check_f11_m216();
    abi_check_f11_m225();
    abi_check_f11_m228();
}

// ---------------------------------------------------------------------------
// origF12 (boards 31 / 235 / 605 (UNIF 8157) / 606 / 607 (UNIF 70in1 / B))
// ---------------------------------------------------------------------------

bool create_board_ex(uint32_t board, uint32_t prg_kb, uint8_t split_prg_chip,
                     MapperInit& init) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = board;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    s.prg_kb = prg_kb;
    s.chr_kb = 1024;
    s.split_prg_chip = split_prg_chip;
    std::memset(&init, 0, sizeof(init));
    return fceux11_mapper_create(&s, &init) == 0 && init.ctx != nullptr;
}

void abi_check_f12_m31() {
    printf("\n--- direct ABI: origF12 / board 31 ---\n");
    const std::string who = "F12/31";
    MapperInit init;
    check(create_board(31, init), who + ": create rc");
    if (!init.ctx) return;
    const char* tags[] = {"REGS"};
    const uint32_t lens[] = {8};
    check_cells(init, tags, lens, 1, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x9000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xD000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xE000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xF000, 0xFF},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE, 0x5000, 0x5FFF},
    };
    check_plan(plan, pw, 11, who + " power");
    const MapperCell* regs = find_cell(init, "REGS");
    check(regs && regs->ptr && regs->ptr[7] == 0xFF, who + ": power REGS[7] = FF");

    check(fceux11_mapper_write(init.ctx, 0x5003, 0x22, 0, &plan) == 0,
          who + ": write $5003 rc");
    const OpWant w1[] = {
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x9000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB000, 0x22},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xD000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xE000, 0},
        {FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xF000, 0xFF},
    };
    check_plan(plan, w1, 8, who + " write $5003");
    check(regs && regs->ptr && regs->ptr[3] == 0x22, who + ": REGS[3] = 22");

    // Outside the $5000-$5FFF window the Rust side emits nothing.
    check(fceux11_mapper_write(init.ctx, 0x6000, 0x77, 0, &plan) == 0,
          who + ": write $6000 rc");
    check(plan.len == 0, who + ": write $6000 emits no ops");
    check(regs && regs->ptr && regs->ptr[0] == 0x00, who + ": $6000 leaves REGS[0]");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no ops (no legacy Reset)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check_plan(plan, w1, 8, who + " resync");
    check_snapshot(init.ctx, 31, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f12_m235() {
    printf("\n--- direct ABI: origF12 / board 235 ---\n");
    const char* tags[] = {"CREG", "OB", "UROM", "UDTA"};
    const uint32_t lens[] = {2, 1, 1, 1};
    {
        const std::string who = "F12/235";
        MapperInit init;
        check(create_board(235, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 4, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        };
        check_plan(plan, pw, 5, who + " power");
        check_cell_u8(init, "OB", 0, who + ": power OB = 0");

        // A = 0x8C00: bank 0, cmdreg & 0x400 -> mirror MI_0, cmdreg & 0x800
        // -> p = 0, both halves set to 0; unromData = V = 0x05.
        check(fceux11_mapper_write(init.ctx, 0x8C00, 0x05, 0, &plan) == 0,
              who + ": write $8C00 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 2, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0},
        };
        check_plan(plan, w1, 3, who + " write $8C00");
        check(cell_u16(init, "CREG", who) == 0x8C00, who + ": CREG = 0x8C00");
        check_cell_u8(init, "UDTA", 0x05, who + ": UDTA = 05");

        // A = 0x8000: bit 13 is clear -> mirror ((0x8000 >> 13) & 1) ^ 1 = 1
        // (MI_V), prg32 = 0.
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x00, 0, &plan) == 0,
              who + ": write $8000 rc");
        const OpWant w2[] = {
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        };
        check_plan(plan, w2, 2, who + " write $8000");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, w2, 2, who + " resync");
        check_snapshot(init.ctx, 235, who);
        fceux11_mapper_close(init.ctx);
    }
    {
        const std::string who = "F12/235-64k";
        MapperInit init;
        check(create_board_ex(235, 64, 0, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 4, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        };
        check_plan(plan, pw, 5, who + " power");

        // bank = cmdreg & 0x1F = 2 >= 64K / 32K -> open bus only, no ops.
        check(fceux11_mapper_write(init.ctx, 0x8002, 0x00, 0, &plan) == 0,
              who + ": write $8002 rc");
        check(plan.len == 0, who + ": out-of-range bank emits no ops");
        check_cell_u8(init, "OB", 1, who + ": OB = 1");
        check(cell_u16(init, "CREG", who) == 0x8002, who + ": CREG = 0x8002");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check(plan.len == 0, who + ": resync keeps open bus");
        // The open-bus flag is consumed by the C++ read thunk, not by Sync.
        // A 64K ROM has no 128K toggle, so Reset keeps unrom = 0.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        };
        check_plan(plan, rs, 2, who + " reset (64K)");
        check_cell_u8(init, "OB", 1, who + ": reset keeps OB = 1");
        check_snapshot(init.ctx, 235, who);
        fceux11_mapper_close(init.ctx);
    }
    {
        const std::string who = "F12/235-128k";
        MapperInit init;
        check(create_board_ex(235, 128, 0, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 4, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        // Reset toggles unrom on for a 128K ROM; pages = 8, unromData = 0.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, rs, 3, who + " reset -> unrom on");
        check_cell_u8(init, "UROM", 1, who + ": reset toggles UROM = 1");
        // The second reset toggles unrom back off: Sync takes the normal
        // branch (mirror + prg32).
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset #2 rc");
        const OpWant rs_off[] = {
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0},
        };
        check_plan(plan, rs_off, 2, who + " reset #2");
        check_cell_u8(init, "UROM", 0, who + ": second reset toggles UROM = 0");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset #3 rc");
        // Write while unrom is on: cmdreg = A, UDTA = V, Sync unrom branch.
        check(fceux11_mapper_write(init.ctx, 0x8001, 0x03, 0, &plan) == 0,
              who + ": write $8001 rc");
        const OpWant wu[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 3},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, wu, 3, who + " write in unrom branch");
        check_cell_u8(init, "UDTA", 3, who + ": UDTA = 3");
        check_snapshot(init.ctx, 235, who);
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f12_8157() {
    printf("\n--- direct ABI: origF12 / board 605 (UNIF 8157) ---\n");
    const char* tags[] = {"REST", "CREG"};
    const uint32_t lens[] = {1, 2};
    {
        const std::string who = "F12/605";
        MapperInit init;
        check(create_board(605, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 2, who);
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, pw, 6, who + " power");
        check_cell_u8(init, "REST", 0, who + ": power REST = 0");

        // cmdreg = 0x8260: base = 0x60 >> 2 = 0x18, bank = 0,
        // lbank = 7 (bit 0x200), mirror = ((0x60 & 2) >> 1) ^ 1 = 1.
        check(fceux11_mapper_write(init.ctx, 0x8260, 0x00, 0, &plan) == 0,
              who + ": write $8260 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x18},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x1F},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, w1, 3, who + " write $8260");
        check(cell_u16(init, "CREG", who) == 0x8260, who + ": CREG = 0x8260");

        // cmdreg = 0x806C: bank = (0x0C) >> 2 = 3, lbank = 0, mirror 1.
        check(fceux11_mapper_write(init.ctx, 0x806C, 0x00, 0, &plan) == 0,
              who + ": write $806C rc");
        const OpWant w2[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x1B},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x18},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, w2, 3, who + " write $806C");

        // cmdreg = 0x8262: mirror bit1 set -> ((2 >> 1) ^ 1) = 0.
        check(fceux11_mapper_write(init.ctx, 0x8262, 0x00, 0, &plan) == 0,
              who + ": write $8262 rc");
        const OpWant w3[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x18},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x1F},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
        };
        check_plan(plan, w3, 3, who + " write $8262");

        // Reset restarts the reset counter at 1 and clears cmdreg.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, rs, 3, who + " reset");
        check_cell_u8(init, "REST", 1, who + ": reset REST = 1");
        check(cell_u16(init, "CREG", who) == 0, who + ": reset CREG = 0");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, rs, 3, who + " resync");
        check_snapshot(init.ctx, 605, who);
        fceux11_mapper_close(init.ctx);
    }
    {
        const std::string who = "F12/605-split";
        MapperInit init;
        check(create_board_ex(605, 512, 1, init), who + ": create rc");
        if (!init.ctx) return;
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16R, 0, 0xC000, 0},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, pw, 6, who + " power (split chip base 0)");
        // cmdreg = 0x8260: base = 0x18 -> chip 3, bank 0, lbank 7.
        check(fceux11_mapper_write(init.ctx, 0x8260, 0x00, 0, &plan) == 0,
              who + ": write $8260 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETPRG16R, 3, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16R, 3, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, w1, 3, who + " write $8260 (split chip)");
        check_snapshot(init.ctx, 605, who);
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f12_70in1() {
    printf("\n--- direct ABI: origF12 / boards 606, 607 (UNIF 70in1 / 70in1B) ---\n");
    const char* tags[] = {"LB", "DPSW", "PRG", "CHR", "BM", "MIRR"};
    const uint32_t lens[] = {1, 1, 1, 1, 1, 1};
    {
        const std::string who = "F12/606";
        MapperInit init;
        check(create_board(606, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 6, who);
        check_cell_u8(init, "DPSW", 0x0D, who + ": new DPSW = 0D");
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE, 0x8000, 0xFFFF},
        };
        check_plan(plan, pw, 7, who + " power");

        // A & 0x4000: BM = 0x20, PRG = 3 -> prg32((0 | 3) >> 1 = 1).
        check(fceux11_mapper_write(init.ctx, 0xC023, 0x00, 0, &plan) == 0,
              who + ": write $C023 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        };
        check_plan(plan, w1, 3, who + " write $C023");
        check_cell_u8(init, "BM", 0x20, who + ": BM = 20");
        check_cell_u8(init, "PRG", 3, who + ": PRG = 3");

        // A & 0x4000 clear: MIRR = ((0x8010 & 0x20) >> 5) ^ 1 = 1,
        // CHR = 0x8010 & 7 = 0.
        check(fceux11_mapper_write(init.ctx, 0x8010, 0x00, 0, &plan) == 0,
              who + ": write $8010 rc");
        const OpWant w2[] = {
            {FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        };
        check_plan(plan, w2, 3, who + " write $8010");
        check_cell_u8(init, "MIRR", 1, who + ": MIRR = 1");
        check_cell_u8(init, "CHR", 0, who + ": CHR = 0");

        // BM = 0x30: both halves = LB | PRG = 3.
        check(fceux11_mapper_write(init.ctx, 0xC033, 0x00, 0, &plan) == 0,
              who + ": write $C033 rc");
        const OpWant w3[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 3},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 3},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        };
        check_plan(plan, w3, 4, who + " write $C033");
        check_cell_u8(init, "BM", 0x30, who + ": BM = 30");
        check_cell_u8(init, "PRG", 3, who + ": PRG = 3 (0xC033 & 7)");

        // Reset: BM = 0, LB = 0, Sync keeps PRG = 3, then DPSW = 0x0E.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 3},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
        };
        check_plan(plan, rs, 4, who + " reset");
        check_cell_u8(init, "BM", 0, who + ": reset BM = 0");
        check_cell_u8(init, "DPSW", 0x0E, who + ": reset DPSW = 0E");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, rs, 4, who + " resync");
        check_snapshot(init.ctx, 606, who);
        fceux11_mapper_close(init.ctx);
    }
    {
        const std::string who = "F12/607";
        MapperInit init;
        check(create_board(607, init), who + ": create rc");
        if (!init.ctx) return;
        check_cells(init, tags, lens, 6, who);
        check_cell_u8(init, "DPSW", 0x06, who + ": new DPSW = 06");
        Plan plan;
        std::memset(&plan, 0, sizeof(plan));
        check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
        const OpWant pw[] = {
            {FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
            {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ, 0x8000, 0xFFFF},
            {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE, 0x8000, 0xFFFF},
        };
        check_plan(plan, pw, 6, who + " power (large banks skips chr8)");

        // Banked write: BM = 0, PRG = 1.
        check(fceux11_mapper_write(init.ctx, 0xC001, 0x00, 0, &plan) == 0,
              who + ": write $C001 rc");
        const OpWant w1[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0},
        };
        check_plan(plan, w1, 3, who + " write $C001");
        check_cell_u8(init, "BM", 0, who + ": BM = 0");
        check_cell_u8(init, "PRG", 1, who + ": PRG = 1");

        // Non-banked write: MIRR = ((0x8003 & 0x20) >> 5) ^ 1 = 1,
        // LB = (0x8003 & 3) << 3 = 0x18, no CHR cell on the B variant.
        check(fceux11_mapper_write(init.ctx, 0x8003, 0x00, 0, &plan) == 0,
              who + ": write $8003 rc");
        const OpWant w2[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x19},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x1F},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, w2, 3, who + " write $8003");
        check_cell_u8(init, "LB", 0x18, who + ": LB = 18");
        check_cell_u8(init, "CHR", 0, who + ": CHR untouched on 70in1B");

        // Reset: BM = 0, LB = 0, Sync keeps PRG = 1, then DPSW = 0x07.
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
        const OpWant rs[] = {
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 1},
            {FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 7},
            {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        };
        check_plan(plan, rs, 3, who + " reset");
        check_cell_u8(init, "LB", 0, who + ": reset LB = 0");
        check_cell_u8(init, "DPSW", 0x07, who + ": reset DPSW = 07");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
        check_plan(plan, rs, 3, who + " resync");
        check_snapshot(init.ctx, 607, who);
        fceux11_mapper_close(init.ctx);
    }
}

void abi_check_f12() {
    abi_check_f12_m31();
    abi_check_f12_m235();
    abi_check_f12_8157();
    abi_check_f12_70in1();
}

// ---------------------------------------------------------------------------
// origF14 (boards 117 / 183 / 608 (UNIF TF1201))
// ---------------------------------------------------------------------------

void abi_check_f14_m117() {
    printf("\n--- direct ABI: origF14 / board 117 ---\n");
    const std::string who = "F14/117";
    const char* tags[] = {"IRQA", "IRQC", "IRQL", "PREG", "CREG", "MREG"};
    const uint32_t lens[] = {1, 1, 1, 4, 8, 1};
    MapperInit init;
    check(create_board(117, init), who + ": create rc");
    if (!init.ctx) return;
    check_cells(init, tags, lens, 6, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFC},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xFD},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFE},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFF},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0C00, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0},
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE, 0x8000, 0xFFFF},
    };
    check_plan(plan, pw, 15, who + " power");
    const MapperCell* preg = find_cell(init, "PREG");
    check(preg && preg->ptr && preg->ptr[0] == 0xFC && preg->ptr[1] == 0xFD &&
              preg->ptr[2] == 0xFE && preg->ptr[3] == 0xFF,
          who + ": power PREG = FC FD FE FF");

    // PRG write -> full Sync (13 ops); mirrored into the PREG cell.
    check(fceux11_mapper_write(init.ctx, 0x8001, 0x12, 0, &plan) == 0,
          who + ": write $8001 rc");
    check(plan.len == 13, who + ": write $8001 emits full Sync (13 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x12, who + " write $8001: op[1]");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0, who + " write $8001: op[12]");
    check(preg && preg->ptr && preg->ptr[1] == 0x12, who + ": PREG[1] = 12");

    // CHR write -> full Sync; CREG[3] = 56 (SetChr1 at op[7]).
    check(fceux11_mapper_write(init.ctx, 0xA003, 0x56, 0, &plan) == 0,
          who + ": write $A003 rc");
    check(plan.len == 13, who + ": write $A003 emits full Sync (13 ops)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0C00, 0x56, who + " write $A003: op[7]");
    const MapperCell* creg = find_cell(init, "CREG");
    check(creg && creg->ptr && creg->ptr[3] == 0x56, who + ": CREG[3] = 56");

    // Register-only writes emit nothing.
    check(fceux11_mapper_write(init.ctx, 0xC001, 0x07, 0, &plan) == 0, who + ": write $C001 rc");
    check(plan.len == 0, who + ": $C001 emits no ops");
    check_cell_u8(init, "IRQL", 7, who + ": IRQL = 07");
    check(fceux11_mapper_write(init.ctx, 0xD000, 0x01, 0, &plan) == 0, who + ": write $D000 rc");
    check(plan.len == 0, who + ": $D000 emits no ops");
    check_cell_u8(init, "MREG", 1, who + ": MREG = 01");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 13, who + ": resync emits 13 ops");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0, who + " resync: mirror ^ 1");

    // IRQ arm: $C003 copies the latch and sets bit 1; $E000 sets bit 0.
    check(fceux11_mapper_write(init.ctx, 0xC003, 0x00, 0, &plan) == 0, who + ": write $C003 rc");
    check(plan.len == 0, who + ": $C003 emits no ops");
    check_cell_u8(init, "IRQC", 7, who + ": IRQC = IRQL = 07");
    check_cell_u8(init, "IRQA", 2, who + ": IRQA |= 2");
    check(fceux11_mapper_write(init.ctx, 0xE000, 0x01, 0, &plan) == 0, who + ": write $E000 rc");
    const OpWant irq_end[] = {{FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0}};
    check_plan(plan, irq_end, 1, who + " write $E000");
    check_cell_u8(init, "IRQA", 3, who + ": IRQA = 3");
    // HBlank decrements while IRQA == 3 and IRQC != 0: 7 -> 6 -> ... -> 1
    // silently, then the 7th decrement reaches 0 and fires IRQBegin.
    for (int i = 0; i < 6; ++i) {
        check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                                   &plan) == 0, who + ": hblank rc");
        check(plan.len == 0, who + ": hblank decrements silently");
        const uint8_t want = static_cast<uint8_t>(7 - (i + 1));
        check(cell_u8(init, "IRQC", who) == want, who + ": IRQC decrements");
    }
    check_cell_u8(init, "IRQC", 1, who + ": IRQC = 1 after six hblanks");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank #7 rc");
    const OpWant irq_begin[] = {{FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0}};
    check_plan(plan, irq_begin, 1, who + " hblank fires IRQBegin");
    check_cell_u8(init, "IRQC", 0, who + ": IRQC = 0");
    check_cell_u8(init, "IRQA", 1, who + ": IRQA &= 1");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": disarmed hblank rc");
    check(plan.len == 0, who + ": disarmed hblank emits no ops");
    // $C002 acknowledges; $E000 V=0 clears bit 0.
    check(fceux11_mapper_write(init.ctx, 0xC002, 0x00, 0, &plan) == 0, who + ": write $C002 rc");
    check_plan(plan, irq_end, 1, who + " write $C002");
    check(fceux11_mapper_write(init.ctx, 0xE000, 0x00, 0, &plan) == 0, who + ": write $E000 0 rc");
    check_plan(plan, irq_end, 1, who + " write $E000 V=0");
    check_cell_u8(init, "IRQA", 0, who + ": IRQA = 0");
    // Out-of-window write is ignored.
    check(fceux11_mapper_write(init.ctx, 0xB000, 0x00, 0, &plan) == 0, who + ": write $B000 rc");
    check(plan.len == 0, who + ": $B000 emits no ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no ops (no legacy Reset)");
    check_snapshot(init.ctx, 117, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f14_m183() {
    printf("\n--- direct ABI: origF14 / board 183 ---\n");
    const std::string who = "F14/183";
    const char* tags[] = {"PRG", "CHR", "MIRR", "IRQC", "IRQP", "IRQA"};
    const uint32_t lens[] = {4, 8, 1, 1, 1, 1};
    MapperInit init;
    check(create_board(183, init), who + ": create rc");
    if (!init.ctx) return;
    check_cells(init, tags, lens, 6, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE, 0x6000, 0xFFFF},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0C00, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0},
    };
    check_plan(plan, pw, 15, who + " power");

    // $6800-$6FFF: prg[3] = A & 0x3F -> full SyncPrg.
    check(fceux11_mapper_write(init.ctx, 0x6805, 0x99, 0, &plan) == 0, who + ": write $6805 rc");
    const OpWant sp[] = {
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 5},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
    };
    check_plan(plan, sp, 5, who + " write $6805");
    const MapperCell* prg = find_cell(init, "PRG");
    check(prg && prg->ptr && prg->ptr[3] == 5, who + ": PRG[3] = 5");

    check(fceux11_mapper_write(init.ctx, 0x8800, 0x11, 0, &plan) == 0, who + ": write $8800 rc");
    check(plan.len == 5, who + ": write $8800 emits SyncPrg");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11, who + " write $8800: op[1]");
    check(fceux11_mapper_write(init.ctx, 0xA800, 0x22, 0, &plan) == 0, who + ": write $A800 rc");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22, who + " write $A800: op[2]");
    check(fceux11_mapper_write(init.ctx, 0xA000, 0x33, 0, &plan) == 0, who + ": write $A000 rc");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x33, who + " write $A000: op[3]");

    // Mirror table: 0 -> MI_V(1), 1 -> MI_H(0), 2 -> MI_0(2), 3 -> MI_1(3).
    const uint8_t mirror_vals[] = {0, 1, 2, 3};
    const uint32_t mirror_ops[] = {1, 0, 2, 3};
    for (int i = 0; i < 4; ++i) {
        check(fceux11_mapper_write(init.ctx, 0x9800, mirror_vals[i], 0, &plan) == 0,
              who + ": write $9800 rc");
        const OpWant mir[] = {{FCEUX11_MAPPER_OP_SETMIRROR, 0, mirror_ops[i], 0}};
        check_plan(plan, mir, 1, who + " write $9800");
    }

    // CHR nibble writes at $B000 / $B004 / $B008 / $B00C.
    check(fceux11_mapper_write(init.ctx, 0xB000, 0x12, 0, &plan) == 0, who + ": write $B000 rc");
    check(plan.len == 8, who + ": write $B000 emits SyncChr (8 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x02, who + " write $B000: op[0]");
    check(fceux11_mapper_write(init.ctx, 0xB004, 0x34, 0, &plan) == 0, who + ": write $B004 rc");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x42, who + " write $B004: op[0]");
    check(fceux11_mapper_write(init.ctx, 0xB008, 0x0A, 0, &plan) == 0, who + ": write $B008 rc");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0x0A, who + " write $B008: op[1]");
    check(fceux11_mapper_write(init.ctx, 0xB00C, 0x05, 0, &plan) == 0, who + ": write $B00C rc");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0x5A, who + " write $B00C: op[1]");
    const MapperCell* chr = find_cell(init, "CHR");
    check(chr && chr->ptr && chr->ptr[0] == 0x42 && chr->ptr[1] == 0x5A,
          who + ": CHR[0..1] = 42 5A");

    // IRQ counter nibbles, latch, preload.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x05, 0, &plan) == 0, who + ": write $F000 rc");
    check(plan.len == 0, who + ": $F000 emits no ops");
    check_cell_u8(init, "IRQC", 0x05, who + ": IRQC low = 5");
    check(fceux11_mapper_write(init.ctx, 0xF004, 0x0A, 0, &plan) == 0, who + ": write $F004 rc");
    check_cell_u8(init, "IRQC", 0xA5, who + ": IRQC high = A");
    check(fceux11_mapper_write(init.ctx, 0xF00C, 0x00, 0, &plan) == 0, who + ": write $F00C rc");
    check_cell_u8(init, "IRQP", 16, who + ": IRQP = 16");
    check(fceux11_mapper_write(init.ctx, 0xF008, 0x01, 0, &plan) == 0, who + ": write $F008 rc");
    const OpWant irq_end[] = {{FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0}};
    check_plan(plan, irq_end, 1, who + " write $F008");
    check_cell_u8(init, "IRQA", 1, who + ": IRQA = 1");
    // Count 253 -> 254 == 238 + 16 fires IRQBegin.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x0D, 0, &plan) == 0, who + ": write $F000 0D rc");
    check(fceux11_mapper_write(init.ctx, 0xF004, 0x0F, 0, &plan) == 0, who + ": write $F004 0F rc");
    check_cell_u8(init, "IRQC", 0xFD, who + ": IRQC = FD");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank rc");
    const OpWant irq_begin[] = {{FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0}};
    check_plan(plan, irq_begin, 1, who + " hblank fires IRQBegin at 254");
    check_cell_u8(init, "IRQC", 0xFE, who + ": IRQC = FE");
    // Negative difference does not fire.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x01, 0, &plan) == 0, who + ": write $F000 01 rc");
    check(fceux11_mapper_write(init.ctx, 0xF004, 0x00, 0, &plan) == 0, who + ": write $F004 00 rc");
    check_cell_u8(init, "IRQC", 0x01, who + ": IRQC = 01");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank rc #2");
    check(plan.len == 0, who + ": negative difference does not fire");
    check_cell_u8(init, "IRQC", 0x02, who + ": IRQC = 02");
    // $F008 V=0 clears IRQA and IRQP.
    check(fceux11_mapper_write(init.ctx, 0xF008, 0x00, 0, &plan) == 0, who + ": write $F008 00 rc");
    check_plan(plan, irq_end, 1, who + " write $F008 V=0");
    check_cell_u8(init, "IRQA", 0, who + ": IRQA = 0");
    check_cell_u8(init, "IRQP", 0, who + ": IRQP = 0");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": disarmed hblank rc");
    check(plan.len == 0, who + ": disarmed hblank emits no ops");
    check_cell_u8(init, "IRQC", 0x02, who + ": disarmed hblank leaves IRQC");
    // Resync: SyncPrg + SyncChr + SyncMirr (14 ops).
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 14, who + ": resync emits 14 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 5, who + " resync: op[0]");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11, who + " resync: op[1]");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22, who + " resync: op[2]");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x33, who + " resync: op[3]");
    check_op(plan, 13, FCEUX11_MAPPER_OP_SETMIRROR, 0, 3, 0, who + " resync: op[13]");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no ops");
    check_snapshot(init.ctx, 183, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f14_tf1201() {
    printf("\n--- direct ABI: origF14 / board 608 (UNIF TF1201) ---\n");
    const std::string who = "F14/608";
    const char* tags[] = {"PRG0", "PRG1", "MIRR", "SWAP", "CHR", "IRQC", "IRQP", "IRQA"};
    const uint32_t lens[] = {1, 1, 1, 1, 8, 1, 1, 1};
    MapperInit init;
    check(create_board(608, init), who + ": create rc");
    if (!init.ctx) return;
    check_cells(init, tags, lens, 8, who);
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, who + ": power rc");
    const OpWant pw[] = {
        {FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE, 0x8000, 0xFFFF},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0C00, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0},
        {FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1C00, 0},
        {FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0},
    };
    check_plan(plan, pw, 15, who + " power");

    // $8000 -> prg0, mirrored into both PRG0 and PRG1 cells.
    check(fceux11_mapper_write(init.ctx, 0x8000, 0x10, 0, &plan) == 0, who + ": write $8000 rc");
    const OpWant p1[] = {
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x10},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
    };
    check_plan(plan, p1, 4, who + " write $8000");
    check_cell_u8(init, "PRG0", 0x10, who + ": PRG0 = 10");
    check_cell_u8(init, "PRG1", 0x10, who + ": PRG1 cell mirrors prg0 = 10");

    // $A000 -> the unsaved prg1; only the $A000 window changes.
    check(fceux11_mapper_write(init.ctx, 0xA000, 0x22, 0, &plan) == 0, who + ": write $A000 rc");
    const OpWant p2[] = {
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x10},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFFFFFFFEu},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
    };
    check_plan(plan, p2, 4, who + " write $A000");
    check_cell_u8(init, "PRG0", 0x10, who + ": PRG0 unchanged after $A000");
    check_cell_u8(init, "PRG1", 0x10, who + ": PRG1 cell unchanged after $A000");

    // $9001 swap != 0 moves the fixed bank to $8000 and prg0 to $C000.
    check(fceux11_mapper_write(init.ctx, 0x9001, 0x01, 0, &plan) == 0, who + ": write $9001 rc");
    const OpWant pw_sw[] = {
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFFFFFFFEu},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x10},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22},
        {FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu},
    };
    check_plan(plan, pw_sw, 4, who + " write $9001");
    check_cell_u8(init, "SWAP", 1, who + ": SWAP = 1");

    // $9000 mirror -> SyncChr carries setmirror(mirr ^ 1).
    check(fceux11_mapper_write(init.ctx, 0x9000, 0x01, 0, &plan) == 0, who + ": write $9000 rc");
    check(plan.len == 9, who + ": write $9000 emits SyncChr (9 ops)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0, who + " write $9000: op[8]");
    check_cell_u8(init, "MIRR", 1, who + ": MIRR = 1");

    // CHR nibble writes: $B000, $B002, $B001, $B003.
    check(fceux11_mapper_write(init.ctx, 0xB000, 0x12, 0, &plan) == 0, who + ": write $B000 rc");
    check(plan.len == 9, who + ": write $B000 emits SyncChr (9 ops)");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x02, who + " write $B000: op[0]");
    check(fceux11_mapper_write(init.ctx, 0xB002, 0x34, 0, &plan) == 0, who + ": write $B002 rc");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x42, who + " write $B002: op[0]");
    check(fceux11_mapper_write(init.ctx, 0xB001, 0x0A, 0, &plan) == 0, who + ": write $B001 rc");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0x0A, who + " write $B001: op[1]");
    check(fceux11_mapper_write(init.ctx, 0xB003, 0x05, 0, &plan) == 0, who + ": write $B003 rc");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0400, 0x5A, who + " write $B003: op[1]");

    // $F000 / $F002 nibble writes; no ops.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x05, 0, &plan) == 0, who + ": write $F000 rc");
    check(fceux11_mapper_write(init.ctx, 0xF002, 0x0A, 0, &plan) == 0, who + ": write $F002 rc");
    check(plan.len == 0, who + ": $F000/$F002 emit no ops");
    check_cell_u8(init, "IRQC", 0xA5, who + ": IRQC = A5");

    // $F001/$F003: IRQA = V & 2; IRQEnd; bus_value 1 (scanline < 240) -> -8.
    const OpWant irq_end[] = {{FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0}};
    check(fceux11_mapper_write(init.ctx, 0xF001, 0x02, 1, &plan) == 0, who + ": write $F001 rc");
    check_plan(plan, irq_end, 1, who + " write $F001");
    check_cell_u8(init, "IRQA", 0x02, who + ": IRQA = 02");
    check_cell_u8(init, "IRQC", 0x9D, who + ": IRQC = A5 - 8 = 9D");
    // bus_value 0 (scanline >= 240): no subtraction.
    check(fceux11_mapper_write(init.ctx, 0xF003, 0x00, 0, &plan) == 0, who + ": write $F003 rc");
    check_plan(plan, irq_end, 1, who + " write $F003");
    check_cell_u8(init, "IRQA", 0x00, who + ": IRQA = 00");
    check_cell_u8(init, "IRQC", 0x9D, who + ": IRQC unchanged at 9D");
    // Wrapping subtraction: 0x04 - 8 = 0xFC.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x04, 0, &plan) == 0, who + ": write $F000 04 rc");
    check(fceux11_mapper_write(init.ctx, 0xF002, 0x00, 0, &plan) == 0, who + ": write $F002 00 rc");
    check_cell_u8(init, "IRQC", 0x04, who + ": IRQC = 04");
    check(fceux11_mapper_write(init.ctx, 0xF001, 0x02, 1, &plan) == 0, who + ": write $F001 wrap rc");
    check_cell_u8(init, "IRQC", 0xFC, who + ": IRQC wraps to FC");
    check_cell_u8(init, "IRQA", 0x02, who + ": IRQA = 02 again");

    // HBlank: count 237 fires, 238 does not.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x0B, 0, &plan) == 0, who + ": write $F000 0B rc");
    check(fceux11_mapper_write(init.ctx, 0xF002, 0x0E, 0, &plan) == 0, who + ": write $F002 0E rc");
    check_cell_u8(init, "IRQC", 0xEB, who + ": IRQC = EB");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank rc");
    check(plan.len == 0, who + ": hblank 236 decrements silently");
    check_cell_u8(init, "IRQC", 0xEC, who + ": IRQC = EC");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank #2 rc");
    const OpWant irq_begin[] = {{FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0}};
    check_plan(plan, irq_begin, 1, who + " hblank fires IRQBegin at 237");
    check_cell_u8(init, "IRQC", 0xED, who + ": IRQC = ED");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0, &plan) == 0,
          who + ": hblank #3 rc");
    check(plan.len == 0, who + ": 238 does not retrigger");
    check_cell_u8(init, "IRQC", 0xEE, who + ": IRQC = EE");

    // Resync: PRG1 chunk replay + SyncPrg + SyncChr (13 ops).
    check(fceux11_mapper_resync(init.ctx, &plan) == 0, who + ": resync rc");
    check(plan.len == 13, who + ": resync emits 13 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFFFFFFFEu, who + " resync: op[0]");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x10, who + " resync: op[1]");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22, who + " resync: op[2]");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu, who + " resync: op[3]");
    check_op(plan, 12, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0, who + " resync: op[12]");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, who + ": reset rc");
    check(plan.len == 0, who + ": reset emits no ops");
    check_snapshot(init.ctx, 608, who);
    fceux11_mapper_close(init.ctx);
}

void abi_check_f14() {
    abi_check_f14_m117();
    abi_check_f14_m183();
    abi_check_f14_tf1201();
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper P3 batch 2 worker B migration gate ===\n");
    abi_check_f11();
    abi_check_f12();
    abi_check_f14();
    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
