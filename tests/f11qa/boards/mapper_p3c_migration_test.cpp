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
// mapper_p3c_migration_test.cpp -- P3 batch 2 worker C migration gate for
// origF19 / origF20 / origF21 / origF43 / origF44 / origF45 / origF46 /
// origF49.
//
// Two legs:
//
// 1. Behavioural fingerprint (READ-ONLY, no capture mode): every board runs in
//    its own child process.  iNES 181/185/77/103 and UNIF 13in1JY110 /
//    Ghostbusters63in1 / KS7030 drive the shared mapper_p3c_anchor_probe.h
//    Driver and compare against fixtures/golden_origFxx_fingerprint.txt.  The
//    UNIF-only families RT-01 / DREAMTECH01 / NovelDiamond9999999in1 /
//    MARIO1-MALEE2 / SB-2000 drive mapper_p3d_anchor_probe.h:drive() and
//    compare against the same fixtures.
// 2. Direct Rust mapper C ABI leg: fceux11_mapper_create / power / write /
//    reset / resync / snapshot are called directly and the returned plans,
//    cells and snapshot body are asserted (one abi_check_fxx per migrated
//    family).

#include <algorithm>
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
#include "mapper_p3d_anchor_probe.h"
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

std::string quote_arg(const std::string& s) {
    return std::string(1, '"') + s + std::string(1, '"');
}

// ---------------------------------------------------------------------------
// Leg 1a: p3c probe driver (same sequence as the p3c anchor gate)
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
    case kMapper185: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x01); snap("w_8000_01");
        w(0xFFFF, 0x02); snap("w_ffff_02");
        w(0x9ABC, 0x13); snap("w_9abc_13");
        w(0xC000, 0x04); snap("w_c000_04");
        w(0x8000, 0x13); snap("w_8000_13");
        w(0x8000, 0x00); snap("w_8000_00");
        w(0x8000, 0x12); snap("w_8000_12");
        w(0x8000, 0x10); snap("w_8000_10");
        w(0x8000, 0xFF); snap("w_8000_ff");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0x8000, 0x13); snap("w_8000_13_final");
        w(0x8000, 0x01); snap("w_8000_01_final");
        snap("state_end", true);
        break;
    }

    case kMapper181: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x01); snap("w_8000_01");
        w(0xBFFF, 0x02); snap("w_bfff_02");
        w(0xFFFF, 0x03); snap("w_ffff_03");
        w(0x8000, 0xFE); snap("w_8000_fe");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0x8000, 0x80); snap("w_8000_80");
        w(0x8000, 0x03); snap("w_8000_03");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0x8000, 0x00); snap("w_8000_00");
        snap("state_end", true);
        break;
    }

    case kUnif13in1JY110: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x11); snap("prgb0_11");
        w(0x8001, 0x22); snap("prgb1_22");
        w(0x8002, 0x33); snap("prgb2_33");
        w(0x8003, 0x44); snap("prgb3_44");
        w(0x8004, 0x55); snap("w_8004_nocase");
        w(0xD003, 0x45); snap("bank_value_45");
        for (int m = 0; m < 8; ++m) {
            w(0xD000, static_cast<uint8_t>(m));
            snap("mode_" + std::to_string(m));
        }
        w(0xD000, 0x03); snap("mode_3_pinned");
        const uint8_t mir[5] = {0x00, 0x01, 0x02, 0x03, 0xFF};
        for (int i = 0; i < 5; ++i) {
            w(0xD001, mir[i]);
            snap("mir_" + hex_byte(mir[i]));
        }
        w(0xD002, 0x99); snap("w_d002_99");
        w(0xD004, 0xAA); snap("w_d004_nocase");
        w(0xE000, 0xBB); snap("w_e000_nocase");
        w(0x8002, 0x77); snap("prgb2_77_mode3");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0xD000, 0x05); snap("mode_5_final");
        snap("state_end", true);
        break;
    }

    case kMapper77: {
        snap("power");
        snap("state_power", true);
        const uint8_t lv[8] = {0x00, 0x01, 0x07, 0x10, 0x1F, 0x80, 0xF0, 0xFF};
        const uint32_t la[8] = {0x8000, 0xBFFF, 0xFFFF, 0xC123,
                                0x9000, 0x8000, 0xE000, 0xFFFF};
        for (int i = 0; i < 8; ++i) {
            w(la[i], lv[i]);
            snap("w_" + hex_byte(lv[i]));
        }
        d.ppu_write(2, 0, 0xA5); snap("ppu_w_p2_0");
        d.ppu_write(2, 1, 0x5A); snap("ppu_w_p2_1");
        d.ppu_write(3, 0, 0x3C); snap("ppu_w_p3_0");
        d.ppu_write(4, 0, 0x77); snap("ppu_w_p4_0");
        d.ppu_write(5, 0, 0x66); snap("ppu_w_p5_0");
        d.ppu_write(6, 0, 0x55); snap("ppu_w_p6_0");
        d.ppu_write(7, 0, 0x88); snap("ppu_w_p7_0");
        d.ppu_write(7, 0x3FF, 0x99); snap("ppu_w_p7_3ff");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0x8000, 0xFF); snap("w_ff_final");
        snap("state_end", true);
        break;
    }

    case kUnifGhostbusters63in1: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_00");
        w(0x8001, 0x00); snap("w_8001_00");
        w(0x8000, 0x20); snap("w_8000_20_prg16");
        w(0x8000, 0x0E); snap("w_8000_0e_prg32_7");
        w(0x8000, 0x1F); snap("w_8000_1f_prg32_15");
        w(0x8000, 0x3F); snap("w_8000_3f_prg16_31");
        w(0x8000, 0x40); snap("w_8000_40_mirror1");
        w(0x8001, 0x01); snap("w_8001_01_bank2_null");
        w(0x8001, 0x03); snap("w_8001_03_chr_noop");
        w(0xFFFF, 0x00); snap("w_ffff_reg1_00");
        w(0x8000, 0x80); snap("w_8000_80_bank1_read_db");
        w(0x8001, 0x01); snap("w_8001_01_bank3_null");
        w(0x8000, 0x80); snap("w_8000_80_bank3_null");
        d.reset(); snap("reset");
        snap("state_after_reset", true);
        w(0x8001, 0x00); snap("post_reset_w_reg1_00");
        w(0x8000, 0x3F); snap("restore_set_3f");
        snap("state_before_corrupt", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        snap("state_end", true);
        break;
    }

    case kMapper103: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x05); snap("reg0_05_else");
        w(0x8FFF, 0xFF); snap("reg0_ff_mask");
        w(0x9000, 0x11); snap("w_9000_nocase");
        w(0xE000, 0x00); snap("reg1_0_mir1");
        w(0xE000, 0x08); snap("reg1_1_mir0");
        w(0xEFFF, 0xF8); snap("reg1_f8_mask");
        w(0xF000, 0x00); snap("reg2_00_else");
        w(0xFFFF, 0x0F); snap("reg2_0f_else");
        w(0xFFFF, 0x10); snap("reg2_10_branch");
        w(0x8000, 0x05); snap("branch_reg0_05");
        w(0x8FFF, 0x03); snap("branch_reg0_03");
        w(0x9000, 0xAA); snap("branch_w9000_nocase");
        w(0xF000, 0x1F); snap("reg2_1f_branch");
        w(0xF000, 0xFF); snap("reg2_ff_branch");
        w(0xF000, 0x00); snap("reg2_00_else2");
        w(0x6000, 0xA1); snap("wram0_6000_a1");
        w(0x6005, 0xB2); snap("wram0_6005_b2");
        w(0x6C00, 0xC3); snap("wram0_6c00_c3");
        w(0x7FFF, 0xD4); snap("wram0_7fff_d4");
        w(0xB800, 0xE5); snap("wram1_b800_e5");
        w(0xB7FF, 0xEE); snap("w_b7ff_nocase");
        w(0xC000, 0xF6); snap("wram1_c000_f6");
        w(0xC800, 0x17); snap("wram1_c800_17");
        w(0xD000, 0x28); snap("wram1_d000_28");
        w(0xD7FF, 0x39); snap("wram1_d7ff_39");
        w(0xD800, 0xEE); snap("w_d800_nocase");
        w(0xF000, 0x10); snap("branch_map_6000_prg");
        w(0x6000, 0x5C); snap("hidden_wram_write");
        w(0xF000, 0x00); snap("else_reveals_wram");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0xE000, 0x00); snap("mir_toggle_final");
        snap("state_end", true);
        break;
    }

    case kUnifKS7030: {
        snap("power");
        snap("state_power", true);
        w(0x6000, 0x12); snap("wram0_6000_12");
        w(0x6005, 0x34); snap("wram0_6005_34");
        w(0x6BFF, 0x56); snap("wram0_6bff_56");
        w(0x6C00, 0xAA); snap("cartbw_6c00_ignored");
        w(0x6FFF, 0xBB); snap("cartbw_6fff_ignored");
        w(0x7000, 0xCC); snap("cartbw_7000_ignored");
        w(0x7FFF, 0xDD); snap("cartbw_7fff_ignored");
        w(0xB800, 0x66); snap("wram1_b800_66");
        w(0xBFFF, 0x67); snap("wram1_bfff_67");
        w(0xC000, 0x77); snap("cartbw_c000_ignored");
        w(0xCBFF, 0x78); snap("cartbw_cbff_ignored");
        w(0xCC00, 0x88); snap("wram1_cc00_88");
        w(0xD7FF, 0x99); snap("wram1_d7ff_99");
        w(0xB7FF, 0xEE); snap("w_b7ff_nocase");
        w(0xD800, 0xEE); snap("w_d800_nocase");
        w(0x8001, 0x00); snap("reg0_addr1");
        w(0x8007, 0x55); snap("reg0_addr7");
        w(0x8FFE, 0xAA); snap("reg0_addr6");
        w(0x8FFF, 0xBB); snap("reg0_addr7b");
        w(0x9000, 0x11); snap("reg1_addr0");
        w(0x9005, 0x22); snap("reg1_addr5");
        w(0x900F, 0x33); snap("reg1_addr15");
        w(0x9FFF, 0x44); snap("reg1_addr15b");
        w(0x9012, 0x55); snap("reg1_addr2");
        w(0xA000, 0x99); snap("w_a000_nocase");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_restored", true);
        w(0x8000, 0x00); snap("reg0_addr0_final");
        snap("state_end", true);
        break;
    }

    default:
        break;
    }
    return steps;
}

int run_child_p3c(int variant) {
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
        ("fceux11_p3c_mig_" + std::to_string(variant) + "_" +
         std::to_string(static_cast<unsigned long>(std::time(nullptr))) + ".txt");
    std::error_code ec;
    fs::remove(tmp, ec);
    const std::string inner = quote_arg(self) + " --p3c-child " +
                              std::to_string(variant) + " > " +
                              quote_arg(tmp.string()) + " 2> nul";
    const std::string cmd = "cmd /c " + quote_arg(inner);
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

struct P3cFamily {
    const char* key;
    int variant;
    size_t steps;
};

const P3cFamily kP3cFamilies[] = {
    {"origF19", mapper_p3c_probe::kMapper181, 17},
    {"origF19", mapper_p3c_probe::kMapper185, 20},
    {"origF19", mapper_p3c_probe::kUnif13in1JY110, 34},
    {"origF20", mapper_p3c_probe::kMapper77, 26},
    {"origF20", mapper_p3c_probe::kUnifGhostbusters63in1, 26},
    {"origF21", mapper_p3c_probe::kMapper103, 39},
    {"origF21", mapper_p3c_probe::kUnifKS7030, 35},
};
constexpr int kP3cCount =
    static_cast<int>(sizeof(kP3cFamilies) / sizeof(kP3cFamilies[0]));

void check_fixture_steps(const std::string& prefix,
                         const std::vector<Record>& want,
                         const std::vector<Record>& live) {
    check(want.size() == live.size(),
          prefix + ": step count matches fixture (" +
          std::to_string(live.size()) + " steps)");
    const size_t n = std::min(want.size(), live.size());
    for (size_t s = 0; s < n; ++s) {
        const std::string label = prefix + "/" + want[s].label;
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

void leg1_p3c(const std::string& self) {
    for (int f = 0; f < kP3cCount; ++f) {
        const P3cFamily& fam = kP3cFamilies[f];
        const std::string name = mapper_p3c_probe::variant_name(fam.variant);
        printf("\n--- p3c fingerprint: %s / %s ---\n", fam.key, name.c_str());
        std::vector<Record> live;
        if (!run_variant_child(self, fam.variant, live)) {
            check(false, std::string(fam.key) + "/" + name + ": child produced steps");
            continue;
        }
        const std::string path =
            std::string("fixtures/golden_") + fam.key + "_fingerprint.txt";
        Fixture fixture;
        fixture.key = fam.key;
        if (!read_fixture(path, fixture)) {
            check(false, std::string("cannot read ") + path);
            continue;
        }
        check(live.size() == fam.steps,
              std::string(fam.key) + "/" + name +
              ": live step count matches frozen count (" +
              std::to_string(live.size()) + " steps)");
        auto it = fixture.variants.find(name);
        if (it == fixture.variants.end()) {
            check(false, std::string(fam.key) + "/" + name +
                  ": board present in fixture");
            continue;
        }
        check_fixture_steps(std::string(fam.key) + "/" + name, it->second, live);
    }
}

// ---------------------------------------------------------------------------
// Leg 1b: p3d probe (UNIF-only families origF43 / 44 / 45 / 46 / 49)
// ---------------------------------------------------------------------------

int run_child_p3d(int scenario, const std::string& out_path) {
    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 2;
    }
    const std::vector<mapper_p3d_anchor_probe::Step> steps =
        mapper_p3d_anchor_probe::drive(scenario);
    std::ofstream out(out_path, std::ios::trunc);
    if (!out) {
        printf("FAIL: cannot write %s\n", out_path.c_str());
        fceu11::Kill();
        return 3;
    }
    for (const mapper_p3d_anchor_probe::Step& s : steps) {
        out << s.label << ' ' << s.snapshot << std::endl;
    }
    out.flush();
    fceu11::Kill();
    return out ? 0 : 4;
}

bool run_p3d_child(const std::string& self, int scenario, const std::string& key,
                   std::vector<Record>& out) {
    namespace fs = std::filesystem;
    const fs::path tmp = fs::temp_directory_path() /
        ("fceux11_p3c_mig_p3d_" + std::to_string(scenario) + "_" +
         std::to_string(static_cast<unsigned long>(std::time(nullptr))) + ".txt");
    std::error_code ec;
    fs::remove(tmp, ec);
    const std::string inner = quote_arg(self) + " --p3d-child " +
                              std::to_string(scenario) + " --out " +
                              quote_arg(tmp.string());
    const std::string cmd = "cmd /c " + quote_arg(inner);
    const int rc = std::system(cmd.c_str());
    if (rc != 0) {
        printf("FAIL: p3d child %s exited with %d\n", key.c_str(), rc);
        return false;
    }
    std::ifstream in(tmp);
    if (!in) {
        printf("FAIL: p3d child %s produced no output file\n", key.c_str());
        return false;
    }
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty()) continue;
        std::istringstream ss(line);
        Record rec;
        ss >> rec.label >> rec.snapshot;
        if (rec.label.empty()) continue;
        rec.label = key + "_" + rec.label;
        out.push_back(rec);
    }
    in.close();
    fs::remove(tmp, ec);
    return !out.empty();
}

bool read_fixture_p3d(const std::string& path, std::vector<Record>& out) {
    std::ifstream in(path);
    if (!in) return false;
    std::string line;
    bool have_steps = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("steps ", 0) == 0) {
            have_steps = true;
            continue;
        }
        if (!have_steps) continue;
        std::istringstream ss(line);
        Record rec;
        ss >> rec.label >> rec.snapshot;
        if (!rec.label.empty()) out.push_back(rec);
    }
    return !out.empty();
}

struct P3dFamily {
    const char* key;
    const char* prefix;
    int scenario;
    size_t steps;
};

const P3dFamily kP3dFamilies[] = {
    {"origF43", "rt01", mapper_p3d_anchor_probe::SC_RT01, 5},
    {"origF44", "dream", mapper_p3d_anchor_probe::SC_DREAM, 15},
    {"origF45", "novel", mapper_p3d_anchor_probe::SC_NOVEL, 17},
    {"origF46", "malee", mapper_p3d_anchor_probe::SC_MALEE, 12},
    {"origF49", "sb2000", mapper_p3d_anchor_probe::SC_SB2000, 35},
};
constexpr int kP3dCount =
    static_cast<int>(sizeof(kP3dFamilies) / sizeof(kP3dFamilies[0]));

void leg1_p3d(const std::string& self) {
    for (int f = 0; f < kP3dCount; ++f) {
        const P3dFamily& fam = kP3dFamilies[f];
        printf("\n--- p3d fingerprint: %s / %s ---\n", fam.key, fam.prefix);
        std::vector<Record> live;
        if (!run_p3d_child(self, fam.scenario, fam.prefix, live)) {
            check(false, std::string(fam.key) + ": child produced steps");
            continue;
        }
        const std::string path =
            std::string("fixtures/golden_") + fam.key + "_fingerprint.txt";
        std::vector<Record> want;
        if (!read_fixture_p3d(path, want)) {
            check(false, std::string("cannot read ") + path);
            continue;
        }
        check(want.size() == fam.steps,
              std::string(fam.key) + ": fixture holds the frozen step count");
        check_fixture_steps(fam.key, want, live);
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
    if (!init.cells || idx >= init.cell_count || !init.cells[idx].ptr) return nullptr;
    return init.cells[idx].ptr;
}

uint32_t snap_mapper(const MapperInit& init, const char* tag) {
    uint8_t snap[16];
    std::memset(snap, 0xAA, sizeof(snap));
    const uint32_t n = fceux11_mapper_snapshot(init.ctx, snap, sizeof(snap));
    check(n == 16, std::string(tag) + ": snapshot length is 16");
    if (n != 16) return 0xDEADBEEFu;
    return static_cast<uint32_t>(snap[0]) |
           (static_cast<uint32_t>(snap[1]) << 8) |
           (static_cast<uint32_t>(snap[2]) << 16) |
           (static_cast<uint32_t>(snap[3]) << 24);
}

// Promise of each family is appended here as it migrates:
void abi_check_f19() {
    printf("\n--- direct ABI: origF19 (181 / 185 / UNIF 13in1JY110) ---\n");
    Plan plan;

    // ---- iNES 181: DREG toggles setchr8(0) / setchr8r(0x10, 0) on bit 0.
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 181;
        s.mapper_number = 181;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F19/181: create rc");
        check(init.ctx != nullptr, "F19/181: ctx non-null");
        check(init.cell_count == 1, "F19/181: one ex-state cell");
        if (init.cell_count == 1 && init.cells) {
            check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "DREG") == 0,
                  "F19/181: cell tag DREG");
            check(init.cells[0].len == 1, "F19/181: cell len 1");
        }
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F19/181: power rc");
        check(plan.len == 5, "F19/181: power plan has 5 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/181: power Sync setchr8(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F19/181: power setprg16(0x8000, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
                 "F19/181: power setprg16(0xC000, ~0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F19_WRITE, 0x8000, 0xFFFF,
                 "F19/181: power install write handler 210");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F19/181: power install CartBR read");
        check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0,
              "F19/181: DREG = 0 after power");

        check(fceux11_mapper_write(init.ctx, 0xBFFF, 0x01, 0, &plan) == 0,
              "F19/181: write $BFFF rc");
        check(plan.len == 1, "F19/181: DREG&1 -> one Sync op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/181: Sync setchr8r(0x10, 0)");
        check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0x01,
              "F19/181: DREG = 0x01");

        check(fceux11_mapper_write(init.ctx, 0x8000, 0xFE, 0, &plan) == 0,
              "F19/181: write $8000 0xFE rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/181: even DREG -> setchr8(0)");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x80, 0, &plan) == 0,
              "F19/181: write $8000 0x80 rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/181: 0x80 (bit0 clear) -> setchr8(0)");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 1,
              "F19/181: resync plan = 1 Sync op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/181: resync setchr8(0) (DREG 0x80)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F19/181: reset plan is empty (no legacy Reset)");
        check(snap_mapper(init, "F19/181") == 181u,
              "F19/181: snapshot mapper_number = 181");
        fceux11_mapper_close(init.ctx);
    }

    // ---- iNES 185: setchr8(0) iff ((DREG & 3) != 0 && DREG != 0x13).
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 185;
        s.mapper_number = 185;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F19/185: create rc");
        check(init.ctx != nullptr, "F19/185: ctx non-null");
        check(init.cell_count == 1, "F19/185: one ex-state cell");
        if (init.cell_count == 1 && init.cells) {
            check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "DREG") == 0,
                  "F19/185: cell tag DREG");
        }
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F19/185: power rc");
        check(plan.len == 5, "F19/185: power plan has 5 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/185: power Sync setchr8r(0x10, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
                 "F19/185: power setprg16(0x8000, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0xFFFFFFFFu,
                 "F19/185: power setprg16(0xC000, ~0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F19_WRITE, 0x8000, 0xFFFF,
                 "F19/185: power install write handler 210");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F19/185: power install CartBR read");

        check(fceux11_mapper_write(init.ctx, 0x9ABC, 0x02, 0, &plan) == 0,
              "F19/185: write $9ABC 0x02 rc");
        check(plan.len == 1, "F19/185: write plan = 1 Sync op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/185: DREG 0x02 -> setchr8(0)");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x13, 0, &plan) == 0,
              "F19/185: write $8000 0x13 rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/185: DREG 0x13 -> setchr8r(0x10, 0)");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x04, 0, &plan) == 0,
              "F19/185: write $8000 0x04 rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/185: DREG 0x04 -> setchr8r(0x10, 0)");
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x00, 0, &plan) == 0,
              "F19/185: write $8000 0x00 rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/185: DREG 0x00 -> setchr8r(0x10, 0)");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 1,
              "F19/185: resync plan = 1 Sync op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F19/185: resync setchr8r(0x10, 0)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F19/185: reset plan is empty");
        check(snap_mapper(init, "F19/185") == 185u,
              "F19/185: snapshot mapper_number = 185");
        fceux11_mapper_close(init.ctx);
    }

    // ---- UNIF 13in1JY110 (board 609): BNM / BMV / PRGB, switch with two
    // fallthroughs, exact-address write decode and unconditional Sync.
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 609;
        s.mapper_number = 0;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F19/609: create rc");
        check(init.ctx != nullptr, "F19/609: ctx non-null");
        check(init.cell_count == 3, "F19/609: three ex-state cells");
        if (init.cell_count == 3 && init.cells) {
            const char* tags[3] = {"BNM", "BMV", "PRGB"};
            const uint32_t lens[3] = {1, 1, 4};
            for (int i = 0; i < 3; ++i) {
                check(init.cells[i].tag &&
                          std::strcmp(init.cells[i].tag, tags[i]) == 0,
                      std::string("F19/609: cell tag ") + tags[i]);
                check(init.cells[i].len == lens[i],
                      std::string("F19/609: cell len ") + tags[i]);
            }
        }
        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F19/609: power rc");
        check(plan.len == 4, "F19/609: power plan has 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 "F19/609: power setprg32(0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F19/609: power setchr8(0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F19_WRITE, 0x8000, 0xFFFF,
                 "F19/609: power install write handler 210");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F19/609: power install CartBR read");

        // PRGB0..3 = 0x11 / 0x22 / 0x33 / 0x44 (mode 0 -> setprg32(bv)).
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x11, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: PRGB0 write -> mode 0 setprg32");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 "F19/609: mode 0 bv=0 setprg32(0x8000, 0)");
        check(fceux11_mapper_write(init.ctx, 0x8001, 0x22, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: PRGB1 write rc");
        check(fceux11_mapper_write(init.ctx, 0x8002, 0x33, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: PRGB2 write rc");
        check(fceux11_mapper_write(init.ctx, 0x8003, 0x44, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: PRGB3 write rc");
        check(fceux11_mapper_write(init.ctx, 0x8004, 0x55, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: $8004 not decoded but still Syncs");
        check(cell_ptr(init, 2) && cell_ptr(init, 2)[0] == 0x11 &&
                  cell_ptr(init, 2)[1] == 0x22 && cell_ptr(init, 2)[2] == 0x33 &&
                  cell_ptr(init, 2)[3] == 0x44,
              "F19/609: PRGB = 11 22 33 44 ($8004 ignored)");

        // BMV = 0x45 -> bv = 5; mode 0 -> setprg32(0x8000, 5).
        check(fceux11_mapper_write(init.ctx, 0xD003, 0x45, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: $D003 BMV write rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
                 "F19/609: mode 0 bv=5 setprg32(0x8000, 5)");

        // Mode 1 (falls through to case 4 then case 1 body):
        // setprg16(8000, ((8+5)>>1)+p1=6+0x22), setprg16(C000, 5>>1=2),
        // setprg32(8000, 8+5=13).
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x01, 0, &plan) == 0,
              "F19/609: $D000 BNM=1 rc");
        check(plan.len == 3, "F19/609: mode 1 emits 3 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x22u + 6u,
                 "F19/609: mode 1 setprg16(0x8000, 6 + PRGB1)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 2,
                 "F19/609: mode 1 setprg16(0xC000, 2)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 13,
                 "F19/609: mode 1 setprg32(0x8000, 13)");

        // $D001 -> setmirror(V & 3) then Sync (still mode 1).
        check(fceux11_mapper_write(init.ctx, 0xD001, 0x02, 0, &plan) == 0,
              "F19/609: $D001 mirror write rc");
        check(plan.len == 4, "F19/609: $D001 emits mirror + 3 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 2, 0,
                 "F19/609: setmirror(2)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 13,
                 "F19/609: $D001 still Syncs mode 1");

        // $D002 no-op register but Sync still runs.
        check(fceux11_mapper_write(init.ctx, 0xD002, 0x99, 0, &plan) == 0 &&
                  plan.len == 3,
              "F19/609: $D002 no-op but Syncs 3 ops");

        // Mode 2: p0>>2 = 0x11>>2 = 4, p1=0x22, p2=0x33, E000 ~0.
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x02, 0, &plan) == 0 &&
                  plan.len == 4,
              "F19/609: mode 2 emits 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11u >> 2,
                 "F19/609: mode 2 setprg8(0x8000, 0x11>>2=4)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22,
                 "F19/609: mode 2 setprg8(0xA000, PRGB1)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x33,
                 "F19/609: mode 2 setprg8(0xC000, PRGB2)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
                 "F19/609: mode 2 setprg8(0xE000, ~0)");

        // Mode 3: raw PRGB values.
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x03, 0, &plan) == 0 &&
                  plan.len == 4,
              "F19/609: mode 3 emits 4 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11,
                 "F19/609: mode 3 setprg8(0x8000, PRGB0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0x44,
                 "F19/609: mode 3 setprg8(0xE000, PRGB3)");

        // Mode 4 like mode 0: setprg32(0x8000, 8 + bv = 13).
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x04, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: mode 4 emits 1 op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 13,
                 "F19/609: mode 4 setprg32(0x8000, 13)");

        // Mode 5 (falls through to case 2): 2 PRG16 ops + 4 PRG8 ops.
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x05, 0, &plan) == 0 &&
                  plan.len == 6,
              "F19/609: mode 5 emits 6 ops (fallthrough to case 2)");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0x22u + 6u,
                 "F19/609: mode 5 setprg16(0x8000, 6 + PRGB1)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0x44u + 6u,
                 "F19/609: mode 5 setprg16(0xC000, 6 + PRGB3)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0x11u >> 2,
                 "F19/609: mode 5 falls through to setprg8(0x8000, 0x11>>2=4)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0x22,
                 "F19/609: mode 5 setprg8(0xA000, PRGB1)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0x33,
                 "F19/609: mode 5 setprg8(0xC000, PRGB2)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xFFFFFFFFu,
                 "F19/609: mode 5 last op setprg8(0xE000, ~0)");

        // Modes 6 and 7 emit nothing.
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x06, 0, &plan) == 0 &&
                  plan.len == 0,
              "F19/609: mode 6 emits an empty plan");
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x07, 0, &plan) == 0 &&
                  plan.len == 0,
              "F19/609: mode 7 emits an empty plan");

        // $D001 with 0xFF -> setmirror(3), Sync still empty in mode 7.
        check(fceux11_mapper_write(init.ctx, 0xD001, 0xFF, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: $D001 0xFF emits only setmirror in mode 7");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETMIRROR, 0, 3, 0,
                 "F19/609: setmirror(3)");

        // $E000 is never decoded: no state change and an empty mode-7 Sync.
        check(fceux11_mapper_write(init.ctx, 0xE000, 0xBB, 0, &plan) == 0 &&
                  plan.len == 0,
              "F19/609: $E000 write is a no-op in mode 7");

        // Back to mode 0: setprg32(0x8000, 5), then resync repeats it.
        check(fceux11_mapper_write(init.ctx, 0xD000, 0x00, 0, &plan) == 0 &&
                  plan.len == 1,
              "F19/609: mode 0 write rc");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
                 "F19/609: mode 0 setprg32(0x8000, 5)");
        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 1,
              "F19/609: resync plan = 1 Sync op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 5,
                 "F19/609: resync setprg32(0x8000, 5)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F19/609: reset plan is empty");

        check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0,
              "F19/609: BNM = 0 (mode restored)");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0x45,
              "F19/609: BMV = 0x45");
        check(cell_ptr(init, 2) && cell_ptr(init, 2)[0] == 0x11 &&
                  cell_ptr(init, 2)[3] == 0x44,
              "F19/609: PRGB retained");
        check(snap_mapper(init, "F19/609") == 0u,
              "F19/609: snapshot mapper_number = 0 (UNIF)");
        fceux11_mapper_close(init.ctx);
    }
}

// P3 batch 2 worker C (origF20): iNES 77 + UNIF Ghostbusters63in1 (board
// 610).
void abi_check_f20() {
    printf("\n--- direct ABI: origF20 (77 / UNIF Ghostbusters63in1) ---\n");
    Plan plan;

    // ---- iNES 77: CRAM(6144) + LATC(1), begin op 23, power resets LATC and
    // installs read CartBR + write handler 211.
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 77;
        s.mapper_number = 77;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F20/77: create rc");
        check(init.ctx != nullptr, "F20/77: ctx non-null");
        check(init.cell_count == 2, "F20/77: two ex-state cells");
        if (init.cell_count == 2 && init.cells) {
            check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "CRAM") == 0,
                  "F20/77: cell 0 tag CRAM");
            check(init.cells[0].len == 6144, "F20/77: CRAM len 6144");
            check(init.cells[0].ptr != nullptr, "F20/77: CRAM buffer non-null");
            check(init.cells[1].tag && std::strcmp(init.cells[1].tag, "LATC") == 0,
                  "F20/77: cell 1 tag LATC");
            check(init.cells[1].len == 1, "F20/77: LATC len 1");
        }
        check(fceux11_mapper_begin(init.ctx, &plan) == 0, "F20/77: begin rc");
        check(plan.len == 1, "F20/77: begin plan has 1 op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING, 0x10, 1,
                 6144u | 0x80000000u,
                 "F20/77: begin SetupChrMapping(0x10, CRAM, 6144, ram)");

        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F20/77: power rc");
        check(plan.len == 6, "F20/77: power plan has 6 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
                 "F20/77: power setprg32(0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
                 "F20/77: power setchr2(0x0000, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR2R, 0x10, 0x0800, 2,
                 "F20/77: power setchr2r(0x10, 0x0800, 2)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR4R, 0x10, 0x1000, 0,
                 "F20/77: power setchr4r(0x10, 0x1000, 0)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F20/77: power install CartBR read");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE, 0x8000, 0xFFFF,
                 "F20/77: power install write handler 211");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0,
              "F20/77: LATC = 0 after power");

        check(fceux11_mapper_write(init.ctx, 0xBFFF, 0x5A, 0, &plan) == 0,
              "F20/77: write $BFFF 0x5A rc");
        check(plan.len == 4, "F20/77: write plan = 4 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x5A & 7,
                 "F20/77: Sync setprg32(0x8000, LATC & 7)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0x5A >> 4,
                 "F20/77: Sync setchr2(0x0000, LATC >> 4)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR2R, 0x10, 0x0800, 2,
                 "F20/77: Sync setchr2r(0x10, 0x0800, 2)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR4R, 0x10, 0x1000, 0,
                 "F20/77: Sync setchr4r(0x10, 0x1000, 0)");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0x5A,
              "F20/77: LATC = 0x5A");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
              "F20/77: resync plan = 4 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0x5A & 7,
                 "F20/77: resync setprg32 from live LATC");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F20/77: reset plan is empty (no legacy Reset)");
        check(snap_mapper(init, "F20/77") == 77u,
              "F20/77: snapshot mapper_number = 77");
        fceux11_mapper_close(init.ctx);
    }

    // ---- UNIF Ghostbusters63in1 (board 610): CROM(8192) + REGS(2) +
    // BANK(1), begin op 22, power clears REGS but not BANK, Reset clears REGS
    // only (no Sync).
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 610;
        s.mapper_number = 0;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F20/610: create rc");
        check(init.ctx != nullptr, "F20/610: ctx non-null");
        check(init.cell_count == 3, "F20/610: three ex-state cells");
        if (init.cell_count == 3 && init.cells) {
            const char* tags[3] = {"CROM", "REGS", "BANK"};
            const uint32_t lens[3] = {8192, 2, 1};
            for (int i = 0; i < 3; ++i) {
                check(init.cells[i].tag &&
                          std::strcmp(init.cells[i].tag, tags[i]) == 0,
                      std::string("F20/610: cell tag ") + tags[i]);
                check(init.cells[i].len == lens[i],
                      std::string("F20/610: cell len ") + tags[i]);
            }
        }
        check(fceux11_mapper_begin(init.ctx, &plan) == 0, "F20/610: begin rc");
        check(plan.len == 1, "F20/610: begin plan has 1 op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1, 8192u,
                 "F20/610: begin SetupPrgMapping(0x10, CROM, 8192, 0)");

        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F20/610: power rc");
        check(plan.len == 5, "F20/610: power plan has 5 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32R, 0, 0x8000, 0,
                 "F20/610: power setprg32r(chip 0, 0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F20/610: power setchr8(0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F20/610: power setmirror(0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ, 0x8000, 0xFFFF,
                 "F20/610: power install read handler 213");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE, 0x8000, 0xFFFF,
                 "F20/610: power install write handler 212");

        check(fceux11_mapper_write(init.ctx, 0x8000, 0x3F, 0, &plan) == 0,
              "F20/610: write $8000 0x3F rc");
        check(plan.len == 4, "F20/610: reg0=0x3F emits 4 ops (PRG16 mode)");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0x8000, 0x1F,
                 "F20/610: setprg16r(chip 0, 0x8000, 0x1F)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 0, 0xC000, 0x1F,
                 "F20/610: setprg16r(chip 0, 0xC000, 0x1F)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F20/610: reg1 bit1 clear -> setchr8(0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F20/610: mirror = (reg0 & 0x40) >> 6 = 0");

        check(fceux11_mapper_write(init.ctx, 0x8001, 0x03, 0, &plan) == 0,
              "F20/610: write $8001 0x03 rc");
        check(plan.len == 4, "F20/610: reg1=0x03 emits 4 ops (bank=2 -> chip 1)");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16R, 1, 0x8000, 0x1F,
                 "F20/610: bank 2 -> chip 1 setprg16r(0x8000, 0x1F)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16R, 1, 0xC000, 0x1F,
                 "F20/610: bank 2 -> chip 1 setprg16r(0xC000, 0x1F)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F20/610: reg1 bit1 set -> setchr8r(0x10, 0)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F20/610: mirror 0");
        check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 0x3F &&
                  cell_ptr(init, 1)[1] == 0x03,
              "F20/610: REGS = 3F 03");
        check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 2,
              "F20/610: BANK = 2");

        // reg0 = 0x40 -> PRG32 mode on chip 1, reg1 bit1 -> setchr8r, mirror 1.
        check(fceux11_mapper_write(init.ctx, 0x8000, 0x40, 0, &plan) == 0,
              "F20/610: write $8000 0x40 rc");
        check(plan.len == 3, "F20/610: reg0=0x40 emits 3 ops (PRG32 mode)");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0,
                 "F20/610: setprg32r(chip 1, 0x8000, (0x40>>1)&0x0F=0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8R, 0x10, 0, 0,
                 "F20/610: setchr8r(0x10, 0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F20/610: setmirror(1)");

        // Reset: REGS cleared, BANK untouched, no Sync (empty plan).
        check(fceux11_mapper_reset(init.ctx, &plan) == 0, "F20/610: reset rc");
        check(plan.len == 0, "F20/610: reset plan is empty (no Sync)");
        check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 0 &&
                  cell_ptr(init, 1)[1] == 0,
              "F20/610: reset clears REGS");
        check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 2,
              "F20/610: reset leaves BANK = 2");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 3,
              "F20/610: resync plan = 3 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32R, 1, 0x8000, 0,
                 "F20/610: resync setprg32r(chip 1, 0x8000, 0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F20/610: resync setchr8(0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F20/610: resync setmirror(0)");
        check(snap_mapper(init, "F20/610") == 0u,
              "F20/610: snapshot mapper_number = 0 (UNIF)");
        fceux11_mapper_close(init.ctx);
    }
}

// P3 batch 2 worker C (origF21): iNES 103 + UNIF KS7030 (board 611).
void abi_check_f21() {
    printf("\n--- direct ABI: origF21 (103 / UNIF KS7030) ---\n");
    Plan plan;

    // ---- iNES 103: WRAM(16384) + REG0/REG1/REG2, begin op 22, power sets 10
    // Sync ops then the seven legacy windows (17 ops total).
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 103;
        s.mapper_number = 103;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F21/103: create rc");
        check(init.ctx != nullptr, "F21/103: ctx non-null");
        check(init.cell_count == 4, "F21/103: four ex-state cells");
        if (init.cell_count == 4 && init.cells) {
            const char* tags[4] = {"WRAM", "REG0", "REG1", "REG2"};
            const uint32_t lens[4] = {16384, 1, 1, 1};
            for (int i = 0; i < 4; ++i) {
                check(init.cells[i].tag &&
                          std::strcmp(init.cells[i].tag, tags[i]) == 0,
                      std::string("F21/103: cell tag ") + tags[i]);
                check(init.cells[i].len == lens[i],
                      std::string("F21/103: cell len ") + tags[i]);
            }
        }
        check(fceux11_mapper_begin(init.ctx, &plan) == 0, "F21/103: begin rc");
        check(plan.len == 1, "F21/103: begin plan has 1 op");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
                 16384u | 0x80000000u,
                 "F21/103: begin SetupPrgMapping(0x10, WRAM, 16384, ram)");

        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F21/103: power rc");
        check(plan.len == 17, "F21/103: power plan has 17 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F21/103: Sync setchr8(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xC,
                 "F21/103: Sync setprg8(0x8000, 0xC)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xF,
                 "F21/103: Sync setprg8(0xE000, 0xF)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
                 "F21/103: Sync else setprg8r(0x10, 0x6000, 0)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xD,
                 "F21/103: Sync else setprg8(0xA000, 0xD)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB000, 27,
                 "F21/103: Sync else setprg4r(0, 0xB000, 27)");
        check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xD000, 29,
                 "F21/103: Sync else setprg4r(0, 0xD000, 29)");
        check_op(plan, 7, FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0xB800, 2,
                 "F21/103: Sync else setprg4r(0x10, 0xB800, 2)");
        check_op(plan, 8, FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0xC800, 3,
                 "F21/103: Sync else setprg4r(0x10, 0xC800, 3)");
        check_op(plan, 9, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F21/103: Sync setmirror(reg1 ^ 1 = 1)");
        check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
                 "F21/103: power install CartBR read 6000-7FFF");
        check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0, 0x6000, 0x7FFF,
                 "F21/103: power install RAM write 214 at 6000-7FFF");
        check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F21/103: power install CartBR read 8000-FFFF");
        check_op(plan, 13, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1, 0xB800, 0xD7FF,
                 "F21/103: power install RAM write 215 at B800-D7FF");
        check_op(plan, 14, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0, 0x8000, 0x8FFF,
                 "F21/103: power install reg0 write 216 at 8000-8FFF");
        check_op(plan, 15, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1, 0xE000, 0xEFFF,
                 "F21/103: power install reg1 write 217 at E000-EFFF");
        check_op(plan, 16, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2, 0xF000, 0xFFFF,
                 "F21/103: power install reg2 write 218 at F000-FFFF");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0 &&
                  cell_ptr(init, 2) && *cell_ptr(init, 2) == 0 &&
                  cell_ptr(init, 3) && *cell_ptr(init, 3) == 0,
              "F21/103: REG0/1/2 = 0 after power");

        // $8000-$8FFF: reg0 = V & 0xf, else branch (reg2 still 0).
        check(fceux11_mapper_write(init.ctx, 0x8005, 0x0F, 0, &plan) == 0,
              "F21/103: write $8005 0x0F rc");
        check(plan.len == 10, "F21/103: reg0 write emits 10 Sync ops");
        check_op(plan, 9, FCEUX11_MAPPER_OP_SETMIRROR, 0, 1, 0,
                 "F21/103: reg0 write keeps setmirror(1)");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0x0F,
              "F21/103: REG0 = 0x0F");

        // $E000-$EFFF: reg1 = (V >> 3) & 1 -> 0x08 gives 1 -> setmirror(0).
        check(fceux11_mapper_write(init.ctx, 0xE008, 0x08, 0, &plan) == 0,
              "F21/103: write $E008 0x08 rc");
        check(plan.len == 10, "F21/103: reg1 write emits 10 Sync ops");
        check_op(plan, 9, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F21/103: reg1 = 1 -> setmirror(0)");
        check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 1,
              "F21/103: REG1 = 1");

        // $F000-$FFFF: reg2 = V; 0x10 selects the reg2 & 0x10 branch.
        check(fceux11_mapper_write(init.ctx, 0xF005, 0x10, 0, &plan) == 0,
              "F21/103: write $F005 0x10 rc");
        check(plan.len == 7, "F21/103: reg2 & 0x10 branch emits 7 Sync ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F21/103: branch setchr8(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x8000, 0xC,
                 "F21/103: branch setprg8(0x8000, 0xC)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xE000, 0xF,
                 "F21/103: branch setprg8(0xE000, 0xF)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0x0F,
                 "F21/103: branch setprg8(0x6000, reg0=0x0F)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xA000, 0xD,
                 "F21/103: branch setprg8(0xA000, 0xD)");
        check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG8, 0, 0xC000, 0xE,
                 "F21/103: branch setprg8(0xC000, 0xE)");
        check_op(plan, 6, FCEUX11_MAPPER_OP_SETMIRROR, 0, 0, 0,
                 "F21/103: branch setmirror(0)");
        check(cell_ptr(init, 3) && *cell_ptr(init, 3) == 0x10,
              "F21/103: REG2 = 0x10");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 7,
              "F21/103: resync plan = 7 ops (branch state)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG8, 0, 0x6000, 0x0F,
                 "F21/103: resync replays branch from live regs");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F21/103: reset plan is empty (no legacy Reset)");
        check(snap_mapper(init, "F21/103") == 103u,
              "F21/103: snapshot mapper_number = 103");
        fceux11_mapper_close(init.ctx);
    }

    // ---- UNIF KS7030 (board 611): WRAM(8192) + REG0/REG1, empty begin,
    // power sets reg0 = reg1 = 0xFF and installs the seven windows.
    {
        MapperSpec s;
        std::memset(&s, 0, sizeof(s));
        s.board = 611;
        s.mapper_number = 0;
        s.prg_banks_16k = 8;
        s.chr_banks_8k = 8;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&s, &init) == 0, "F21/611: create rc");
        check(init.ctx != nullptr, "F21/611: ctx non-null");
        check(init.cell_count == 3, "F21/611: three ex-state cells");
        if (init.cell_count == 3 && init.cells) {
            const char* tags[3] = {"WRAM", "REG0", "REG1"};
            const uint32_t lens[3] = {8192, 1, 1};
            for (int i = 0; i < 3; ++i) {
                check(init.cells[i].tag &&
                          std::strcmp(init.cells[i].tag, tags[i]) == 0,
                      std::string("F21/611: cell tag ") + tags[i]);
                check(init.cells[i].len == lens[i],
                      std::string("F21/611: cell len ") + tags[i]);
            }
        }
        check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 0,
              "F21/611: begin plan is empty (no Init mapping)");

        check(fceux11_mapper_power(init.ctx, &plan) == 0, "F21/611: power rc");
        check(plan.len == 11, "F21/611: power plan has 11 ops");
        check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
                 "F21/611: Sync setchr8(0)");
        check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0xFFFFFFFFu,
                 "F21/611: Sync setprg32(0x8000, ~0)");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB800, 0xFF,
                 "F21/611: Sync setprg4r(0, 0xB800, reg0=0xFF)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC800, 8 + 0xFF,
                 "F21/611: Sync setprg4r(0, 0xC800, 8 + reg1)");
        check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0, 0x6000, 0x7FFF,
                 "F21/611: power install RAM read 223 at 6000-7FFF");
        check_op(plan, 5, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0, 0x6000, 0x7FFF,
                 "F21/611: power install RAM write 219 at 6000-7FFF");
        check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
                 "F21/611: power install CartBR read 8000-FFFF");
        check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0, 0x8000, 0x8FFF,
                 "F21/611: power install reg0 write 221 at 8000-8FFF");
        check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1, 0x9000, 0x9FFF,
                 "F21/611: power install reg1 write 222 at 9000-9FFF");
        check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1, 0xB800, 0xD7FF,
                 "F21/611: power install RAM read 224 at B800-D7FF");
        check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
                 FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1, 0xB800, 0xD7FF,
                 "F21/611: power install RAM write 220 at B800-D7FF");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 0xFF &&
                  cell_ptr(init, 2) && *cell_ptr(init, 2) == 0xFF,
              "F21/611: REG0 = REG1 = 0xFF after power");

        // $8000-$8FFF: reg0 = A & 7; $8005 -> 5.
        check(fceux11_mapper_write(init.ctx, 0x8005, 0x00, 0, &plan) == 0,
              "F21/611: write $8005 rc");
        check(plan.len == 4, "F21/611: reg0 write emits 4 Sync ops");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB800, 5,
                 "F21/611: reg0 = A & 7 = 5 -> setprg4r(0xB800, 5)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC800, 8 + 0xFF,
                 "F21/611: reg1 unchanged -> setprg4r(0xC800, 8+0xFF)");
        check(cell_ptr(init, 1) && *cell_ptr(init, 1) == 5,
              "F21/611: REG0 = 5");

        // $9000-$9FFF: reg1 = A & 15; $900F -> 15.
        check(fceux11_mapper_write(init.ctx, 0x900F, 0x00, 0, &plan) == 0,
              "F21/611: write $900F rc");
        check(plan.len == 4, "F21/611: reg1 write emits 4 Sync ops");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC800, 8 + 15,
                 "F21/611: reg1 = A & 15 = 15 -> setprg4r(0xC800, 23)");
        check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 15,
              "F21/611: REG1 = 15");

        check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 4,
              "F21/611: resync plan = 4 Sync ops");
        check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB800, 5,
                 "F21/611: resync setprg4r(0xB800, 5)");
        check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xC800, 23,
                 "F21/611: resync setprg4r(0xC800, 23)");
        check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
              "F21/611: reset plan is empty (no legacy Reset)");
        check(snap_mapper(init, "F21/611") == 0u,
              "F21/611: snapshot mapper_number = 0 (UNIF)");
        fceux11_mapper_close(init.ctx);
    }
}

// P3 batch 2 worker C (origF43): UNIF RT-01 (board 612).
void abi_check_f43() {
    printf("\n--- direct ABI: origF43 (UNIF RT-01) ---\n");
    Plan plan;

    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 612;
    s.mapper_number = 0;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F43/612: create rc");
    check(init.ctx != nullptr, "F43/612: ctx non-null");
    check(init.cell_count == 0, "F43/612: no ex-state cells");

    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 0,
          "F43/612: begin plan is empty (no Init mapping)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F43/612: power rc");
    check(plan.len == 7, "F43/612: power plan has 7 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             "F43/612: setprg16(0x8000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 0,
             "F43/612: setprg16(0xC000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0000, 0,
             "F43/612: setchr2(0x0000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x0800, 0,
             "F43/612: setchr2(0x0800, 0)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1000, 0,
             "F43/612: setchr2(0x1000, 0)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETCHR2, 0, 0x1800, 0,
             "F43/612: setchr2(0x1800, 0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_P3_F43_READ, 0x8000, 0xFFFF,
             "F43/612: install weak-bits read 227 at 8000-FFFF");

    check(fceux11_mapper_write(init.ctx, 0x8000, 0x12, 0, &plan) == 0 &&
              plan.len == 0,
          "F43/612: write plan is empty (no write handlers)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F43/612: reset plan is empty (no legacy Reset)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 0,
          "F43/612: resync plan is empty (no legacy GameStateRestore)");
    check(snap_mapper(init, "F43/612") == 0u,
          "F43/612: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

// P3 batch 2 worker C (origF44): UNIF DREAMTECH01 (board 613).
void abi_check_f44() {
    printf("\n--- direct ABI: origF44 (UNIF DREAMTECH01) ---\n");
    Plan plan;

    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 613;
    s.mapper_number = 0;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F44/613: create rc");
    check(init.ctx != nullptr, "F44/613: ctx non-null");
    check(init.cell_count == 1, "F44/613: one ex-state cell");
    if (init.cell_count == 1 && init.cells) {
        check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "LATC") == 0,
              "F44/613: cell tag LATC");
        check(init.cells[0].len == 1, "F44/613: cell len LATC = 1");
    }
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 0,
          "F44/613: begin plan is empty (no Init mapping)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F44/613: power rc");
    check(plan.len == 5, "F44/613: power plan has 5 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 0,
             "F44/613: Sync setprg16(0x8000, latche=0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 8,
             "F44/613: Sync setprg16(0xC000, 8)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F44/613: setchr8(0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F44/613: install CartBR read 8000-FFFF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F44_WRITE, 0x5020, 0x5020,
             "F44/613: install write 228 at 5020");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0,
          "F44/613: LATC = 0 after power");

    check(fceux11_mapper_write(init.ctx, 0x5020, 0x05, 0, &plan) == 0,
          "F44/613: write $5020 0x05 rc");
    check(plan.len == 2, "F44/613: $5020 write emits 2 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 5,
             "F44/613: setprg16(0x8000, 5)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 8,
             "F44/613: setprg16(0xC000, 8)");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 5,
          "F44/613: LATC = 5");

    check(fceux11_mapper_write(init.ctx, 0x5021, 0x01, 0, &plan) == 0 &&
              plan.len == 0,
          "F44/613: $5021 write is outside the single-address window");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 5,
          "F44/613: LATC unchanged at 5");

    check(fceux11_mapper_write(init.ctx, 0x5020, 0xFF, 0, &plan) == 0,
          "F44/613: write $5020 0xFF rc");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 7,
          "F44/613: LATC = V & 7 = 7");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 2,
          "F44/613: resync plan = 2 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG16, 0, 0x8000, 7,
             "F44/613: resync setprg16(0x8000, 7)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F44/613: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "F44/613") == 0u,
          "F44/613: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

// P3 batch 2 worker C (origF45): UNIF NovelDiamond9999999in1 (board 614).
void abi_check_f45() {
    printf("\n--- direct ABI: origF45 (UNIF NovelDiamond9999999in1) ---\n");
    Plan plan;

    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 614;
    s.mapper_number = 0;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F45/614: create rc");
    check(init.ctx != nullptr, "F45/614: ctx non-null");
    check(init.cell_count == 1, "F45/614: one ex-state cell");
    if (init.cell_count == 1 && init.cells) {
        check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "L1") == 0,
              "F45/614: cell tag L1");
        check(init.cells[0].len == 1, "F45/614: cell len L1 = 1");
    }
    check(fceux11_mapper_begin(init.ctx, &plan) == 0 && plan.len == 0,
          "F45/614: begin plan is empty (no Init mapping)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F45/614: power rc");
    check(plan.len == 4, "F45/614: power plan has 4 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F45_WRITE, 0x8000, 0xFFFF,
             "F45/614: install write 229 at 8000-FFFF");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F45/614: install CartBR read 8000-FFFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "F45/614: setprg32(0x8000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F45/614: setchr8(0)");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0,
          "F45/614: L1 = 0 after power");

    check(fceux11_mapper_write(init.ctx, 0x8005, 0xEE, 0, &plan) == 0,
          "F45/614: write $8005 0xEE rc");
    check(plan.len == 2, "F45/614: write emits 2 DoNovel ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 1,
             "F45/614: DoNovel setprg32(0x8000, A & 3 = 1)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 5,
             "F45/614: DoNovel setchr8(A & 7 = 5)");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0x05,
          "F45/614: L1 = A & 0xFF = 5");

    check(fceux11_mapper_write(init.ctx, 0x80FF, 0x00, 0, &plan) == 0,
          "F45/614: write $80FF 0x00 rc");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0xFF,
          "F45/614: L1 = A & 0xFF = 0xFF");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3,
             "F45/614: DoNovel setprg32(0x8000, 0xFF & 3 = 3)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 7,
             "F45/614: DoNovel setchr8(0xFF & 7 = 7)");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 2,
          "F45/614: resync plan = 2 DoNovel ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 3,
             "F45/614: resync setprg32(0x8000, 3)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 7,
             "F45/614: resync setchr8(7)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F45/614: reset plan is empty (no legacy Reset)");
    check(snap_mapper(init, "F45/614") == 0u,
          "F45/614: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

// P3 batch 2 worker C (origF46): UNIF MARIO1-MALEE2 (board 615).
void abi_check_f46() {
    printf("\n--- direct ABI: origF46 (UNIF MARIO1-MALEE2) ---\n");
    Plan plan;

    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 615;
    s.mapper_number = 0;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F46/615: create rc");
    check(init.ctx != nullptr, "F46/615: ctx non-null");
    check(init.cell_count == 1, "F46/615: one ex-state cell");
    if (init.cell_count == 1 && init.cells) {
        check(init.cells[0].tag && std::strcmp(init.cells[0].tag, "WRAM") == 0,
              "F46/615: cell tag WRAM");
        check(init.cells[0].len == 2048, "F46/615: cell len WRAM = 2048");
    }
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, "F46/615: begin rc");
    check(plan.len == 1, "F46/615: begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             2048u | 0x80000000u,
             "F46/615: begin SetupPrgMapping(0x10, WRAM, 2048, ram)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F46/615: power rc");
    check(plan.len == 8, "F46/615: power plan has 8 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETPRG2R, 0x10, 0x7000, 0,
             "F46/615: setprg2r(0x10, 0x7000, 0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F46/615: install CartBR read 8000-FFFF");
    check_op(plan, 2, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x67FF,
             "F46/615: install CartBR read 6000-67FF");
    check_op(plan, 3, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x7000, 0x77FF,
             "F46/615: install CartBR read 7000-77FF");
    check_op(plan, 4, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x7000, 0x77FF,
             "F46/615: install CartBW write 7000-77FF");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG2R, 1, 0x6000, 0,
             "F46/615: setprg2r(1, 0x6000, 0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG32, 0, 0x8000, 0,
             "F46/615: setprg32(0x8000, 0)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F46/615: setchr8(0)");
    check(cell_ptr(init, 0) && *cell_ptr(init, 0) == 0 &&
              cell_ptr(init, 0)[2047] == 0,
          "F46/615: WRAM = 0 after power (default RAMInitOption)");

    check(fceux11_mapper_write(init.ctx, 0x7000, 0x5A, 0, &plan) == 0 &&
              plan.len == 0,
          "F46/615: write emits empty plan (no board write handler)");
    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F46/615: reset plan is empty (no legacy Reset)");
    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 0,
          "F46/615: resync plan is empty (no legacy GameStateRestore)");
    check(snap_mapper(init, "F46/615") == 0u,
          "F46/615: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

// P3 batch 2 worker C (origF49): UNIF SB-2000 (board 616).
void abi_check_f49() {
    printf("\n--- direct ABI: origF49 (UNIF SB-2000) ---\n");
    Plan plan;

    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 616;
    s.mapper_number = 0;
    s.prg_banks_16k = 8;
    s.chr_banks_8k = 8;
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&s, &init) == 0, "F49/616: create rc");
    check(init.ctx != nullptr, "F49/616: ctx non-null");
    check(init.cell_count == 5, "F49/616: five ex-state cells");
    if (init.cell_count == 5 && init.cells) {
        const char* tags[5] = {"WRAM", "PREG", "IRQA", "IRQC", "IRQL"};
        const uint32_t lens[5] = {524288u, 8u, 1u, 2u, 2u};
        for (int i = 0; i < 5; ++i) {
            check(init.cells[i].tag && std::strcmp(init.cells[i].tag, tags[i]) == 0,
                  std::string("F49/616: cell tag ") + tags[i]);
            check(init.cells[i].len == lens[i],
                  std::string("F49/616: cell len ") + tags[i]);
        }
    }
    check(fceux11_mapper_begin(init.ctx, &plan) == 0, "F49/616: begin rc");
    check(plan.len == 1, "F49/616: begin plan has 1 op");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10, 1,
             524288u | 0x80000000u,
             "F49/616: begin SetupPrgMapping(0x10, WRAM, 524288, ram)");

    check(fceux11_mapper_power(init.ctx, &plan) == 0, "F49/616: power rc");
    check(plan.len == 13, "F49/616: power plan has 13 ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F49/616: Sync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "F49/616: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x8000, 0,
             "F49/616: Sync setprg4r(0, 0x8000, 0)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x9000, 1,
             "F49/616: Sync setprg4r(0, 0x9000, 1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xA000, 2,
             "F49/616: Sync setprg4r(0, 0xA000, 2)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB000, 3,
             "F49/616: Sync setprg4r(0, 0xB000, 3)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1,
             "F49/616: Sync setprg16(0xC000, 1)");
    check_op(plan, 7, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x6000, 0x7FFF,
             "F49/616: install CartBR read 6000-7FFF");
    check_op(plan, 8, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x6000, 0x7FFF,
             "F49/616: install CartBW write 6000-7FFF");
    check_op(plan, 9, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_CART_BR, 0x8000, 0xFFFF,
             "F49/616: install CartBR read 8000-FFFF");
    check_op(plan, 10, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_CART_BW, 0x8000, 0xBFFF,
             "F49/616: install CartBW write 8000-BFFF");
    check_op(plan, 11, FCEUX11_MAPPER_OP_INSTALL_WRITE,
             FCEUX11_MAPPER_HANDLER_P3_F49_WRITE, 0x4020, 0x5FFF,
             "F49/616: install write 231 at 4020-5FFF");
    check_op(plan, 12, FCEUX11_MAPPER_OP_INSTALL_READ,
             FCEUX11_MAPPER_HANDLER_P3_F49_READ, 0x4020, 0x5FFF,
             "F49/616: install read 230 at 4020-5FFF");
    for (int i = 0; i < 8; ++i) {
        check(cell_ptr(init, 1) && cell_ptr(init, 1)[i] == i,
              "F49/616: PREG[i] = i after power");
    }
    check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 0,
          "F49/616: IRQA = 0 after power");
    check(cell_ptr(init, 0) && cell_ptr(init, 0)[0] == 0 &&
              cell_ptr(init, 0)[524287] == 0,
          "F49/616: WRAM = 0 after power (default RAMInitOption)");

    check(fceux11_mapper_write(init.ctx, 0x4040, 0x85, 0, &plan) == 0,
          "F49/616: write $4040 0x85 rc");
    check(plan.len == 7, "F49/616: $4040 write emits 7 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F49/616: Sync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "F49/616: Sync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 2, FCEUX11_MAPPER_OP_SETPRG4R, 0x10, 0x8000, 5,
             "F49/616: preg[0] bit7 -> setprg4r(0x10, 0x8000, 5)");
    check_op(plan, 3, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0x9000, 1,
             "F49/616: Sync setprg4r(0, 0x9000, 1)");
    check_op(plan, 4, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xA000, 2,
             "F49/616: Sync setprg4r(0, 0xA000, 2)");
    check_op(plan, 5, FCEUX11_MAPPER_OP_SETPRG4R, 0, 0xB000, 3,
             "F49/616: Sync setprg4r(0, 0xB000, 3)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1,
             "F49/616: Sync setprg16(0xC000, 1)");
    check(cell_ptr(init, 1) && cell_ptr(init, 1)[0] == 0x85,
          "F49/616: PREG[0] = 0x85");

    check(fceux11_mapper_write(init.ctx, 0x4032, 0x0F, 0, &plan) == 0 &&
              plan.len == 0,
          "F49/616: $4032 write emits empty plan");
    check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 0,
          "F49/616: IRQA unchanged by mask when already 0");
    check(fceux11_mapper_write(init.ctx, 0x4027, 0xFF, 0, &plan) == 0 &&
              plan.len == 0,
          "F49/616: $4027 PCM write is a C++ thunk side effect (empty plan)");
    check(fceux11_mapper_read(init.ctx, 0x4033, 0, &plan) == 0 && plan.len == 0,
          "F49/616: read entry has no mapping side effect (empty plan)");

    check(fceux11_mapper_reset(init.ctx, &plan) == 0 && plan.len == 0,
          "F49/616: reset plan is empty (legacy Reset does not Sync)");
    for (int i = 0; i < 8; ++i) {
        check(cell_ptr(init, 1) && cell_ptr(init, 1)[i] == i,
              "F49/616: PREG[i] = i after reset");
    }
    check(cell_ptr(init, 2) && *cell_ptr(init, 2) == 0,
          "F49/616: IRQA = 0 after reset");

    check(fceux11_mapper_resync(init.ctx, &plan) == 0 && plan.len == 7,
          "F49/616: resync plan = 7 Sync ops");
    check_op(plan, 0, FCEUX11_MAPPER_OP_SETCHR8, 0, 0, 0,
             "F49/616: resync setchr8(0)");
    check_op(plan, 1, FCEUX11_MAPPER_OP_SETPRG8R, 0x10, 0x6000, 0,
             "F49/616: resync setprg8r(0x10, 0x6000, 0)");
    check_op(plan, 6, FCEUX11_MAPPER_OP_SETPRG16, 0, 0xC000, 1,
             "F49/616: resync setprg16(0xC000, 1)");
    check(snap_mapper(init, "F49/616") == 0u,
          "F49/616: snapshot mapper_number = 0 (UNIF)");
    fceux11_mapper_close(init.ctx);
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 3 && std::strcmp(argv[1], "--p3c-child") == 0) {
        return run_child_p3c(std::atoi(argv[2]));
    }
    if (argc >= 5 && std::strcmp(argv[1], "--p3d-child") == 0 &&
        std::strcmp(argv[3], "--out") == 0) {
        return run_child_p3d(std::atoi(argv[2]), argv[4]);
    }

    printf("=== mapper P3 batch 2 worker C migration (origF19..origF21, origF43..origF49) ===\n");

    namespace fs = std::filesystem;
    const std::string self = fs::absolute(argv[0]).string();

    leg1_p3c(self);
    leg1_p3d(self);

    abi_check_f19();
    abi_check_f20();
    abi_check_f21();
    abi_check_f43();
    abi_check_f44();
    abi_check_f45();
    abi_check_f46();
    abi_check_f49();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
