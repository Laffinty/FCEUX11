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
// mapper_p3c_anchor_test.cpp -- P3 batch 2 worker C legacy anchor gate.
//
// Five stable keys (origFxx) each have their own frozen fingerprint:
//   fixtures/golden_origF19_fingerprint.txt  (iNES 181/185 + UNIF 13in1JY110)
//   fixtures/golden_origF20_fingerprint.txt  (iNES 77 + UNIF Ghostbusters63in1)
//   fixtures/golden_origF21_fingerprint.txt  (iNES 103 + UNIF KS7030)
//   fixtures/golden_origF40_fingerprint.txt  (iNES 222)
//   fixtures/golden_origF41_fingerprint.txt  (iNES 471)
//
// Each board / UNIF Init runs in its own child process: the test binary
// re-executes itself with --child <variant index>, with the engine hook
// globals zeroed and ResetCartMapping() called before Init.  UNIF board names
// use their Init symbols directly (no .unf fixture is fabricated).
//
// Capture mode (once, before migration, against the legacy code only):
//   FCEUX11_MAPPER_P3C_CAPTURE=1 mapper_p3c_anchor_test
// It rewrites the five fixtures from the current legacy implementation.
// After migration the same fixtures stay valid because the driver only calls
// public Init symbols and engine-facing hooks/readers/bus tables/savestate.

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

constexpr int kAllVariants[] = {
    mapper_p3c_probe::kMapper181,
    mapper_p3c_probe::kMapper185,
    mapper_p3c_probe::kUnif13in1JY110,
    mapper_p3c_probe::kMapper77,
    mapper_p3c_probe::kUnifGhostbusters63in1,
    mapper_p3c_probe::kMapper103,
    mapper_p3c_probe::kUnifKS7030,
    mapper_p3c_probe::kMapper222,
    mapper_p3c_probe::kMapper471,
};
constexpr int kAllVariantCount =
    static_cast<int>(sizeof(kAllVariants) / sizeof(kAllVariants[0]));

struct FamilySpec {
    const char* key;
    const char* current;
    const int* variants;
    int count;
};

const int kF19[] = {mapper_p3c_probe::kMapper181,
                    mapper_p3c_probe::kMapper185,
                    mapper_p3c_probe::kUnif13in1JY110};
const int kF20[] = {mapper_p3c_probe::kMapper77,
                    mapper_p3c_probe::kUnifGhostbusters63in1};
const int kF21[] = {mapper_p3c_probe::kMapper103,
                    mapper_p3c_probe::kUnifKS7030};
const int kF40[] = {mapper_p3c_probe::kMapper222};
const int kF41[] = {mapper_p3c_probe::kMapper471};

const FamilySpec kFamilies[] = {
    {"origF19", "F16", kF19, 3},
    {"origF20", "F17", kF20, 2},
    {"origF21", "F18", kF21, 2},
    {"origF40", "F37", kF40, 1},
    {"origF41", "F38", kF41, 1},
};
constexpr int kFamilyCount = static_cast<int>(sizeof(kFamilies) / sizeof(kFamilies[0]));

std::string golden_path(const char* family) {
    return std::string("fixtures/golden_") + family + "_fingerprint.txt";
}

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
        ("fceux11_p3c_" + std::to_string(variant) + "_" +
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

struct FamilyFixture {
    std::string key;
    size_t total = 0;
    std::map<std::string, std::vector<Record>> variants;
};

bool read_fixture(const std::string& path, FamilyFixture& out) {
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

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 3 && std::strcmp(argv[1], "--child") == 0) {
        return run_child(std::atoi(argv[2]));
    }

    printf("=== mapper P3 batch 2 anchors (origF19/F20/F21/F40/F41) ===\n\n");

    namespace fs = std::filesystem;
    const std::string self = fs::absolute(argv[0]).string();

    std::map<int, std::vector<Record>> live;
    for (int i = 0; i < kAllVariantCount; ++i) {
        const int v = kAllVariants[i];
        std::vector<Record> steps;
        if (!run_variant_child(self, v, steps)) {
            printf("RESULT: FAILED\n");
            return 1;
        }
        live[v] = std::move(steps);
    }

    const char* capture_env = std::getenv("FCEUX11_MAPPER_P3C_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        for (const FamilySpec& fam : kFamilies) {
            const std::string path = golden_path(fam.key);
            std::ofstream out(path, std::ios::trunc);
            if (!out) {
                printf("FAIL: cannot write %s\n", path.c_str());
                return 1;
            }
            size_t total = 0;
            for (int i = 0; i < fam.count; ++i) {
                total += live[fam.variants[i]].size();
            }
            out << "# mapper P3 batch 2 anchor fingerprint " << fam.key
                << " v1 (current family " << fam.current << ")\n";
            out << "# captured from the legacy implementation (worktree HEAD 72fb9e7) before migration\n";
            out << "# one child process per board/UNIF Init; one line per step: <label> <snapshot>\n";
            out << "# fields: hooks / windows / p=CPU pages($6000-$FFFF) / pv=page-start byte\n";
            out << "# c=PPU pages($0000-$1FFF) / cv=page-start bytes / m=NT+PPUNTARAM+PPUCHRRAM\n";
            out << "# i=FCEU_IQEXT / r=read-backs / x=PRG chip 0x10 meta / y=CHR chip 0x10 meta\n";
            out << "# k=savestate chunks (tag:len:...): order/length/bytes pinned\n";
            out << "steps " << total << "\n";
            for (int i = 0; i < fam.count; ++i) {
                const int v = fam.variants[i];
                const auto& recs = live[v];
                out << "board " << mapper_p3c_probe::variant_name(v) << " "
                    << recs.size() << "\n";
                for (const Record& r : recs) {
                    out << "  " << r.label << " " << r.snapshot << "\n";
                }
            }
            out.flush();
            printf("captured %zu steps for %s into %s\n",
                   total, fam.key, path.c_str());
        }
        return 0;
    }

    for (const FamilySpec& fam : kFamilies) {
        const std::string path = golden_path(fam.key);
        FamilyFixture fixture;
        fixture.key = fam.key;
        if (!read_fixture(path, fixture)) {
            printf("FAIL: cannot read %s\n", path.c_str());
            ++g_fail;
            continue;
        }
        size_t live_total = 0;
        for (int i = 0; i < fam.count; ++i) {
            live_total += live[fam.variants[i]].size();
        }
        check(fixture.total == live_total,
              std::string(fam.key) + ": fixture covers every step (" +
              std::to_string(live_total) + " steps)");
        for (int i = 0; i < fam.count; ++i) {
            const int v = fam.variants[i];
            const std::string name = mapper_p3c_probe::variant_name(v);
            const auto& got = live[v];
            auto it = fixture.variants.find(name);
            if (it == fixture.variants.end()) {
                check(false, std::string(fam.key) + "/" + name + ": board present in fixture");
                continue;
            }
            const auto& want = it->second;
            check(want.size() == got.size(),
                  std::string(fam.key) + "/" + name + ": step count");
            const size_t n = got.size() < want.size() ? got.size() : want.size();
            for (size_t s = 0; s < n; ++s) {
                const std::string label = std::string(fam.key) + "/" + name + "/" + want[s].label;
                if (got[s].label != want[s].label) {
                    printf("      step %zu label mismatch: captured %s, live %s\n",
                           s, want[s].label.c_str(), got[s].label.c_str());
                    check(false, label);
                    continue;
                }
                if (got[s].snapshot == want[s].snapshot) {
                    check(true, label);
                } else {
                    printf("      captured: %s\n      live:     %s\n",
                           want[s].snapshot.c_str(), got[s].snapshot.c_str());
                    check(false, label);
                }
            }
        }
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
