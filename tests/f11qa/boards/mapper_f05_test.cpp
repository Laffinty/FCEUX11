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
// mapper_f05_test.cpp -- the F05 family (27 / 36 / 41 / 46 / 51 / 53 / 57 /
// 170) against the behavioural fingerprint captured from the legacy
// implementation before migration (P3 batch 1).
//
// Each scene runs in a fresh subprocess (this executable spawns itself with
// --board / --scene) so legacy file-scope statics never leak between boards.
// The parent aggregates the STEP lines and compares every step against
// tests/fixtures/golden_f05_fingerprint.txt.
//
// Capture mode (once, before the migration):
//   FCEUX11_MAPPER_F05_CAPTURE=1 mapper_f05_test
// It rewrites the fixture from the current implementation, so it must only
// ever run against the legacy code.  After the migration the same fixture
// stays valid because the driver only calls the public Init symbol and the
// engine-facing handlers/readers.

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#ifdef _WIN32
#define f05_popen _popen
#define f05_pclose _pclose
#else
#include <sys/wait.h>
#define f05_popen popen
#define f05_pclose pclose
#endif

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_f05_probe.h"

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

struct SceneRun {
    uint32_t board = 0;
    std::string scene;
    std::vector<Record> steps;
};

constexpr const char* kGoldenPath = "fixtures/golden_f05_fingerprint.txt";

/// One fixed write sequence over every F05 board's behaviour surface.
std::vector<Record> drive(uint32_t board, const std::string& scene) {
    std::vector<Record> steps;
    mapper_f05_probe::Driver d(board, scene);
    d.setup_bus();
    d.init_board();

    auto snap = [&](const std::string& label, bool chunks = false) {
        steps.push_back(Record{label, d.snapshot(chunks)});
    };
    auto hooks = [&](const std::string& label) {
        steps.push_back(Record{label, d.hook_summary()});
    };
    auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };

    steps.push_back(Record{"init", d.init_summary()});
    d.power();
    snap("power");
    hooks("power_hooks");

    if (board == 27) {
        d.set_db(0x00);
        w(0x8000, 0x00);
        snap("w_b_00");
        w(0x8000, 0x01);
        snap("w_b_01");
        w(0x8001, 0x99);
        snap("w_a_8001");
        w(0xA5A4, 0x11);
        snap("w_a_a5a4");
        w(0xFFFF, 0x22);
        snap("w_a_ffff");
        w(0x8000, 0xFE);
        snap("w_b_fe");
        w(0x9000, 0x33);
        snap("w_a_9000");
        w(0x7FFF, 0x77);
        snap("w_7fff_ignored");
    } else if (board == 36) {
        snap("read4100_initial");
        w(0x8000, 0x12);
        snap("w_8000_12");
        w(0x8FFF, 0x23);
        snap("w_8fff_23");
        w(0xC000, 0x34);
        snap("w_c000_34");
        w(0xD123, 0xF1);
        snap("w_d123_f1");
        w(0xFFFE, 0x05);
        snap("w_fffe_05");
        w(0xFFFF, 0xAA);
        snap("w_ffff_ignored");
        w(0x8123, 0x77);
        snap("w_8123_77");
        w(0xC123, 0x48);
        snap("w_c123_48");
    } else if (board == 41) {
        w(0x6000, 0x99);
        snap("w0_6000");
        w(0x67FF, 0x00);
        snap("w0_67ff");
        w(0x6800, 0xAA);
        snap("w0_6800_ignored");
        w(0x8002, 0x00);
        snap("w1_8002");
        w(0x8003, 0x00);
        snap("w1_8003");
        w(0x6100, 0x00);
        snap("w0_6100");
        w(0x8001, 0x00);
        snap("w1_noop_bit2_clear");
        w(0x65FF, 0x00);
        snap("w0_65ff");
        w(0xFFFF, 0x00);
        snap("w1_ffff");
    } else if (board == 46) {
        w(0x6000, 0x21);
        snap("w0_21");
        w(0x7FFF, 0x0F);
        snap("w0_7fff_0f");
        w(0x5FFF, 0xAA);
        snap("w_5fff_ignored");
        w(0x8000, 0x51);
        snap("w1_8000_51");
        w(0xFFFF, 0xF7);
        snap("w1_ffff_f7");
    } else if (board == 51) {
        w(0x6000, 0x12);
        snap("mode_12");
        w(0x7FFF, 0xFF);
        snap("mode_7fff_ff");
        w(0x8000, 0x05);
        snap("bank5_8000");
        w(0xC000, 0x0B);
        snap("bankB_c000");
        w(0xFFFF, 0x15);
        snap("bank5_ffff_mode12");
        w(0x6000, 0x01);
        snap("mode0_else");
        w(0x8000, 0x0E);
        snap("bankE_mode0");
        w(0x5FFF, 0xAA);
        snap("w_5fff_ignored");
    } else if (board == 53) {
        w(0x8000, 0x07);
        snap("hi_8000_07");
        w(0x6000, 0x07);
        snap("lo_07");
        w(0x8000, 0x02);
        snap("hi_02");
        w(0x6000, 0x30);
        snap("lo_30_bit4");
        w(0x6000, 0x52);
        snap("lo_52_ignored");
        w(0x8000, 0x05);
        snap("hi_05");
        w(0x7FFF, 0x01);
        snap("lo_7fff_ignored");
        d.reset();
        snap("reset");
        w(0x6000, 0x27);
        snap("lo_27_after_reset");
        // Chip bits: 0xC selects chip 3, which is unmapped (a null page at
        // $6000, so the read list must not dereference it).  The chip1
        // scenes use a chip-1 value instead (0x24).
        if (scene == "chip1" || scene == "chip1_4") {
            w(0x6000, 0x24);
            snap("lo_24_chip1_bits");
        } else {
            w(0x6000, 0x2F);
            snap("lo_2f_chip3_bits");
        }
        w(0x8000, 0x03);
        snap("hi_03");
        w(0x6000, 0x10);
        snap("lo_10_bit4");
        w(0x6000, 0x60);
        snap("lo_60_ignored");
        w(0x8000, 0xFF);
        snap("hi_ff");
    } else if (board == 57) {
        snap("read6000_initial");
        w(0x8000, 0x1F);
        snap("chr_1f");
        w(0x8800, 0x20);
        snap("prg_20");
        w(0x8FFF, 0x9D);
        snap("prg_9d");
        w(0xA000, 0x02);
        snap("chr_a000_02");
        w(0x87FF, 0x10);
        snap("chr_87ff");
        w(0x8800, 0xFF);
        snap("prg_ff");
        d.reset();
        snap("reset_1");
        d.reset();
        snap("reset_2");
        d.reset();
        snap("reset_3");
        d.reset();
        snap("reset_4_wrap");
    } else if (board == 170) {
        d.set_db(0x00);
        snap("power_db00");
        w(0x6502, 0x41);
        snap("w6502_41");
        d.set_db(0x7F);
        snap("db7f");
        d.set_db(0x80);
        snap("db80");
        d.set_db(0x55);
        snap("db55");
        d.set_db(0x00);
        w(0x7000, 0x3F);
        snap("w7000_3f");
        w(0x7000, 0x40);
        snap("w7000_40");
        w(0x6502, 0xBF);
        snap("w6502_bf");
        w(0x6502, 0xFF);
        snap("w6502_ff");
        w(0x6503, 0x40);
        snap("w6503_ignored");
        w(0x7001, 0x40);
        snap("w7001_ignored");
        d.set_db(0x22);
        snap("db22_reg80");
        d.set_db(0x00);
    }

    // State-restore hook: corrupt the bus tables, then GameStateRestore(0)
    // must re-apply the board's Sync() (and only Sync()).
    snap("before_corrupt");
    fceu11::g_bus.setprg32(0x8000, 0x01);
    fceu11::g_bus.setchr8(0x01);
    fceu11::g_bus.setmirror(2);
    snap("restore_corrupt");
    d.state_restore();
    snap("restore_after");

    snap("state_before_reset", true);
    d.reset();
    snap("after_reset");
    snap("state_after_reset", true);
    return steps;
}

struct SceneSpec {
    uint32_t board;
    const char* scene;
};

const SceneSpec kScenes[] = {
    {27, "chr8k"},  {27, "chr16k"}, {36, "default"}, {41, "default"},
    {46, "default"}, {51, "default"}, {53, "default"}, {53, "chip1_4"},
    {53, "chip1"},  {53, "chip4"},  {57, "default"}, {170, "default"},
};

struct Fixture {
    std::vector<SceneRun> scenes;
};

bool parse_lines(const std::vector<std::string>& lines, std::vector<Record>& out) {
    for (const std::string& raw : lines) {
        std::string line = raw;
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.rfind("STEP ", 0) != 0) continue;
        std::string rest = line.substr(5);
        const size_t sp = rest.find(' ');
        Record rec;
        if (sp == std::string::npos) {
            rec.label = rest;
        } else {
            rec.label = rest.substr(0, sp);
            rec.snapshot = rest.substr(sp + 1);
        }
        out.push_back(rec);
    }
    return true;
}

bool read_fixture(Fixture& out) {
    std::ifstream in(kGoldenPath);
    if (!in) return false;
    std::string line;
    bool in_scene = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("scene ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag, name;
            uint32_t board = 0;
            size_t n = 0;
            ss >> tag >> board >> name >> n;
            SceneRun run;
            run.board = board;
            run.scene = name;
            out.scenes.push_back(run);
            in_scene = true;
            continue;
        }
        if (!in_scene) continue;
        if (line.rfind("  ", 0) != 0) continue;
        std::string rest = line.substr(2);
        const size_t sp = rest.find(' ');
        Record rec;
        rec.label = rest.substr(0, sp);
        rec.snapshot = (sp == std::string::npos) ? std::string() : rest.substr(sp + 1);
        out.scenes.back().steps.push_back(rec);
    }
    return !out.scenes.empty();
}

std::string self_exe(const char* argv0) {
    std::string exe = argv0 ? argv0 : "fceux11_mapper_f05_test";
#ifndef _WIN32
    if (exe.find('/') == std::string::npos) exe = "./" + exe;
#endif
    return exe;
}

bool run_scene(const std::string& exe, uint32_t board, const std::string& scene,
               SceneRun& out, std::string& err) {
    std::ostringstream cmd;
    cmd << '"' << exe << "\" --board " << board << " --scene " << scene;
    FILE* pipe = f05_popen(cmd.str().c_str(), "r");
    if (!pipe) {
        err = "popen failed for: " + cmd.str();
        return false;
    }
    std::vector<std::string> lines;
    char buf[4096];
    while (std::fgets(buf, sizeof(buf), pipe)) {
        std::string s(buf);
        while (!s.empty() && (s.back() == '\n' || s.back() == '\r')) s.pop_back();
        lines.push_back(s);
    }
#ifdef _WIN32
    const int rc = f05_pclose(pipe);
    const bool ok_exit = (rc == 0);
#else
    const int st = f05_pclose(pipe);
    const bool ok_exit = (st != -1 && WIFEXITED(st) && WEXITSTATUS(st) == 0);
#endif
    if (!ok_exit) {
        err = "child failed for board " + std::to_string(board) + " scene " + scene;
        return false;
    }
    out.board = board;
    out.scene = scene;
    out.steps.clear();
    parse_lines(lines, out.steps);
    if (out.steps.empty()) {
        err = "child produced no STEP lines for board " + std::to_string(board) +
              " scene " + scene;
        return false;
    }
    return true;
}

int run_child(uint32_t board, const std::string& scene) {
    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    GameHBIRQHook = nullptr;
    GameHBIRQHook2 = nullptr;
    PPU_hook = nullptr;
    GameStateRestore = nullptr;
    const std::vector<Record> steps = drive(board, scene);
    for (const Record& r : steps) {
        printf("STEP %s %s\n", r.label.c_str(), r.snapshot.c_str());
    }
    std::fflush(stdout);
    fceu11::Kill();
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, nullptr, _IONBF, 0);

    uint32_t child_board = 0;
    std::string child_scene;
    for (int i = 1; i < argc; ++i) {
        if (std::strcmp(argv[i], "--board") == 0 && i + 1 < argc) {
            child_board = static_cast<uint32_t>(std::strtoul(argv[++i], nullptr, 10));
        } else if (std::strcmp(argv[i], "--scene") == 0 && i + 1 < argc) {
            child_scene = argv[++i];
        }
    }
    if (child_board != 0) {
        return run_child(child_board, child_scene);
    }

    printf("=== mapper F05 behavioural fingerprint (P3 batch 1 anchor) ===\n\n");

    const std::string exe = self_exe(argc > 0 ? argv[0] : nullptr);
    const char* capture_env = std::getenv("FCEUX11_MAPPER_F05_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    std::vector<SceneRun> runs;
    for (const SceneSpec& spec : kScenes) {
        SceneRun run;
        std::string err;
        if (!run_scene(exe, spec.board, spec.scene, run, err)) {
            printf("FAIL: %s\n", err.c_str());
            return 1;
        }
        printf("  scene %u %s: %zu steps\n", run.board, run.scene.c_str(),
               run.steps.size());
        runs.push_back(run);
    }

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            return 1;
        }
        out << "# mapper F05 behavioural fingerprint v1 (P3 batch 1 anchor)\n";
        out << "# captured from the legacy implementation before migration\n";
        out << "# one section per scene: scene <board> <name> <steps>\n";
        out << "# one line per step:   <label> <snapshot>\n";
        out << "# p= CPU pages $6000-$FFFF as chip:2KB-page; c= CHR 1KB pages;\n";
        out << "# m= nametable pages + PPUNTARAM; i= FCEU_IQEXT; d= CPU DB;\n";
        out << "# r= reads through installed handlers; k= savestate chunks\n";
        out << "scenes " << runs.size() << "\n";
        for (const SceneRun& run : runs) {
            out << "scene " << run.board << " " << run.scene << " "
                << run.steps.size() << "\n";
            for (const Record& r : run.steps) {
                out << "  " << r.label << " " << r.snapshot << "\n";
            }
        }
        out.flush();
        printf("captured %zu scenes into %s\n", runs.size(), kGoldenPath);
        return 0;
    }

    Fixture fixture;
    if (!read_fixture(fixture)) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        return 1;
    }

    check(fixture.scenes.size() == runs.size(),
          "the fixture covers every scene under test");
    for (size_t s = 0; s < runs.size() && s < fixture.scenes.size(); ++s) {
        const SceneRun& want = fixture.scenes[s];
        const SceneRun& got = runs[s];
        const std::string name = std::to_string(got.board) + "/" + got.scene;
        if (want.board != got.board || want.scene != got.scene) {
            printf("      scene %zu mismatch: captured %u/%s, live %u/%s\n", s,
                   want.board, want.scene.c_str(), got.board, got.scene.c_str());
            check(false, name + " header");
            continue;
        }
        check(want.steps.size() == got.steps.size(),
              name + " step count (" + std::to_string(got.steps.size()) + ")");
        for (size_t i = 0; i < got.steps.size() && i < want.steps.size(); ++i) {
            const Record& wrec = want.steps[i];
            const Record& grec = got.steps[i];
            const std::string label = name + " " + grec.label;
            if (grec.label != wrec.label) {
                printf("      scene %zu step %zu label mismatch: captured %s, live %s\n",
                       s, i, wrec.label.c_str(), grec.label.c_str());
                check(false, label);
                continue;
            }
            if (grec.snapshot == wrec.snapshot) {
                check(true, label);
            } else {
                printf("      captured: %s\n      live:     %s\n",
                       wrec.snapshot.c_str(), grec.snapshot.c_str());
                check(false, label);
            }
        }
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
