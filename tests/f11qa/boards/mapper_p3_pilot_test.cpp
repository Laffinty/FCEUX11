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
// mapper_p3_pilot_test.cpp -- P3 batch 2 pilot gate for origF40 (mapper 222)
// and origF41 (mapper 471).
//
// Two legs:
//
// 1. Behavioural fingerprint (READ-ONLY, no capture mode): each board runs
//    in its own child process through the shared mapper_p3c_anchor_probe.h
//    Driver and the steps are compared against the frozen legacy fixtures
//    tests/fixtures/golden_origF40_fingerprint.txt (39 steps) and
//    tests/fixtures/golden_origF41_fingerprint.txt (23 steps).  The fixtures
//    were captured from the legacy implementation and must never be
//    re-captured.
// 2. Direct Rust mapper C ABI leg: fceux11_mapper_create / power / write /
//    event / reset / resync / snapshot are called directly and the returned
//    plans, cells and snapshot body are asserted.

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_p3c_anchor_probe.h"
#include "rust/fceux11_rust.h"

namespace {

int g_pass = 0;
int g_fail = 0;

void check(bool ok, const std::string& what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what.c_str());
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what.c_str());
    }
}

struct Record {
    std::string label;
    std::string snapshot;
};

// ---------------------------------------------------------------------------
// Leg 1: legacy fingerprint driver (same sequence as the p3c anchor gate)
// ---------------------------------------------------------------------------

std::vector<Record> drive_variant(int variant) {
    using namespace mapper_p3c_probe;
    std::vector<Record> steps;
    Driver d(variant);
    d.setup_bus();
    d.init_board();
    steps.push_back(Record{"hooks", d.hooks_flags()});
    d.power();
    steps.push_back(Record{"windows", d.window_summary()});

    auto snap = [&](const std::string& label, bool chunks = false) {
        steps.push_back(Record{label, d.snapshot(chunks)});
    };
    auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };
    auto hb = [&]() { d.hb(); };

    switch (variant) {
    case kMapper222: {
        d.set_scanline(100);
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x01); snap("w_8000_01");
        w(0x8FF0, 0x2A); snap("w_8ff0_alias_8000");
        w(0xA000, 0x0E); snap("w_a000_0e");
        w(0xAFF0, 0xFF); snap("w_aff0_alias_a000");
        w(0x9000, 0x00); snap("w_9000_mir0");
        w(0x9000, 0x01); snap("w_9000_mir1");
        w(0x9FF0, 0xFE); snap("w_9ff0_alias_mir0");
        w(0xB000, 0x01); snap("chr0_01");
        w(0xB002, 0x02); snap("chr1_02");
        w(0xC000, 0x03); snap("chr2_03");
        w(0xC002, 0x04); snap("chr3_04");
        w(0xD000, 0x05); snap("chr4_05");
        w(0xD002, 0x06); snap("chr5_06");
        w(0xE000, 0x07); snap("chr6_07");
        w(0xE002, 0x08); snap("chr7_08");
        w(0xBFF0, 0x09); snap("chr0_alias_bff0");
        w(0xB001, 0xAA); snap("w_b001_nocase");
        d.set_scanline(100);
        w(0xF000, 0x05); snap("irq_f000_05_lt240");
        hb(); snap("hb_1_wrap");
        w(0xF000, 0x00); snap("irq_f000_00_clear");
        hb(); snap("hb_irqa0_noop");
        w(0xF000, 0x10); snap("irq_f000_10_lt240");
        for (int i = 0; i < 229; ++i) hb();
        snap("hb_229");
        hb(); snap("hb_230_irq");
        hb(); snap("hb_231_sat");
        d.set_scanline(240);
        w(0xF000, 0x20); snap("irq_f000_20_ge240");
        d.set_scanline(239);
        w(0xF000, 0x20); snap("irq_f000_20_lt240_239");
        d.set_scanline(255);
        w(0xF000, 0x05); snap("irq_f000_05_ge240");
        w(0xF000, 0x00); snap("irq_off");
        d.corrupt_mapping(); snap("corrupt");
        w(0xF003, 0xAA); snap("nocase_write_resyncs");
        d.corrupt_mapping(); snap("corrupt2");
        d.state_restore(); snap("restore");
        snap("state_mid", true);
        snap("state_end", true);
        break;
    }

    case kMapper471: {
        snap("power");
        snap("state_power", true);
        hb(); snap("hb_irq");
        w(0x8000, 0xA5); snap("w_8000");
        hb(); snap("hb_irq2");
        w(0x8001, 0x5A); snap("w_8001");
        w(0x803F, 0x00); snap("w_803f");
        w(0x8040, 0x00); snap("w_8040");
        w(0x80FF, 0x00); snap("w_80ff");
        w(0x8100, 0x00); snap("w_8100");
        w(0xFF00, 0x00); snap("w_ff00");
        hb(); snap("hb_irq3");
        w(0xFFFF, 0x00); snap("w_ffff");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        hb(); snap("hb_irq_before_reset");
        d.reset(); snap("reset_keeps_irq");
        w(0x8010, 0x00); snap("w_8010_after_reset");
        snap("state_end", true);
        break;
    }

    default:
        break;
    }
    return steps;
}

int run_child(int variant) {
    if (!fceu11::Initialize()) {
        fprintf(stderr, "FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    const std::vector<Record> steps = drive_variant(variant);
    for (const Record& r : steps) {
        printf("%s %s\n", r.label.c_str(), r.snapshot.c_str());
    }
    fflush(stdout);
    fceu11::Kill();
    return 0;
}

bool run_variant_child(const std::string& self, int variant,
                       std::vector<Record>& out) {
    namespace fs = std::filesystem;
    const fs::path tmp = fs::temp_directory_path() /
        ("fceux11_p3pilot_" + std::to_string(variant) + "_" +
         std::to_string(static_cast<unsigned long>(std::time(nullptr))) + ".txt");
    std::error_code ec;
    fs::remove(tmp, ec);
    const std::string inner = "\"" + self + "\" --child " +
                              std::to_string(variant) + " > \"" + tmp.string() +
                              "\" 2> nul";
    const std::string cmd = "cmd /c \"" + inner + "\"";
    const int rc = std::system(cmd.c_str());
    if (rc != 0) {
        printf("FAIL: child process for variant %d exited with %d\n", variant, rc);
        return false;
    }
    std::ifstream in(tmp);
    if (!in) {
        printf("FAIL: cannot read child output %s\n", tmp.string().c_str());
        return false;
    }
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty()) continue;
        const size_t sp = line.find(' ');
        if (sp == std::string::npos) {
            printf("FAIL: malformed child line for variant %d: %s\n",
                   variant, line.c_str());
            return false;
        }
        out.push_back(Record{line.substr(0, sp), line.substr(sp + 1)});
    }
    in.close();
    fs::remove(tmp, ec);
    return !out.empty();
}

struct Fixture {
    std::string key;
    size_t total = 0;
    std::map<std::string, std::vector<Record>> variants;
};

bool read_fixture(const std::string& path, Fixture& out) {
    std::ifstream in(path);
    if (!in) return false;
    std::string line;
    bool have_steps = false;
    std::string cur;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("steps ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag;
            ss >> tag >> out.total;
            have_steps = true;
            continue;
        }
        if (!have_steps) continue;
        if (!line.empty() && line[0] != ' ' && line[0] != '\t') {
            std::istringstream ss(line);
            std::string first, name;
            size_t count = 0;
            ss >> first;
            if (first == "board" && (ss >> name >> count)) {
                cur = name;
                out.variants[cur].reserve(count);
            }
            continue;
        }
        if (cur.empty()) continue;
        std::istringstream ds(line);
        Record rec;
        if (ds >> rec.label >> rec.snapshot) {
            out.variants[cur].push_back(rec);
        }
    }
    return out.total > 0 && !out.variants.empty();
}

struct GoldenFamily {
    const char* key;
    int variant;
    size_t steps;
};

const GoldenFamily kGoldenFamilies[] = {
    {"origF40", mapper_p3c_probe::kMapper222, 39},
    {"origF41", mapper_p3c_probe::kMapper471, 23},
};
constexpr int kGoldenCount =
    static_cast<int>(sizeof(kGoldenFamilies) / sizeof(kGoldenFamilies[0]));

// ---------------------------------------------------------------------------
// Leg 2: direct Rust mapper C ABI checks
// ---------------------------------------------------------------------------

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

void abi_check_f40() {
    printf("\n--- direct ABI: origF40 (mapper 222) ---\n");
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 222;
    s.mapper_number = 222;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F40: create rc");
    check(init.ctx != nullptr, "F40: ctx non-null");
    check(init.cell_count == 5, "F40: five ex-state cells");
    if (init.cell_count == 5 && init.cells) {
        const char* tags[5] = {"IRQC", "IRQA", "PRG", "CHR", "MIRR"};
        const uint32_t lens[5] = {1, 1, 2, 8, 1};
        for (int i = 0; i < 5; ++i) {
            check(init.cells[i].tag && std::strcmp(init.cells[i].tag, tags[i]) == 0,
                  std::string("F40: cell tag ") + tags[i]);
            check(init.cells[i].len == lens[i],
                  std::string("F40: cell len ") + tags[i]);
        }
    }

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F40: power rc");
    check(plan.len == 3, "F40: power plan has 3 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
             "F40: power setprg16(0xC000, ~0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F40: power install CartBR read");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F40_WRITE, 0x8000, 0xFFFF,
             "F40: power install write handler 225");

    // $F000 write at scanline < 240 (bus_value = 1): IRQa = 0x10, IRQCount = 8.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x10, 1, &plan) == 0,
          "F40: write $F000 rc");
    check(plan.len == 12, "F40: $F000 plan = IrqEnd + 11 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0,
             "F40: $F000 emits IrqEnd(1) first");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             "F40: Sync prg8(0x8000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0,
             "F40: Sync prg8(0xA000, 0)");
    for (int i = 0; i < 8; ++i) {
        check_op(plan, static_cast<uint32_t>(3 + i), FCEUX11_MAPPER_OP_SETCHR1, 0,
                 static_cast<uint32_t>(i) << 10, 0,
                 "F40: Sync chr1 page " + std::to_string(i));
    }
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             "F40: Sync mirror(mirr ^ 1)");
    check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 0x08,
          "F40: IRQC = 0x10 - 8 = 0x08");
    check(init.cells && init.cells[1].ptr && *init.cells[1].ptr == 0x10,
          "F40: IRQA = 0x10");

    // scanline >= 240 (bus_value = 0): IRQCount = 0x20 + 4 = 0x24.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x20, 0, &plan) == 0,
          "F40: write $F000 (>=240) rc");
    check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 0x24,
          "F40: >=240 branch adds 4 (0x20 -> 0x24)");
    check(init.cells && init.cells[1].ptr && *init.cells[1].ptr == 0x20,
          "F40: IRQA = 0x20");

    // IRQa = 0: V = 0 at <240 still counts as -8 -> 0xF8; HBlank is a no-op.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x00, 1, &plan) == 0,
          "F40: write $F000 clear rc");
    check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 0xF8,
          "F40: V = 0 at <240 -> 0 - 8 = 0xF8");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                               &plan) == 0 && plan.len == 0,
          "F40: HBlank with IRQa = 0 is an empty plan");
    check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 0xF8,
          "F40: IRQa = 0 leaves IRQC untouched");

    // 8 -> 237 silent, 238 and 239 each emit IrqBegin(1); IRQa stays set.
    check(fceux11_mapper_write(init.ctx, 0xF000, 0x10, 1, &plan) == 0,
          "F40: write $F000 0x10 rc");
    bool silent = true;
    for (int i = 0; i < 229; ++i) {
        if (fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                                 &plan) != 0 || plan.len != 0) {
            silent = false;
        }
    }
    check(silent, "F40: 229 HBlanks stay below the 238 threshold");
    check(init.cells && init.cells[0].ptr && *init.cells[0].ptr == 237,
          "F40: IRQC = 237 after 229 HBlanks");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                               &plan) == 0 && plan.len == 1,
          "F40: 230th HBlank emits one op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0,
             "F40: IrqBegin(1) at IRQCount == 238");
    check(init.cells && init.cells[1].ptr && *init.cells[1].ptr == 0x10,
          "F40: IRQa is not cleared by the trigger");
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                               &plan) == 0 && plan.len == 1,
          "F40: 231st HBlank still emits one op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0,
             "F40: IrqBegin(1) at IRQCount == 239");

    // Legacy 222 has no Reset: the ABI reset plan is empty.
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F40: reset plan is empty (no legacy Reset)");

    // resync (GameStateRestore) = Sync only: 2 PRG8 + 8 CHR1 + 1 mirror.
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 11,
          "F40: resync plan = 11 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             "F40: resync first op is prg8(0x8000)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             "F40: resync last op is mirror");

    // Snapshot: 16-byte StrategyA body starting with mapper_number 222 LE.
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(init.ctx, snap, sizeof(snap));
    check(n == 16, "F40: snapshot length is 16");
    if (n == 16) {
        const uint32_t m = static_cast<uint32_t>(snap[0]) |
                           (static_cast<uint32_t>(snap[1]) << 8) |
                           (static_cast<uint32_t>(snap[2]) << 16) |
                           (static_cast<uint32_t>(snap[3]) << 24);
        check(m == 222u, "F40: snapshot mapper_number = 222");
    }
    fceux11_mapper_close(init.ctx);
}

/// The 4-byte little-endian LATC cell contents (0xDEADBEEF when absent).
uint32_t latch_of(const MapperInit& init) {
    if (!init.cells || init.cell_count < 1 || !init.cells[0].ptr ||
        init.cells[0].len < 4) {
        return 0xDEADBEEFu;
    }
    const uint8_t* p = init.cells[0].ptr;
    return static_cast<uint32_t>(p[0]) |
           (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) |
           (static_cast<uint32_t>(p[3]) << 24);
}

void abi_check_f41() {
    printf("\n--- direct ABI: origF41 (mapper 471) ---\n");
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 471;
    s.mapper_number = 471;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F41: create rc");
    check(init.ctx != nullptr, "F41: ctx non-null");
    check(init.cell_count == 1, "F41: one ex-state cell");
    if (init.cell_count == 1 && init.cells) {
        check(init.cells[0].tag &&
                  std::strcmp(init.cells[0].tag, "LATC") == 0,
              "F41: cell tag LATC");
        check(init.cells[0].len == 4, "F41: cell len 4");
    }

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F41: power rc");
    check(plan.len == 4, "F41: power plan has 4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F41: power install CartBR read");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F41_WRITE, 0x8000, 0xFFFF,
             "F41: power install write handler 226 (0x8000-0xFFFF)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "F41: power Reset setprg32(0x8000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F41: power Reset setchr8(0)");
    check(latch_of(init) == 0u, "F41: latch = 0 after power");

    // Write $8000: IrqEnd first, latch = full address (V ignored), Sync.
    check(fceux11_mapper_write(init.ctx, 0x8000, 0xA5, 0, &plan) == 0,
          "F41: write $8000 rc");
    check(plan.len == 3, "F41: write plan = IrqEnd + 2 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_END, 1, 0, 0,
             "F41: write emits IrqEnd(1) first");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x8000,
             "F41: Sync setprg32(0x8000, 0x8000)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0x8000,
             "F41: Sync setchr8(0x8000)");
    check(latch_of(init) == 0x8000u, "F41: latch = 0x8000 (V ignored)");

    // Every address in the window latches its full 16-bit value.
    const uint32_t addrs[] = {0x8001u, 0x803Fu, 0x8040u, 0x80FFu,
                              0x8100u, 0xFF00u, 0xFFFFu};
    for (uint32_t addr : addrs) {
        const std::string tag = "F41: full-address latch 0x" +
            std::to_string(addr);
        if (fceux11_mapper_write(init.ctx, addr, 0x00, 0, &plan) != 0) {
            check(false, tag + " write rc");
            continue;
        }
        check(plan.len == 3 && plan.ops[1].kind == FCEUX11_MAPPER_OP_SETPRG32 &&
                  plan.ops[1].a == 0x8000 && plan.ops[1].b == addr &&
                  plan.ops[2].kind == FCEUX11_MAPPER_OP_SETCHR8 &&
                  plan.ops[2].b == addr,
              tag + " plan");
        check(latch_of(init) == addr, tag + " cell");
    }

    // HBlank always asserts the IRQ line and leaves the latch alone.
    check(fceux11_mapper_event(init.ctx, FCEUX11_MAPPER_EVENT_HBLANK, 0, 0,
                               &plan) == 0 && plan.len == 1,
          "F41: HBlank emits one op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_IRQ_BEGIN, 1, 0, 0,
             "F41: HBlank IrqBegin(1)");
    check(latch_of(init) == 0xFFFFu, "F41: HBlank leaves latch 0xFFFF");

    // Reset: latch = 0; Sync(); no IRQ ops (the IRQ line is preserved).
    check(fceux11_mapper_reset(init.ctx, &plan) == 0, "F41: reset rc");
    check(plan.len == 2, "F41: reset plan = 2 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "F41: reset setprg32(0x8000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F41: reset setchr8(0)");
    bool reset_has_irq = false;
    for (uint32_t i = 0; i < plan.len; ++i) {
        if (plan.ops[i].kind == FCEUX11_MAPPER_OP_IRQ_END ||
            plan.ops[i].kind == FCEUX11_MAPPER_OP_IRQ_BEGIN) {
            reset_has_irq = true;
        }
    }
    check(!reset_has_irq, "F41: reset emits no IRQ ops (IRQ line untouched)");
    check(latch_of(init) == 0u, "F41: reset clears latch");

    // Resync (GameStateRestore): Sync() for the current latch only.
    check(fceux11_mapper_write(init.ctx, 0x8010, 0x00, 0, &plan) == 0,
          "F41: write $8010 rc");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 2,
          "F41: resync plan = 2 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x8010,
             "F41: resync setprg32(0x8000, 0x8010)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0x8010,
             "F41: resync setchr8(0x8010)");
    check(latch_of(init) == 0x8010u, "F41: resync leaves latch 0x8010");

    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(init.ctx, snap, sizeof(snap));
    check(n == 16, "F41: snapshot length is 16");
    if (n == 16) {
        const uint32_t m = static_cast<uint32_t>(snap[0]) |
                           (static_cast<uint32_t>(snap[1]) << 8) |
                           (static_cast<uint32_t>(snap[2]) << 16) |
                           (static_cast<uint32_t>(snap[3]) << 24);
        check(m == 471u, "F41: snapshot mapper_number = 471");
    }
    fceux11_mapper_close(init.ctx);
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 3 && std::strcmp(argv[1], "--child") == 0) {
        return run_child(std::atoi(argv[2]));
    }

    printf("=== mapper P3 batch 2 pilot (origF40 / origF41) ===\n\n");

    namespace fs = std::filesystem;
    const std::string self = fs::absolute(argv[0]).string();

    for (int f = 0; f < kGoldenCount; ++f) {
        const GoldenFamily& fam = kGoldenFamilies[f];
        const std::string name = mapper_p3c_probe::variant_name(fam.variant);
        printf("\n--- legacy fingerprint: %s / %s ---\n", fam.key, name.c_str());
        std::vector<Record> live;
        if (!run_variant_child(self, fam.variant, live)) {
            printf("RESULT: FAILED\n");
            return 1;
        }
        const std::string path =
            std::string("fixtures/golden_") + fam.key + "_fingerprint.txt";
        Fixture fixture;
        fixture.key = fam.key;
        if (!read_fixture(path, fixture)) {
            check(false, std::string("cannot read ") + path);
            continue;
        }
        check(fixture.total == live.size() && live.size() == fam.steps,
              std::string(fam.key) + ": fixture total and step count (" +
              std::to_string(live.size()) + " steps)");
        auto it = fixture.variants.find(name);
        if (it == fixture.variants.end()) {
            check(false, std::string(fam.key) + "/" + name + ": board present in fixture");
            continue;
        }
        const auto& want = it->second;
        check(want.size() == live.size(),
              std::string(fam.key) + "/" + name + ": step count matches fixture");
        const size_t n = want.size() < live.size() ? want.size() : live.size();
        for (size_t s = 0; s < n; ++s) {
            const std::string label = std::string(fam.key) + "/" + name + "/" + want[s].label;
            if (live[s].label != want[s].label) {
                printf("      step %zu label mismatch: fixture %s, live %s\n",
                       s, want[s].label.c_str(), live[s].label.c_str());
                check(false, label);
                continue;
            }
            if (live[s].snapshot == want[s].snapshot) {
                check(true, label);
            } else {
                printf("      fixture: %s\n      live:    %s\n",
                       want[s].snapshot.c_str(), live[s].snapshot.c_str());
                check(false, label);
            }
        }
    }

    abi_check_f40();
    abi_check_f41();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
