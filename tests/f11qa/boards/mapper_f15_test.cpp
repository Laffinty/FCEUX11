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
// mapper_f15_test.cpp -- the F15 family (33 / 48 / 91 / 116) behavioural
// fingerprint gate.
//
// The plan (docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md,
// F15) requires an anchor that covers the family's real behaviour; the
// existing per-board goldens (tests/fixtures/golden_mapper/mapper{33,48,91,116}.bin)
// only capture the 16-byte StrategyA cart body.
//
// Each board is driven in its own child process: the test binary re-executes
// itself with --child <board>, the parent collects the snapshot lines and
// compares them against tests/fixtures/golden_f15_fingerprint.txt.  The
// child clears the engine hook globals and ResetCartMapping() before Init.
//
// Capture mode (once, before the migration, against the legacy code):
//   FCEUX11_MAPPER_F15_CAPTURE=1 mapper_f15_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the legacy code.  After the migration the same fixture
// stays valid because the driver only calls the public Init symbols and the
// engine-facing hooks/readers.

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
#include "mapper_f15_probe.h"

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

const char* const kBoardsDesc = "33,48,91,116";
constexpr uint32_t kBoards[] = {33, 48, 91, 116};
constexpr const char* kGoldenPath = "fixtures/golden_f15_fingerprint.txt";

std::vector<Record> drive_board(uint32_t board) {
    std::vector<Record> steps;
    mapper_f15_probe::Driver d;
    d.setup_bus();
    d.init_board(board);

    steps.push_back(Record{"hooks", d.hook_summary()});
    d.power();
    steps.push_back(Record{"windows", d.window_summary()});

    auto snap = [&](const std::string& label, bool chunks = false) {
        steps.push_back(Record{label, d.snapshot(chunks)});
    };
    auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };
    auto hb = [&]() { d.hb(); };

    if (board == 33) {
        // Mapper 33: $8000-$FFFF M33Write (is48 = 0), no HBlank hook.
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x2A); snap("w_8000_2a");       // regs0=2A, mirr=1
        w(0x8000, 0x7F); snap("w_8000_7f");       // regs0=3F, mirr=0
        w(0x8001, 0xC5); snap("w_8001_c5");       // regs1=05 (mask)
        w(0x8002, 0x11); snap("w_8002_11");
        w(0x8003, 0x12); snap("w_8003_12");
        w(0xA000, 0x21); snap("w_a000_21");
        w(0xA001, 0x22); snap("w_a001_22");
        w(0xA002, 0x23); snap("w_a002_23");
        w(0xA003, 0x24); snap("w_a003_24");
        w(0x8FFF, 0x3D); snap("w_8fff_alias3");   // A & 0xF003 == 0x8003
        w(0x8FF0, 0x0B); snap("w_8ff0_alias0");   // regs0 + mirr via alias
        w(0x9000, 0x55); snap("w_9000_nocase");   // high nibble 9: no case
        w(0xC002, 0x66); snap("w_c002_nocase");   // 33 owns it but no case
        w(0xAFF1, 0x2E); snap("w_aff1_alias1");   // A & 0xF003 == 0xA001
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_end", true);
        return steps;
    }

    if (board == 48) {
        // Mapper 48: $8000-$BFFF M33Write (is48 = 1), $C000-$FFFF M48Write,
        // HBlank hook M48IRQ.
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x2A); snap("w_8000_2a_no_mirr"); // regs0=2A, mirr stays 0
        w(0x8001, 0xC5); snap("w_8001_c5");
        w(0x8002, 0x11); w(0x8003, 0x12); snap("w_8002_8003");
        w(0xA000, 0x21); w(0xA001, 0x22);
        w(0xA002, 0x23); w(0xA003, 0x24); snap("w_a000_a003");
        w(0x8FFF, 0x3D); snap("w_8fff_alias3");
        w(0xAFF1, 0x2E); snap("w_aff1_alias1");
        w(0xBFF3, 0x44); snap("w_bff3_nocase");   // M33Write high nibble B
        w(0xE000, 0x2A); snap("w_e000_2a");       // bit6=0 -> mirr=1
        w(0xE000, 0x7F); snap("w_e000_7f");       // bit6=1 -> mirr=0
        w(0xE000, 0x80); snap("w_e000_80");       // bit6=0 -> mirr=1
        w(0xEFF0, 0x40); snap("w_eff0_alias40");  // A & 0xF003 == 0xE000
        w(0xC000, 0x04); snap("w_c000_latch4");
        w(0xC001, 0x00); snap("w_c001_load4");
        w(0xC002, 0x00); snap("w_c002_en");
        w(0xC000, 0xFE); w(0xC001, 0x00); snap("irq_pre_2");
        w(0xC002, 0x00); snap("irq_pre_2b");
        hb(); snap("hb_ff");
        hb(); snap("hb_100_irq");
        hb(); snap("hb_after_sat");
        w(0xC003, 0x00); snap("c003_irqend");
        w(0xC000, 0xFF); w(0xC001, 0x00); w(0xC002, 0x00); snap("irq_retrig_pre");
        hb(); snap("irq_retrig_hb");
        w(0xC000, 0x00); w(0xC001, 0x00); w(0xC002, 0x00); w(0xC003, 0x00);
        snap("c003_clear");
        w(0xC010, 0x05); snap("c010_alias_latch5");
        w(0xC401, 0x00); snap("c401_alias_load5");
        w(0xC402, 0x00); snap("c402_alias_en");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_end", true);
        return steps;
    }

    if (board == 91) {
        // Mapper 91: $6000-$6FFF M91Write0, $7000-$7FFF M91Write1,
        // HBlank hook M91IRQHook.
        snap("power");
        snap("state_power", true);
        w(0x6000, 0x11); w(0x6001, 0x12); w(0x6002, 0x13); w(0x6003, 0x14);
        snap("chr_cregs");
        w(0x6004, 0x21); snap("chr_alias6004");
        w(0x6FFF, 0x24); snap("chr_alias6fff");
        w(0x7000, 0x05); snap("prg_p0");
        w(0x7001, 0x07); snap("prg_p1");
        w(0x7005, 0x09); snap("prg_alias7005");
        w(0x7003, 0x00); snap("irqa_on");
        for (int i = 0; i < 7; ++i) hb(); snap("hb_7");
        hb(); snap("hb_8_irq");
        hb(); snap("hb_9_sat");
        w(0x7003, 0x00); snap("rearm_sat_irqend");
        hb(); snap("hb_sat_noirq");
        w(0x7002, 0x00); snap("irq_reset");
        hb(); snap("hb_disabled");
        w(0x7003, 0x00); snap("irqa_on2");
        for (int i = 0; i < 7; ++i) hb(); snap("hb2_7");
        hb(); snap("hb2_8_irq");
        w(0x7007, 0x00); snap("w7007_alias3_irqend");
        w(0x7002, 0x00); snap("reset2");
        w(0x7006, 0x00); snap("w7006_alias2");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt");
        d.state_restore(); snap("restore");
        snap("state_end", true);
        return steps;
    }

    if (board == 116) {
        // Mapper 116 / UNIF SL12: mode multiplexer VRC2 (0) / MMC3 (1) /
        // MMC1 (2,3); $4100-$7FFF mode write, $8000-$FFFF board write,
        // HBlank hook UNLSL12HBIRQ.
        snap("power");
        snap("state_power", true);
        w(0x5000, 0x02); snap("mode5000_maskfail"); // mask fails: ignored
        w(0xB000, 0x03); snap("vrcc0_lo");
        w(0xB001, 0x08); snap("vrcc0_hi");
        w(0xB002, 0x05); w(0xB003, 0x0A); snap("vrcc1");
        w(0xC000, 0x01); w(0xC001, 0x02); snap("vrcc2");
        w(0xC002, 0x03); w(0xC003, 0x04); snap("vrcc3");
        w(0xD000, 0x11); w(0xD001, 0xAC); snap("vrcc4");
        w(0xD002, 0x0B); w(0xD003, 0x09); snap("vrcc5");
        w(0xE000, 0x07); w(0xE001, 0x0C); snap("vrcc6");
        w(0xE002, 0x0D); w(0xE003, 0x0E); snap("vrcc7");
        w(0xAFFF, 0x04); snap("vrcp1_afff_boundary");
        w(0xE004, 0x55); snap("e004_outside");
        w(0xF000, 0x55); snap("f000_nocase");
        w(0x8000, 0x03); snap("vrcp0_8000");
        w(0x9000, 0x01); snap("vrcm_1");
        w(0x9000, 0x00); snap("vrcm_0");
        w(0x4100, 0x04); snap("mode4_vrc2_base");
        snap("state_after_vrc2", true);

        w(0x4101, 0x05); snap("mode5_mmc3_base");
        w(0x4100, 0x01); snap("mode1_base");
        w(0x8000, 0x40); snap("mmc3_ctrl40");
        w(0x8000, 0xC0); snap("mmc3_ctrlC0");
        w(0x8000, 0x00); snap("mmc3_ctrl00");
        w(0x8001, 0x12); snap("mmc3_reg0");
        w(0x8000, 0x06); snap("mmc3_ctrl06");
        w(0x8001, 0x23); snap("mmc3_reg6");
        w(0x8000, 0x07); w(0x8001, 0x24); snap("mmc3_reg7");
        w(0x8000, 0x04); w(0x8001, 0x45); snap("mmc3_reg4");
        w(0x8000, 0x05); w(0x8001, 0x46); snap("mmc3_reg5");
        w(0x8000, 0x42); snap("mmc3_ctrl42");
        w(0x8000, 0x82); snap("mmc3_ctrl82");
        w(0xA000, 0x00); snap("mmc3_mir0");
        w(0xA000, 0x01); snap("mmc3_mir1");
        w(0xA000, 0x12); snap("mmc3_mir12");
        w(0x9000, 0x00); snap("mmc3_alias9000_ctrl");

        w(0x4100, 0x01); snap("mode1_again");
        w(0xC000, 0x03); snap("irq_latch3");
        w(0xC001, 0x00); snap("irq_reload");
        w(0xE001, 0x00); snap("irq_enable");
        hb(); snap("hb_reload3");
        hb(); snap("hb_count2");
        hb(); snap("hb_count1");
        hb(); snap("hb_count0_irq");
        hb(); snap("hb_reload_again");
        w(0xE000, 0x00); snap("e000_irqend");
        w(0xC001, 0x00); snap("reload_set");
        hb(); snap("hb_r3");
        hb(); snap("hb_r2");
        hb(); snap("hb_r1");
        hb(); snap("hb_r0_noen");
        hb(); snap("hb_r_reload");
        w(0xC000, 0x00); w(0xC001, 0x00); w(0xE001, 0x00); snap("latch0_pre");
        hb(); snap("hb_latch0_irq");
        w(0xE000, 0x00); w(0xE001, 0x00); snap("zero_noLatch_pre");
        hb(); snap("hb_zero_noLatch_irq");
        w(0xE000, 0x00); snap("clear_irq");
        w(0xC000, 0x05); w(0xC001, 0x00); w(0xE001, 0x00); snap("count5_pre");
        hb(); snap("hb_count5");
        hb(); snap("hb_count4");
        w(0xC001, 0x00); snap("reload_override_set");
        hb(); snap("hb_reload_override");
        w(0x4100, 0x00); snap("mode0_hb_noop_pre");
        hb(); snap("hb_mode0_noop");
        w(0x4101, 0x01); snap("mode1_resume_pre");
        hb(); snap("hb_mode1_resume");
        w(0xC010, 0x07); snap("c010_alias_latch7");
        w(0xC011, 0x00); snap("c011_alias_reload");
        w(0xE011, 0x00); snap("e011_alias_enable");
        snap("state_after_mmc3", true);

        // MMC1 mode 2: 5-bit serial shift register + fallthrough syncs.
        w(0x4102, 0x02); snap("mode2_base");
        d.corrupt_mapping(); snap("corrupt_before_n2");
        w(0xC000, 0x00); w(0xC000, 0x01);
        w(0xC000, 0x00); w(0xC000, 0x01); snap("n2_mid_shift");
        w(0xC000, 0x00); snap("n2_done");
        d.corrupt_mapping(); snap("corrupt_before_n3");
        w(0xE000, 0x01); w(0xE000, 0x00); w(0xE000, 0x01);
        w(0xE000, 0x00); w(0xE000, 0x00); snap("n3_done");
        d.corrupt_mapping(); snap("corrupt_before_n1");
        w(0xA000, 0x01); w(0xA000, 0x01); w(0xA000, 0x00);
        w(0xA000, 0x00); w(0xA000, 0x00); snap("n1_done");
        d.corrupt_mapping(); snap("corrupt_before_n0_0d");
        w(0x8000, 0x01); w(0x8000, 0x00); w(0x8000, 0x01);
        w(0x8000, 0x01); w(0x8000, 0x00); snap("n0_0d_done");
        w(0x8000, 0x01); w(0x8000, 0x00); w(0x8000, 0x01);
        w(0x8000, 0x01); w(0x8000, 0x01); snap("n0_1d_chr4");
        w(0x8000, 0x00); w(0x8000, 0x00); w(0x8000, 0x00);
        w(0x8000, 0x00); w(0x8000, 0x00); snap("n0_00_zero");
        w(0x8000, 0x00); w(0x8000, 0x00); w(0x8000, 0x00);
        w(0x8000, 0x01); w(0x8000, 0x00); snap("n0_08");
        w(0x8000, 0x01); w(0x8000, 0x00); w(0x8000, 0x00);
        w(0x8000, 0x00); w(0x8000, 0x01); snap("n0_11_chr4");
        d.corrupt_mapping(); snap("corrupt_before_bit7");
        w(0x8000, 0x80); snap("bit7_reset");

        w(0x4103, 0x03); snap("mode3_reset");
        d.corrupt_mapping(); snap("corrupt_before_mode3_n2");
        w(0xD000, 0x00); w(0xD000, 0x01); w(0xD000, 0x01);
        w(0xD000, 0x00); w(0xD000, 0x00); snap("mode3_n2_done");
        w(0x5000, 0x01); snap("mode5000_ignored_2");
        w(0x4000, 0x00); snap("mode4000_outside");
        w(0x7FFF, 0x00); snap("mode7fff_edge_mode0");

        w(0x4100, 0x05); snap("mode5_final");
        snap("state_mid", true);
        d.corrupt_mapping(); snap("corrupt_final");
        d.state_restore(); snap("restore_final");
        snap("state_end", true);
        return steps;
    }

    return steps;
}

int run_child(uint32_t board) {
    if (!fceu11::Initialize()) {
        fprintf(stderr, "FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    const std::vector<Record> steps = drive_board(board);
    for (const Record& r : steps) {
        printf("%s %s\n", r.label.c_str(), r.snapshot.c_str());
    }
    fflush(stdout);
    fceu11::Kill();
    return 0;
}

bool run_board_child(const std::string& self, uint32_t board,
                     std::vector<Record>& out) {
    namespace fs = std::filesystem;
    const fs::path tmp = fs::temp_directory_path() /
        ("fceux11_f15_" + std::to_string(board) + "_" +
         std::to_string(static_cast<unsigned long>(std::time(nullptr))) + ".txt");
    std::error_code ec;
    fs::remove(tmp, ec);
    const std::string inner = "\"" + self + "\" --child " +
                            std::to_string(board) + " > \"" + tmp.string() + "\" 2> nul";
    const std::string cmd = "cmd /c \"" + inner + "\"";
    const int rc = std::system(cmd.c_str());
    if (rc != 0) {
        printf("FAIL: child process for board %u exited with %d\n", board, rc);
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
            printf("FAIL: malformed child line for board %u: %s\n", board, line.c_str());
            return false;
        }
        out.push_back(Record{line.substr(0, sp), line.substr(sp + 1)});
    }
    in.close();
    fs::remove(tmp, ec);
    return !out.empty();
}

bool read_fixture(std::map<uint32_t, std::vector<Record>>& out, size_t& total) {
    std::ifstream in(kGoldenPath);
    if (!in) return false;
    std::string line;
    bool have_steps = false;
    bool have_board = false;
    uint32_t cur = 0;
    total = 0;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("steps ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag;
            ss >> tag >> total;
            have_steps = true;
            continue;
        }
        if (!have_steps) continue;
        std::istringstream ss(line);
        std::string tok, label, snap;
        uint32_t board = 0;
        uint32_t count = 0;
        ss >> tok;
        if (tok == "board") {
            ss >> board >> count;
            out[board].reserve(count);
            cur = board;
            have_board = true;
            continue;
        }
        if (!have_board) continue;
        // data lines are indented: "  <label> <snapshot>"
        std::istringstream ds(line);
        if (ds >> label >> snap) {
            out[cur].push_back(Record{label, snap});
        }
    }
    return total > 0 && !out.empty();
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc >= 3 && std::strcmp(argv[1], "--child") == 0) {
        return run_child(static_cast<uint32_t>(std::strtoul(argv[2], nullptr, 10)));
    }

    printf("=== mapper F15 family fingerprint (boards %s) ===\n\n", kBoardsDesc);

    namespace fs = std::filesystem;
    std::string self = fs::absolute(argv[0]).string();

    std::map<uint32_t, std::vector<Record>> live;
    size_t total_steps = 0;
    bool all_ok = true;
    for (uint32_t board : kBoards) {
        std::vector<Record> steps;
        if (!run_board_child(self, board, steps)) {
            all_ok = false;
            break;
        }
        total_steps += steps.size();
        live[board] = std::move(steps);
    }
    if (!all_ok) {
        printf("RESULT: FAILED\n");
        return 1;
    }

    const char* capture_env = std::getenv("FCEUX11_MAPPER_F15_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            return 1;
        }
        out << "# mapper F15 behavioural fingerprint v1 (P3 batch 1 anchor)\n";
        out << "# captured from the legacy implementation (HEAD 67e1294) before migration\n";
        out << "# one child process per board; one line per step: <label> <snapshot>\n";
        out << "# fields: hooks / windows / p=CPU pages / c=CHR pages / m=NT+PPUNTARAM\n";
        out << "# i=FCEU_IQEXT; r=reads at 6000/7000/8000/A000/C000/E000; k=state chunks\n";
        out << "steps " << total_steps << "\n";
        for (uint32_t board : kBoards) {
            out << "board " << board << " " << live[board].size() << "\n";
            for (const Record& r : live[board]) {
                out << "  " << r.label << " " << r.snapshot << "\n";
            }
        }
        out.flush();
        printf("captured %zu steps over %zu boards into %s\n",
               total_steps, sizeof(kBoards) / sizeof(kBoards[0]), kGoldenPath);
        return 0;
    }

    std::map<uint32_t, std::vector<Record>> fixture;
    size_t fixture_total = 0;
    if (!read_fixture(fixture, fixture_total)) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        return 1;
    }
    check(fixture_total == total_steps,
          "the fixture covers every step under test (" +
          std::to_string(total_steps) + " steps)");

    for (uint32_t board : kBoards) {
        const auto& got = live[board];
        const auto& want = fixture[board];
        check(want.size() == got.size(),
              std::to_string(board) + ": fixture step count");
        const size_t n = got.size() < want.size() ? got.size() : want.size();
        for (size_t i = 0; i < n; ++i) {
            const std::string name = std::to_string(board) + "/" + want[i].label;
            if (got[i].label != want[i].label) {
                printf("      step %zu label mismatch: captured %s, live %s\n",
                       i, want[i].label.c_str(), got[i].label.c_str());
                check(false, name);
                continue;
            }
            if (got[i].snapshot == want[i].snapshot) {
                check(true, name);
            } else {
                printf("      captured: %s\n      live:     %s\n",
                       want[i].snapshot.c_str(), got[i].snapshot.c_str());
                check(false, name);
            }
        }
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
