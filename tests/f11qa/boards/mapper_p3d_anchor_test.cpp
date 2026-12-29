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
// mapper_p3d_anchor_test.cpp -- P3 batch-2 worker D anchors: the seven
// UNIF-only families origF03 / origF04 / origF43 / origF44 / origF45 /
// origF46 / origF49 against the behavioural fingerprints captured from the
// legacy implementation before migration.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md
// (r4 §1.5 stable origFxx keys) and the P3 batch-2 baseline
// (docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批执行基线-2026-12-29.md).
// The families have no iNES number and the repo has no .unf fixture, so the
// anchors are per-family frozen behavioural fingerprints captured from legacy.
//
// Each of the 18 boards runs in its own fresh child process (the legacy
// boards keep file-scope statics).  The parent aggregates the child steps
// into one fixture per stable key:
//   tests/fixtures/golden_origF03_fingerprint.txt  (8 boards)
//   tests/fixtures/golden_origF04_fingerprint.txt  (5 boards)
//   tests/fixtures/golden_origF43_fingerprint.txt  (RT-01)
//   tests/fixtures/golden_origF44_fingerprint.txt  (DREAMTECH01)
//   tests/fixtures/golden_origF45_fingerprint.txt  (NovelDiamond9999999in1)
//   tests/fixtures/golden_origF46_fingerprint.txt  (MARIO1-MALEE2)
//   tests/fixtures/golden_origF49_fingerprint.txt  (SB-2000)
//
// Capture mode (once, before the migration, legacy tree only):
//   FCEUX11_MAPPER_P3D_CAPTURE=1 fceux11_mapper_p3d_anchor_test
// After migration the same fixtures stay valid because the drivers only call
// the boards' public Init symbols and engine-facing hooks / handlers.

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_p3d_anchor_probe.h"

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

struct Record {
    std::string label;
    std::string snapshot;
};

struct Family {
    const char* key;
    const char* golden_path;
};

const Family kFamilies[] = {
    {"origF03", "fixtures/golden_origF03_fingerprint.txt"},
    {"origF04", "fixtures/golden_origF04_fingerprint.txt"},
    {"origF43", "fixtures/golden_origF43_fingerprint.txt"},
    {"origF44", "fixtures/golden_origF44_fingerprint.txt"},
    {"origF45", "fixtures/golden_origF45_fingerprint.txt"},
    {"origF46", "fixtures/golden_origF46_fingerprint.txt"},
    {"origF49", "fixtures/golden_origF49_fingerprint.txt"},
};

constexpr size_t kFamilyCount = sizeof(kFamilies) / sizeof(kFamilies[0]);

std::string quote_arg(const std::string& s) {
    return "\"" + s + "\"";
}

int run_child(int scenario, const std::string& out_path) {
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
        out << s.label << ' ' << s.snapshot << "\n";
    }
    out.flush();
    fceu11::Kill();
    return out ? 0 : 4;
}

bool read_child_output(const std::string& path, const std::string& prefix,
                       std::vector<Record>& out) {
    std::ifstream in(path);
    if (!in) return false;
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty()) continue;
        std::istringstream ss(line);
        Record rec;
        ss >> rec.label >> rec.snapshot;
        if (rec.label.empty()) continue;
        rec.label = prefix + "_" + rec.label;
        out.push_back(rec);
    }
    return true;
}

bool read_fixture(const char* path, std::vector<Record>& out) {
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

void write_fixture(const Family& fam, const std::vector<Record>& recs, bool& all_ok) {
    std::ofstream out(fam.golden_path, std::ios::trunc);
    if (!out) {
        printf("FAIL: cannot write %s\n", fam.golden_path);
        all_ok = false;
        return;
    }
    out << "# UNIF-only family " << fam.key
        << " behavioural fingerprint v1 (P3 batch-2 worker D anchor)\n";
    out << "# captured from the legacy implementation (HEAD 72fb9e7) before migration\n";
    out << "# one line per step: <scenario>_<label> <snapshot>\n";
    out << "# p= 20 CPU pages $6000-$FFFF as chip:offset into the probe PRG chips (or ----)\n";
    out << "# c= 8 PPU pages $0000-$1FFF as chip:offset into the probe CHR chip\n";
    out << "# m= 4 nametable pages (0/1/x) + PPUNTARAM; i= IRQlow & (IQFCOUNT|IQEXT)\n";
    out << "# x= PRG chip metadata for chips 00/01/10 (size:ram:masks)\n";
    out << "# r= bytes read through installed read handlers (-- when default)\n";
    out << "# s= probe spy log of writes to $4011/$4015 (none when empty)\n";
    out << "# k= AddExState records in registration order (tag:len:payload/head:tail)\n";
    out << "steps " << recs.size() << "\n";
    for (const Record& r : recs) {
        out << "  " << r.label << ' ' << r.snapshot << "\n";
    }
    out.flush();
    if (!out) all_ok = false;
    printf("captured %zu steps into %s\n", recs.size(), fam.golden_path);
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);

    int child_scenario = -1;
    std::string child_out;
    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--scenario" && i + 1 < argc) {
            child_scenario = std::atoi(argv[++i]);
        } else if (arg == "--out" && i + 1 < argc) {
            child_out = argv[++i];
        }
    }
    if (child_scenario >= 0) return run_child(child_scenario, child_out);

    printf("=== P3 batch-2 worker D anchors (UNIF-only origF03/04/43/44/45/46/49) ===\n\n");

    const std::string exe = std::filesystem::absolute(argv[0]).string();
    std::map<std::string, std::vector<Record>> live;
    std::vector<std::string> family_order;
    for (size_t i = 0; i < kFamilyCount; ++i) family_order.push_back(kFamilies[i].key);

    bool children_ok = true;
    const auto& scs = mapper_p3d_anchor_probe::scenarios();
    for (const mapper_p3d_anchor_probe::ScenarioInfo& sc : scs) {
        const std::string tmp = std::string("p3d_anchor_tmp_") + sc.key + ".txt";
        std::error_code ec;
        std::filesystem::remove(tmp, ec);
        std::string cmd = "\"" + quote_arg(exe) + " --scenario " +
                          std::to_string(sc.id) + " --out " + quote_arg(tmp) + "\"";
        const int rc = std::system(cmd.c_str());
        if (rc != 0) {
            printf("FAIL: child %s exited with %d\n", sc.key, rc);
            children_ok = false;
        }
        std::vector<Record> recs;
        if (!read_child_output(tmp, sc.key, recs)) {
            printf("FAIL: child %s produced no output file\n", sc.key);
            children_ok = false;
            continue;
        }
        std::filesystem::remove(tmp, ec);
        std::vector<Record>& dst = live[sc.family];
        dst.insert(dst.end(), recs.begin(), recs.end());
    }

    const char* capture_env = std::getenv("FCEUX11_MAPPER_P3D_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        if (!children_ok) {
            printf("FAIL: child failure; refusing to write the fixtures\n");
            return 1;
        }
        bool ok = true;
        for (size_t i = 0; i < kFamilyCount; ++i) {
            write_fixture(kFamilies[i], live[kFamilies[i].key], ok);
        }
        return ok ? 0 : 1;
    }

    check(children_ok, "every scenario child process produced its steps");
    for (size_t fi = 0; fi < kFamilyCount; ++fi) {
        const Family& fam = kFamilies[fi];
        const std::vector<Record>& got = live[fam.key];
        std::vector<Record> want;
        const bool have = read_fixture(fam.golden_path, want);
        check(have, std::string(fam.key) + " fixture readable (" + fam.golden_path + ")");
        if (!have) continue;
        check(want.size() == got.size(),
              std::string(fam.key) + " fixture covers every step (" +
                  std::to_string(got.size()) + " live, " +
                  std::to_string(want.size()) + " captured)");
        const size_t n = std::min(want.size(), got.size());
        int fam_fail = 0;
        for (size_t i = 0; i < n; ++i) {
            const Record& w = want[i];
            const Record& g = got[i];
            if (g.label != w.label) {
                printf("      step %zu label mismatch: captured %s, live %s\n",
                       i, w.label.c_str(), g.label.c_str());
                check(false, std::string(fam.key) + "/" + w.label);
                ++fam_fail;
                continue;
            }
            if (g.snapshot == w.snapshot) {
                check(true, std::string(fam.key) + "/" + w.label);
            } else {
                printf("      captured: %s\n      live:     %s\n",
                       w.snapshot.c_str(), g.snapshot.c_str());
                check(false, std::string(fam.key) + "/" + w.label);
                ++fam_fail;
            }
        }
        printf("  %s: %zu steps, %d mismatches\n", fam.key, n, fam_fail);
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
