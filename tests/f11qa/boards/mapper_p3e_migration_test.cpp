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
// mapper_p3e_migration_test.cpp -- P3 batch 3 worker A migration gate for
// origH01 (iNES 34 / 82 / 99 / 125 (LH32) / 156 / 177 / 246 and UNIF KS7012,
// board code 630).
//
// Two legs:
//
// 1. Behavioural fingerprint (READ-ONLY, no capture mode): every scenario of
//    mapper_b3a_anchor_probe.h runs in its own child process and the
//    aggregated steps are compared verbatim against the frozen legacy
//    fixture tests/fixtures/golden_origH01_fingerprint.txt.
// 2. Direct Rust mapper C ABI leg: fceux11_mapper_create / begin / power /
//    write / reset / resync / snapshot are called directly and the returned
//    plans, cells and snapshot body are asserted for all eight boards.

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_b3a_anchor_probe.h"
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

// Bridge-local handler ids of origH01 (constexpr in src/mapper_p3e_rust.cpp,
// same name and value in src/rust/crates/fceux11-mapper/src/boards/h01.rs).
constexpr uint8_t kH01M34Write = 232;
constexpr uint8_t kH01M82Write = 233;
constexpr uint8_t kH01M99Write = 234;
constexpr uint8_t kH01M125Write = 235;
constexpr uint8_t kH01M156Write = 236;
constexpr uint8_t kH01M177Write = 237;
constexpr uint8_t kH01M246Write = 238;
constexpr uint8_t kH01Ks7012Write = 239;

std::string quote_arg(const std::string& s) {
    return std::string(1, '"') + s + std::string(1, '"');
}

// ---------------------------------------------------------------------------
// Leg 1: frozen fingerprint through the shared b3a probe driver
// ---------------------------------------------------------------------------

int run_child(const std::string& scenario, const std::string& out_path) {
    const mapper_b3a_anchor_probe::ScenarioDef* def = nullptr;
    for (const auto& sc : mapper_b3a_anchor_probe::scenarios()) {
        if (scenario == sc.name) {
            def = &sc;
            break;
        }
    }
    if (!def) {
        printf("FAIL: unknown scenario %s\n", scenario.c_str());
        return 2;
    }
    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 2;
    }
    const std::vector<mapper_b3a_anchor_probe::Step> steps =
        mapper_b3a_anchor_probe::drive(*def);
    std::ofstream out(out_path, std::ios::trunc);
    if (!out) {
        printf("FAIL: cannot write %s\n", out_path.c_str());
        fceu11::Kill();
        return 3;
    }
    for (const auto& s : steps) {
        out << s.label << ' ' << s.snapshot << "\n";
    }
    out.flush();
    fceu11::Kill();
    return out ? 0 : 4;
}

bool read_fixture(const std::string& path, std::vector<Record>& out,
                  int& scene_count) {
    std::ifstream in(path);
    if (!in) return false;
    out.clear();
    scene_count = 0;
    std::string line;
    std::string current;
    bool have_scenes = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("scenes ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag;
            ss >> tag >> scene_count;
            have_scenes = true;
            continue;
        }
        if (line.rfind("scene ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag;
            int n = 0;
            ss >> tag >> current >> n;
            continue;
        }
        std::istringstream ss(line);
        Record rec;
        if (ss >> rec.label >> rec.snapshot) {
            out.push_back(Record{current + "_" + rec.label, rec.snapshot});
        }
    }
    return have_scenes && !out.empty();
}

void leg1_fingerprint(const std::string& self) {
    namespace fs = std::filesystem;
    std::vector<Record> live;
    int scenes = 0;
    for (const auto& sc : mapper_b3a_anchor_probe::scenarios()) {
        if (std::strcmp(sc.family, "origH01") != 0) continue;
        const fs::path tmp = fs::temp_directory_path() /
            ("fceux11_p3e_mig_" + std::string(sc.name) + "_" +
             std::to_string(static_cast<unsigned long>(std::time(nullptr))) +
             ".txt");
        std::error_code ec;
        fs::remove(tmp, ec);
        const std::string inner = quote_arg(self) + " --scenario " +
                                  sc.name + " --out " +
                                  quote_arg(tmp.string());
        const std::string cmd = "cmd /c " + quote_arg(inner);
        const int rc = std::system(cmd.c_str());
        if (rc != 0) {
            check(false, std::string("origH01/") + sc.name +
                  ": child exited cleanly");
            continue;
        }
        std::ifstream in(tmp);
        if (!in) {
            check(false, std::string("origH01/") + sc.name +
                  ": child produced an output file");
            continue;
        }
        std::string line;
        size_t n = 0;
        while (std::getline(in, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            if (line.empty()) continue;
            std::istringstream ss(line);
            Record rec;
            if (ss >> rec.label >> rec.snapshot) {
                live.push_back(Record{sc.name + std::string("_") + rec.label,
                                      rec.snapshot});
                ++n;
            }
        }
        in.close();
        fs::remove(tmp, ec);
        check(n > 0, std::string("origH01/") + sc.name +
              ": scenario produced steps (" + std::to_string(n) + ")");
        ++scenes;
    }

    std::vector<Record> want;
    int fixture_scenes = 0;
    const std::string path = "fixtures/golden_origH01_fingerprint.txt";
    const bool loaded = read_fixture(path, want, fixture_scenes);
    check(loaded, "origH01 golden fixture is readable and non-empty");
    if (!loaded) return;
    check(fixture_scenes == scenes,
          "origH01 golden covers every scenario (" + std::to_string(scenes) + ")");
    check(want.size() == live.size(),
          "origH01 golden covers every step (" + std::to_string(live.size()) +
          " steps)");
    const size_t n = std::min(want.size(), live.size());
    for (size_t i = 0; i < n; ++i) {
        if (live[i].label != want[i].label) {
            printf("      step %zu label mismatch: fixture %s, live %s\n",
                   i, want[i].label.c_str(), live[i].label.c_str());
            check(false, want[i].label);
            continue;
        }
        if (live[i].snapshot == want[i].snapshot) {
            ++g_pass;
        } else {
            printf("      fixture: %s\n      live:    %s\n",
                   want[i].snapshot.c_str(), live[i].snapshot.c_str());
            check(false, want[i].label + " snapshot matches the frozen fixture");
        }
    }
}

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

const uint8_t* cell_ptr(const MapperInit& init, size_t idx) {
    if (!init.cells || idx >= init.cell_count || !init.cells[idx].ptr) {
        return nullptr;
    }
    return init.cells[idx].ptr;
}

bool create_board(uint32_t board, uint32_t mapper_number, MapperInit& init,
                  const std::string& tag) {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = board;
    s.mapper_number = mapper_number;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    std::memset(&init, 0, sizeof(init));
    const int rc = fceux11_mapper_create(&s, &init);
    check(rc == 0, tag + ": create rc");
    check(init.ctx != nullptr, tag + ": ctx non-null");
    return rc == 0 && init.ctx != nullptr;
}

void check_cells(const MapperInit& init,
                 const std::vector<const char*>& tags,
                 const std::vector<uint32_t>& lens,
                 const std::string& tag) {
    check(init.cell_count == tags.size(),
          tag + ": cell count is " + std::to_string(tags.size()));
    if (init.cell_count != tags.size() || !init.cells) return;
    for (size_t i = 0; i < tags.size(); ++i) {
        check(init.cells[i].tag && std::strcmp(init.cells[i].tag, tags[i]) == 0,
              tag + ": cell tag " + tags[i]);
        check(init.cells[i].len == lens[i],
              tag + ": cell len " + tags[i]);
    }
}

void check_begin(const MapperInit& init, uint32_t wram_len,
                 const std::string& tag) {
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 1,
          tag + ": begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             wram_len | 0x80000000u,
             tag + ": begin SetupPrgMapping(0x10, WRAM, " +
                 std::to_string(wram_len) + ", ram)");
}

void check_cheat_last(const Plan& plan, uint32_t pages, const std::string& tag) {
    const uint32_t idx = plan.len - 1;
    check_op(plan, idx, FCEUX11_MAPPER_OP_CHEAT_RAM, 1, pages, 0x6000,
             tag + ": FCEU_CheatAddRAM(" + std::to_string(pages) +
                 " pages, 0x6000, WRAM)");
}

uint32_t snap_mapper(const MapperInit& init, const std::string& tag) {
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(init.ctx, snap, sizeof(snap));
    check(n == 16, tag + ": snapshot length is 16");
    if (n != 16) return 0xDEADBEEFu;
    return static_cast<uint32_t>(snap[0]) |
           (static_cast<uint32_t>(snap[1]) << 8) |
           (static_cast<uint32_t>(snap[2]) << 16) |
           (static_cast<uint32_t>(snap[3]) << 24);
}

// iNES 34: WRAM(8192) + REGS(3); power defaults regs = {0, 0, 1}.
void abi_check_m34() {
    printf("\n--- direct ABI: origH01 / iNES 34 ---\n");
    MapperInit init;
    if (!create_board(34, 34, init, "H01/34")) return;
    check_cells(init, {"WRAM", "REGS"}, {8192u, 3u}, "H01/34");
    check_begin(init, 8192, "H01/34");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/34: power rc");
    check(plan.len == 9, "H01/34: power plan has 9 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/34: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "H01/34: Sync setprg32(0x8000, regs[0]=0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x0000, 0,
             "H01/34: Sync setchr4(0x0000, regs[1]=0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x1000, 1,
             "H01/34: Sync setchr4(0x1000, regs[2]=1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7ffc,
             "H01/34: install CartBR read 6000-7FFC");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7ffc,
             "H01/34: install CartBW write 6000-7FFC");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xffff,
             "H01/34: install CartBR read 8000-FFFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M34Write,
             0x7ffd, 0xffff, "H01/34: install write 232 at 7FFD-FFFF");
    check_cheat_last(plan, 8, "H01/34");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 0 &&
              cell_ptr(init, 1)[1] == 0 && cell_ptr(init, 1)[2] == 1,
          "H01/34: REGS = {0, 0, 1} after power");

    check(fceux11_mapper_write(init.ctx, 0x8000, 0x12, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/34: $8000 write emits 4 Sync ops");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             "H01/34: $8000 write -> setprg32(0x8000, 0x12)");
    check(fceux11_mapper_write(init.ctx, 0x7ffe, 0x22, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/34: $7FFE write emits 4 Sync ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x0000, 0x22,
             "H01/34: $7FFE write -> setchr4(0x0000, 0x22)");
    check(fceux11_mapper_write(init.ctx, 0x7fff, 0x33, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/34: $7FFF write emits 4 Sync ops");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR4, 0, 0x1000, 0x33,
             "H01/34: $7FFF write -> setchr4(0x1000, 0x33)");
    check(fceux11_mapper_write(init.ctx, 0x6000, 0x99, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/34: unhandled $6000 write still Syncs (4 ops)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x12,
             "H01/34: $6000 write leaves regs[0] = 0x12");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          "H01/34: resync plan = 4 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/34: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/34") == 34u,
          "H01/34: snapshot mapper_number = 34");
    fceux11_mapper_close(init.ctx);
}

// iNES 82: WRAM(8192) + REGS(9) + CTRL(1).
void abi_check_m82() {
    printf("\n--- direct ABI: origH01 / iNES 82 ---\n");
    MapperInit init;
    if (!create_board(82, 82, init, "H01/82")) return;
    check_cells(init, {"WRAM", "REGS", "CTRL"}, {8192u, 9u, 1u}, "H01/82");
    check_begin(init, 8192, "H01/82");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/82: power rc");
    check(plan.len == 16, "H01/82: power plan has 16 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             "H01/82: Sync setchr2(0x0000, regs[0]>>1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 0,
             "H01/82: Sync setchr2(0x0800, regs[1]>>1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1000, 0,
             "H01/82: Sync setchr1(0x1000, regs[2])");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1400, 0,
             "H01/82: Sync setchr1(0x1400, regs[3])");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1800, 0,
             "H01/82: Sync setchr1(0x1800, regs[4])");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x1c00, 0,
             "H01/82: Sync setchr1(0x1c00, regs[5])");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/82: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             "H01/82: Sync setprg8(0x8000, regs[6])");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0,
             "H01/82: Sync setprg8(0xA000, regs[7])");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0,
             "H01/82: Sync setprg8(0xC000, regs[8])");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
             "H01/82: Sync setprg8(0xE000, ~0)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             "H01/82: Sync setmirror(ctrl & 1 = 0)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xffff,
             "H01/82: install CartBR read 6000-FFFF");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7fff,
             "H01/82: install CartBW write 6000-7FFF");
    check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M82Write,
             0x7ef0, 0x7efc, "H01/82: install write 233 at 7EF0-7EFC");
    check_cheat_last(plan, 8, "H01/82");

    check(fceux11_mapper_write(init.ctx, 0x7ef6, 0x03, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/82: $7EF6 write emits 12 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 0,
             "H01/82: ctrl=3 -> swap 0x1000 -> setchr2(0x1000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0,
             "H01/82: ctrl=3 -> swap 0x1000 -> setchr2(0x1800, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0,
             "H01/82: ctrl=3 -> setchr1(0x0000, 0)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             "H01/82: ctrl=3 -> setmirror(1)");
    check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 3,
          "H01/82: CTRL = V & 3 = 3");

    check(fceux11_mapper_write(init.ctx, 0x7efa, 0x88, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/82: $7EFA write emits 12 Sync ops");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x22,
             "H01/82: $7EFA write -> regs[6] = 0x88>>2 = 0x22");
    check(fceux11_mapper_write(init.ctx, 0x7ef5, 0x09, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/82: $7EF5 write emits 12 Sync ops");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[5] == 0x09,
          "H01/82: $7EF5 write -> regs[5] = 0x09");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 12,
          "H01/82: resync plan = 12 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/82: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/82") == 82u,
          "H01/82: snapshot mapper_number = 82");
    fceux11_mapper_close(init.ctx);
}

// iNES 99: WRAM(8192) + LATC(1); the $4016 write latches and Syncs.
void abi_check_m99() {
    printf("\n--- direct ABI: origH01 / iNES 99 ---\n");
    MapperInit init;
    if (!create_board(99, 99, init, "H01/99")) return;
    check_cells(init, {"WRAM", "LATC"}, {8192u, 1u}, "H01/99");
    check_begin(init, 8192, "H01/99");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/99: power rc");
    check(plan.len == 8, "H01/99: power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "H01/99: Sync setchr8((latch>>2)&1 = 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/99: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "H01/99: Sync setprg32(0x8000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0,
             "H01/99: Sync setprg8(0x8000, latch & 4 = 0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M99Write,
             0x4016, 0x4016, "H01/99: install write 234 at 4016");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xffff,
             "H01/99: install CartBR read 6000-FFFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7fff,
             "H01/99: install CartBW write 6000-7FFF");
    check_cheat_last(plan, 8, "H01/99");

    check(fceux11_mapper_write(init.ctx, 0x4016, 0x07, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/99: $4016 write emits 4 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 1,
             "H01/99: latch=7 -> setchr8((7>>2)&1 = 1)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 4,
             "H01/99: latch=7 -> setprg8(0x8000, 7 & 4 = 4)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 7,
          "H01/99: LATC = 7");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          "H01/99: resync plan = 4 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/99: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/99") == 99u,
          "H01/99: snapshot mapper_number = 99");
    fceux11_mapper_close(init.ctx);
}

// iNES 125 / UNIF LH32: WRAM(8192) + REG(1).
void abi_check_m125() {
    printf("\n--- direct ABI: origH01 / iNES 125 (LH32) ---\n");
    MapperInit init;
    if (!create_board(125, 125, init, "H01/125")) return;
    check_cells(init, {"WRAM", "REG"}, {8192u, 1u}, "H01/125");
    check_begin(init, 8192, "H01/125");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/125: power rc");
    check(plan.len == 10, "H01/125: power plan has 10 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0,
             "H01/125: Sync setprg8(0x6000, reg=0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFFFFFFFCu,
             "H01/125: Sync setprg8(0x8000, ~3)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xa000, 0xFFFFFFFDu,
             "H01/125: Sync setprg8(0xa000, ~2)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0xc000, 0,
             "H01/125: Sync setprg8r(0x10, 0xc000, 0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xe000, 0xFFFFFFFFu,
             "H01/125: Sync setprg8(0xe000, ~0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "H01/125: Sync setchr8(0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xffff,
             "H01/125: install CartBR read 6000-FFFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0xc000, 0xdfff,
             "H01/125: install CartBW write C000-DFFF");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M125Write,
             0x6000, 0x6000, "H01/125: install write 235 at 6000");
    check_cheat_last(plan, 8, "H01/125");

    check(fceux11_mapper_write(init.ctx, 0x6000, 0x05, 0, &plan) == 0 &&
              plan.len == 6,
          "H01/125: $6000 write emits 6 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 5,
             "H01/125: write $6000 0x05 -> setprg8(0x6000, 5)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 5,
          "H01/125: REG = 5");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 6,
          "H01/125: resync plan = 6 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/125: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/125") == 125u,
          "H01/125: snapshot mapper_number = 125");
    fceux11_mapper_close(init.ctx);
}

// iNES 156: WRAM(8192) + PREG/CRGL/CRGH/MIRR; Reset zeroes without Sync.
void abi_check_m156() {
    printf("\n--- direct ABI: origH01 / iNES 156 ---\n");
    MapperInit init;
    if (!create_board(156, 156, init, "H01/156")) return;
    check_cells(init, {"WRAM", "PREG", "CRGL", "CRGH", "MIRR"},
                {8192u, 1u, 8u, 8u, 1u}, "H01/156");
    check_begin(init, 8192, "H01/156");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/156: power rc");
    check(plan.len == 16, "H01/156: power plan has 16 ops");
    for (uint32_t i = 0; i < 8; ++i) {
        check_op(plan, i, FCEUX11_MAPPER_OP_SETCHR1, 0, i << 10, 0,
                 "H01/156: Sync setchr1(page " + std::to_string(i) +
                     ", chrlo|chrhi<<8 = 0)");
    }
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/156: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             "H01/156: Sync setprg16(0x8000, prg=0)");
    check_op(plan, 10, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
             "H01/156: Sync setprg16(0xC000, ~0)");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 2, 0,
             "H01/156: Sync mirrisused=0 -> setmirror(MI_0 = MirrorMode::Mode0 = 2)");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0xffff,
             "H01/156: install CartBR read 6000-FFFF");
    check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7fff,
             "H01/156: install CartBW write 6000-7FFF");
    check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M156Write,
             0xc000, 0xcfff, "H01/156: install write 236 at C000-CFFF");
    check_cheat_last(plan, 8, "H01/156");

    check(fceux11_mapper_write(init.ctx, 0xC000, 0x11, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/156: $C000 write emits 12 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x11,
             "H01/156: chrlo[0] = 0x11 -> setchr1(0x0000, 0x11)");
    check(fceux11_mapper_write(init.ctx, 0xC004, 0x01, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/156: $C004 write emits 12 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR1, 0, 0x0000, 0x0111,
             "H01/156: chrhi[0] = 0x01 -> setchr1(0x0000, 0x0111)");
    check(fceux11_mapper_write(init.ctx, 0xC014, 0x01, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/156: $C014 write emits 12 Sync ops");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             "H01/156: mirr=1, mirrisused=1 -> setmirror(1 ^ 1 = 0)");
    check(fceux11_mapper_write(init.ctx, 0xC014, 0x00, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/156: second $C014 write emits 12 Sync ops");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             "H01/156: mirr=0, mirrisused=1 -> setmirror(0 ^ 1 = 1)");
    check(fceux11_mapper_write(init.ctx, 0xC010, 0x03, 0, &plan) == 0 &&
              plan.len == 12,
          "H01/156: $C010 write emits 12 Sync ops");
    check_op(plan, 9, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 3,
             "H01/156: prg = 3 -> setprg16(0x8000, 3)");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/156: reset plan is empty (legacy Reset does not Sync)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0 &&
              cell_ptr(init, 2) && cell_ptr(init, 2)[0] == 0 &&
              cell_ptr(init, 3) && cell_ptr(init, 3)[0] == 0 &&
              cell_ptr(init, 4) && *cell_ptr(init, 4) == 0,
          "H01/156: reset zeroes PREG/CRGL/CRGH/MIRR");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 12,
          "H01/156: resync plan = 12 Sync ops after reset");
    check_op(plan, 11, FCEUX11_MAPPER_OP_SETMIRROR, 0, 2, 0,
             "H01/156: mirrisused cleared by reset -> setmirror(MI_0 = 2)");
    check(snap_mapper(init, "H01/156") == 156u,
          "H01/156: snapshot mapper_number = 156");
    fceux11_mapper_close(init.ctx);
}

// iNES 177: WRAM(8192) + REG(1).
void abi_check_m177() {
    printf("\n--- direct ABI: origH01 / iNES 177 ---\n");
    MapperInit init;
    if (!create_board(177, 177, init, "H01/177")) return;
    check_cells(init, {"WRAM", "REG"}, {8192u, 1u}, "H01/177");
    check_begin(init, 8192, "H01/177");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/177: power rc");
    check(plan.len == 9, "H01/177: power plan has 9 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "H01/177: Sync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/177: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "H01/177: Sync setprg32(0x8000, reg & 0x1f = 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
             "H01/177: Sync setmirror(((reg & 0x20) >> 5) ^ 1 = 1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7fff,
             "H01/177: install CartBR read 6000-7FFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7fff,
             "H01/177: install CartBW write 6000-7FFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xffff,
             "H01/177: install CartBR read 8000-FFFF");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M177Write,
             0x8000, 0xffff, "H01/177: install write 237 at 8000-FFFF");
    check_cheat_last(plan, 8, "H01/177");

    check(fceux11_mapper_write(init.ctx, 0x8000, 0x3F, 0, &plan) == 0 &&
              plan.len == 4,
          "H01/177: $8000 write emits 4 Sync ops");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x1F,
             "H01/177: reg=0x3F -> setprg32(0x8000, 0x1F)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
             "H01/177: reg=0x3F -> setmirror(1 ^ 1 = 0)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0x3F,
          "H01/177: REG = 0x3F");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
          "H01/177: resync plan = 4 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/177: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/177") == 177u,
          "H01/177: snapshot mapper_number = 177");
    fceux11_mapper_close(init.ctx);
}

// iNES 246: WRAM(2048) + REGS(8); Sync opens with the op-27 setprg2r.
void abi_check_m246() {
    printf("\n--- direct ABI: origH01 / iNES 246 ---\n");
    MapperInit init;
    if (!create_board(246, 246, init, "H01/246")) return;
    check_cells(init, {"WRAM", "REGS"}, {2048u, 8u}, "H01/246");
    check_begin(init, 2048, "H01/246");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/246: power rc");
    check(plan.len == 14, "H01/246: power plan has 14 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0x10, 0x6800, 0,
             "H01/246: Sync setprg2r(0x10, 0x6800, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xFF,
             "H01/246: Sync setprg8(0x8000, regs[0]=~0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xFF,
             "H01/246: Sync setprg8(0xA000, regs[1]=~0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xFF,
             "H01/246: Sync setprg8(0xC000, regs[2]=~0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFF,
             "H01/246: Sync setprg8(0xE000, regs[3]=~0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             "H01/246: Sync setchr2(0x0000, regs[4]=0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 0,
             "H01/246: Sync setchr2(0x0800, regs[5]=0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 0,
             "H01/246: Sync setchr2(0x1000, regs[6]=0)");
    check_op(plan, 8, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0,
             "H01/246: Sync setchr2(0x1800, regs[7]=0)");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01M246Write,
             0x6000, 0x67ff, "H01/246: install write 238 at 6000-67FF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6800, 0x6fff,
             "H01/246: install CartBR read 6800-6FFF");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6800, 0x6fff,
             "H01/246: install CartBW write 6800-6FFF");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xffff,
             "H01/246: install CartBR read 8000-FFFF");
    check_cheat_last(plan, 2, "H01/246");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 0xFF &&
              cell_ptr(init, 1)[1] == 0xFF && cell_ptr(init, 1)[2] == 0xFF &&
              cell_ptr(init, 1)[3] == 0xFF && cell_ptr(init, 1)[4] == 0,
          "H01/246: REGS = {FF, FF, FF, FF, 0, 0, 0, 0} after power");

    check(fceux11_mapper_write(init.ctx, 0x6000, 0x01, 0, &plan) == 0 &&
              plan.len == 9,
          "H01/246: $6000 write emits 9 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0x10, 0x6800, 0,
             "H01/246: $6000 write re-emits setprg2r(0x10, 0x6800, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 1,
             "H01/246: regs[0] = 1 -> setprg8(0x8000, 1)");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 1,
          "H01/246: REGS[0] = 1");
    check(fceux11_mapper_write(init.ctx, 0x6800, 0x02, 0, &plan) == 0 &&
              plan.len == 9,
          "H01/246: $6800 write hits the board window too (9 ops)");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 2,
          "H01/246: $6800 write -> REGS[A & 7 = 0] = 2");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 9,
          "H01/246: resync plan = 9 Sync ops");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "H01/246: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "H01/246") == 246u,
          "H01/246: snapshot mapper_number = 246");
    fceux11_mapper_close(init.ctx);
}

// UNIF KS7012 (board code 630): WRAM(8192) + REGS(1).
void abi_check_ks7012() {
    printf("\n--- direct ABI: origH01 / UNIF KS7012 (630) ---\n");
    MapperInit init;
    if (!create_board(630, 0, init, "H01/630")) return;
    check_cells(init, {"WRAM", "REGS"}, {8192u, 1u}, "H01/630");
    check_begin(init, 8192, "H01/630");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_power(init.ctx, &plan) == 0, "H01/630: power rc");
    check(plan.len == 8, "H01/630: power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "H01/630: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
             "H01/630: Sync setprg32(0x8000, reg=~0 & 1 = 1)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "H01/630: Sync setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7fff,
             "H01/630: install CartBR read 6000-7FFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7fff,
             "H01/630: install CartBW write 6000-7FFF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xffff,
             "H01/630: install CartBR read 8000-FFFF");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_WRITE, kH01Ks7012Write,
             0x8000, 0xffff, "H01/630: install write 239 at 8000-FFFF");
    check_cheat_last(plan, 8, "H01/630");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0xFF,
          "H01/630: REG = ~0 after power");

    check(fceux11_mapper_write(init.ctx, 0xE0A0, 0x00, 0, &plan) == 0 &&
              plan.len == 3,
          "H01/630: $E0A0 write emits 3 Sync ops");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "H01/630: $E0A0 -> reg = 0 -> setprg32(0x8000, 0)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0,
          "H01/630: REG = 0 after $E0A0");
    check(fceux11_mapper_write(init.ctx, 0xEE36, 0x00, 0, &plan) == 0 &&
              plan.len == 3,
          "H01/630: $EE36 write emits 3 Sync ops");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
             "H01/630: $EE36 -> reg = 1 -> setprg32(0x8000, 1)");
    check(fceux11_mapper_write(init.ctx, 0x9000, 0x55, 0, &plan) == 0 &&
              plan.len == 0,
          "H01/630: write outside the two fixed addresses emits nothing");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 3,
          "H01/630: reset plan = 3 Sync ops (legacy Reset Syncs)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
             "H01/630: reset -> reg = ~0 -> setprg32(0x8000, 1)");
    check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0xFF,
          "H01/630: REG = ~0 after reset");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
          "H01/630: resync plan = 3 Sync ops");
    check(snap_mapper(init, "H01/630") == 0u,
          "H01/630: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 5 && std::strcmp(argv[1], "--scenario") == 0 &&
        std::strcmp(argv[3], "--out") == 0) {
        return run_child(argv[2], argv[4]);
    }

    printf("=== mapper P3 batch 3 worker A migration (origH01: 34/82/99/125/156/177/246/KS7012) ===\n");
    printf("\n--- leg 1: frozen fingerprint (read-only) ---\n");
    leg1_fingerprint(std::filesystem::absolute(argv[0]).string());

    abi_check_m34();
    abi_check_m82();
    abi_check_m99();
    abi_check_m125();
    abi_check_m156();
    abi_check_m177();
    abi_check_m246();
    abi_check_ks7012();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
