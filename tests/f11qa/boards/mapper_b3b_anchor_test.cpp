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
// mapper_b3b_anchor_test.cpp -- P3 batch 3 worker B anchor gate for the
// stable keys origH02 / origH03 / origH04 / origH05.
//
// Each scenario drives one legacy board in its own child process (the test
// binary re-executes itself with --scenario) and the parent aggregates the
// snapshot lines into one fixture per stable key:
//   tests/fixtures/golden_origH02_fingerprint.txt
//   tests/fixtures/golden_origH03_fingerprint.txt
//   tests/fixtures/golden_origH04_fingerprint.txt
//   tests/fixtures/golden_origH05_fingerprint.txt
// UNIF-only boards are driven by calling their legacy Init symbols directly;
// no .unf fixture is created.
//
// Capture mode (once, against the legacy code only):
//   FCEUX11_MAPPER_B3B_CAPTURE=1 mapper_b3b_anchor_test
// After capture the fixtures are frozen; the migration must pass them
// verbatim without re-capturing.

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_b3b_anchor_probe.h"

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

struct SceneOut {
    std::string name;
    std::vector<Record> steps;
};

struct FamilyDef {
    const char* key;
    const char* path;
};

const FamilyDef kFamilies[] = {
    {"origH02", "fixtures/golden_origH02_fingerprint.txt"},
    {"origH03", "fixtures/golden_origH03_fingerprint.txt"},
    {"origH04", "fixtures/golden_origH04_fingerprint.txt"},
    {"origH05", "fixtures/golden_origH05_fingerprint.txt"},
};

std::string quote_arg(const std::string& s) {
    return "\"" + s + "\"";
}

int run_child(const std::string& scenario, const std::string& out_path) {
    const mapper_b3b_anchor_probe::ScenarioDef* def = nullptr;
    for (const auto& sc : mapper_b3b_anchor_probe::scenarios()) {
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
    const std::vector<mapper_b3b_anchor_probe::Step> steps =
        mapper_b3b_anchor_probe::drive(*def);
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

std::vector<Record> flatten_scenes(const std::vector<SceneOut>& scenes) {
    std::vector<Record> out;
    for (const SceneOut& sc : scenes) {
        for (const Record& r : sc.steps) {
            out.push_back(Record{sc.name + "_" + r.label, r.snapshot});
        }
    }
    return out;
}

bool read_family_fixture(const char* path, std::vector<Record>& out,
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
        std::string label;
        std::string snapshot;
        ss >> label >> snapshot;
        if (!label.empty()) {
            out.push_back(Record{current + "_" + label, snapshot});
        }
    }
    return have_scenes && !out.empty();
}

bool write_family_fixture(const FamilyDef& fam, const std::vector<SceneOut>& scenes) {
    std::ofstream out(fam.path, std::ios::trunc);
    if (!out) return false;
    out << "# mapper family " << fam.key
        << " behavioural fingerprint v1 (P3 batch 3 anchor)\n";
    out << "# captured from the legacy implementation before migration (HEAD 23c226c)\n";
    out << "# one section per scenario: scene <name> <steps>\n";
    out << "# one line per step: <label> <snapshot>\n";
    out << "# p= CPU pages $6000-$FFFF as chip:2KB-page (0=PRG chip 0, w=chip 0x10 WRAM);\n";
    out << "# l= low CPU pages $0800/$1000/$1800 in the same token form;\n";
    out << "# c= CHR 1KB pages; m= nametable pages + PPUNTARAM + PPUCHRRAM;\n";
    out << "# cr= CHRram[0..1]; i= FCEU_IQEXT;\n";
    out << "# r= reads through installed handlers; rv= explicit read result;\n";
    out << "# k= savestate chunks in registration order (tag:size:payload or\n";
    out << "#    tag:size:fnv1a64:first16:last16 for chunks > 32 bytes)\n";
    out << "scenes " << scenes.size() << "\n";
    for (const SceneOut& sc : scenes) {
        out << "scene " << sc.name << " " << sc.steps.size() << "\n";
        for (const Record& r : sc.steps) {
            out << "  " << r.label << ' ' << r.snapshot << "\n";
        }
    }
    out.flush();
    return static_cast<bool>(out);
}

}  // namespace

int main(int argc, char** argv) {
    setvbuf(stdout, NULL, _IONBF, 0);

    std::string child_scenario;
    std::string child_out;
    bool child_mode = false;
    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--scenario" && i + 1 < argc) {
            child_scenario = argv[++i];
            child_mode = true;
        } else if (arg == "--out" && i + 1 < argc) {
            child_out = argv[++i];
        }
    }
    if (child_mode) return run_child(child_scenario, child_out);

    printf("=== mapper P3 batch 3 anchors (origH02 / origH03 / origH04 / origH05) ===\n\n");

    const std::string exe = std::filesystem::absolute(argv[0]).string();
    bool children_ok = true;

    std::vector<std::vector<SceneOut>> family_scenes(sizeof(kFamilies) / sizeof(kFamilies[0]));
    for (size_t fi = 0; fi < family_scenes.size(); ++fi) {
        const FamilyDef& fam = kFamilies[fi];
        for (const auto& sc : mapper_b3b_anchor_probe::scenarios()) {
            if (std::strcmp(sc.family, fam.key) != 0) continue;
            const std::string tmp = std::string("b3b_probe_tmp_") + fam.key + "_" +
                                    sc.name + ".txt";
            std::error_code ec;
            std::filesystem::remove(tmp, ec);
            std::string cmd = "\"" + quote_arg(exe) + " --scenario " +
                              std::string(sc.name) + " --out " + quote_arg(tmp) + "\"";
            const int rc = std::system(cmd.c_str());
            if (rc != 0) {
                printf("FAIL: child %s/%s exited with %d\n", fam.key, sc.name, rc);
                children_ok = false;
            }
            SceneOut scene;
            scene.name = sc.name;
            std::ifstream in(tmp);
            if (!in) {
                printf("FAIL: child %s/%s produced no output file\n", fam.key, sc.name);
                children_ok = false;
                continue;
            }
            std::string line;
            while (std::getline(in, line)) {
                if (!line.empty() && line.back() == '\r') line.pop_back();
                if (line.empty()) continue;
                std::istringstream ss(line);
                Record rec;
                ss >> rec.label >> rec.snapshot;
                if (!rec.label.empty()) scene.steps.push_back(rec);
            }
            in.close();
            std::filesystem::remove(tmp, ec);
            if (scene.steps.empty()) {
                printf("FAIL: child %s/%s produced zero steps\n", fam.key, sc.name);
                children_ok = false;
            }
            family_scenes[fi].push_back(scene);
        }
    }

    const char* capture_env = std::getenv("FCEUX11_MAPPER_B3B_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        if (!children_ok) {
            printf("FAIL: child failure; refusing to write the fixtures\n");
            return 1;
        }
        bool write_ok = true;
        for (size_t fi = 0; fi < family_scenes.size(); ++fi) {
            const std::vector<Record> flat = flatten_scenes(family_scenes[fi]);
            if (flat.empty()) {
                printf("FAIL: %s produced zero steps; refusing to write\n", kFamilies[fi].key);
                write_ok = false;
                continue;
            }
            if (!write_family_fixture(kFamilies[fi], family_scenes[fi])) {
                printf("FAIL: cannot write %s\n", kFamilies[fi].path);
                write_ok = false;
                continue;
            }
            printf("captured %zu steps (%zu scenarios) into %s\n",
                   flat.size(), family_scenes[fi].size(), kFamilies[fi].path);
        }
        return write_ok ? 0 : 1;
    }

    check(children_ok, "every scenario child process produced its steps");
    for (size_t fi = 0; fi < family_scenes.size(); ++fi) {
        const FamilyDef& fam = kFamilies[fi];
        const std::vector<Record> live = flatten_scenes(family_scenes[fi]);
        std::vector<Record> fixture;
        int fixture_scenes = 0;
        const bool loaded = read_family_fixture(fam.path, fixture, fixture_scenes);
        check(loaded, std::string(fam.key) + " golden fixture is readable and non-empty");
        check(fixture_scenes == static_cast<int>(family_scenes[fi].size()),
              std::string(fam.key) + " golden covers every scenario (" +
              std::to_string(family_scenes[fi].size()) + ")");
        check(fixture.size() == live.size(),
              std::string(fam.key) + " golden covers every step (" +
              std::to_string(live.size()) + " steps)");
        for (size_t i = 0; i < live.size(); ++i) {
            if (i >= fixture.size()) {
                check(false, fam.key + std::string("_") + live[i].label);
                continue;
            }
            const Record& want = fixture[i];
            const Record& got = live[i];
            if (got.label != want.label) {
                printf("      step %zu label mismatch: captured %s, live %s\n",
                       i, want.label.c_str(), got.label.c_str());
                check(false, want.label);
                continue;
            }
            if (got.snapshot == want.snapshot) {
                ++g_pass;
            } else {
                printf("      step %s snapshot mismatch:\n      captured: %s\n      live:     %s\n",
                       want.label.c_str(), want.snapshot.c_str(), got.snapshot.c_str());
                ++g_fail;
                printf("      FAIL: %s\n", want.label.c_str());
            }
        }
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}