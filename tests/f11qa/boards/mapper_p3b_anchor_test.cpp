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
// mapper_p3b_anchor_test.cpp -- P3 batch 2 anchors (worker B: stable keys
// origF11 / origF12 / origF14) against the behavioural fingerprints captured
// from the legacy implementation before migration.
//
// Each scenario runs in its own fresh subprocess: the legacy boards keep
// file-scope statics and Init/Power do not clear every register, while the
// Rust backend gives every context a fresh zero state.  The parent aggregates
// the children into one fixture per stable key, so the same golden stays
// valid after the boards move to the Rust backend.
//
// Capture mode (once, before migration):
//   FCEUX11_P3B_ANCHOR_CAPTURE=1 mapper_p3b_anchor_test
// It rewrites the three fixtures from the current implementation, so it must
// only ever be run against the legacy code.  After the migration the same
// fixtures stay valid because the drivers only call the public Init symbols
// and the engine-facing hooks / readers.

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_p3b_anchor_probe.h"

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

struct FamilySpec {
	const char* name;
	const char* path;
	mapper_p3b_anchor_probe::Family family;
};

const FamilySpec kFamilies[] = {
	{"origF11", "fixtures/golden_origF11_fingerprint.txt",
	 mapper_p3b_anchor_probe::Family::F11},
	{"origF12", "fixtures/golden_origF12_fingerprint.txt",
	 mapper_p3b_anchor_probe::Family::F12},
	{"origF14", "fixtures/golden_origF14_fingerprint.txt",
	 mapper_p3b_anchor_probe::Family::F14},
};

std::string quote_arg(const std::string& s) {
	return "\"" + s + "\"";
}

int run_child(const std::string& scenario_name, const std::string& out_path) {
	const mapper_p3b_anchor_probe::ScenarioInfo* sc = nullptr;
	for (const mapper_p3b_anchor_probe::ScenarioInfo& s :
	     mapper_p3b_anchor_probe::all_scenarios()) {
		if (scenario_name == s.name) {
			sc = &s;
			break;
		}
	}
	if (!sc) {
		printf("FAIL: unknown scenario %s\n", scenario_name.c_str());
		return 2;
	}
	if (!fceu11::Initialize()) {
		printf("FAIL: fceu11::Initialize() returned false\n");
		return 3;
	}
	const std::vector<mapper_p3b_anchor_probe::Step> steps =
		mapper_p3b_anchor_probe::drive(*sc);
	std::ofstream out(out_path, std::ios::trunc);
	if (!out) {
		printf("FAIL: cannot write %s\n", out_path.c_str());
		fceu11::Kill();
		return 4;
	}
	for (const mapper_p3b_anchor_probe::Step& s : steps) {
		out << s.label << ' ' << s.snapshot << "\n";
	}
	out.flush();
	fceu11::Kill();
	return out ? 0 : 5;
}

bool read_fixture(const char* path, std::vector<Record>& out, int& declared) {
	out.clear();
	declared = -1;
	std::ifstream in(path);
	if (!in) return false;
	std::string line;
	bool have_steps = false;
	while (std::getline(in, line)) {
		if (!line.empty() && line.back() == '\r') line.pop_back();
		if (line.empty() || line[0] == '#') continue;
		if (line.rfind("steps ", 0) == 0) {
			std::istringstream ss(line);
			std::string tag;
			ss >> tag >> declared;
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

int family_index(mapper_p3b_anchor_probe::Family f) {
	return static_cast<int>(f);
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

	printf("=== mapper P3 batch 2 anchors (origF11 / origF12 / origF14) ===\n\n");

	const std::string exe = std::filesystem::absolute(argv[0]).string();
	std::vector<Record> live[3];
	bool children_ok = true;
	for (const mapper_p3b_anchor_probe::ScenarioInfo& sc :
	     mapper_p3b_anchor_probe::all_scenarios()) {
		const std::string tmp =
			std::string("p3b_anchor_tmp_") + sc.name + ".txt";
		std::error_code ec;
		std::filesystem::remove(tmp, ec);
		// cmd.exe strips only the first and last quote of the /c argument, so
		// the whole command is wrapped once more around the quoted paths.
		std::string cmd = "\"" + quote_arg(exe) + " --scenario " +
			quote_arg(sc.name) + " --out " + quote_arg(tmp) + "\"";
		const int rc = std::system(cmd.c_str());
		if (rc != 0) {
			printf("FAIL: child %s exited with %d\n", sc.name, rc);
			children_ok = false;
		}
		std::ifstream in(tmp);
		if (!in) {
			printf("FAIL: child %s produced no output file\n", sc.name);
			children_ok = false;
			continue;
		}
		const int fi = family_index(sc.family);
		std::string line;
		while (std::getline(in, line)) {
			if (!line.empty() && line.back() == '\r') line.pop_back();
			if (line.empty()) continue;
			std::istringstream ss(line);
			Record rec;
			ss >> rec.label >> rec.snapshot;
			if (rec.label.empty()) continue;
			rec.label = std::string(sc.name) + "_" + rec.label;
			live[fi].push_back(rec);
		}
		in.close();
		std::filesystem::remove(tmp, ec);
	}

	const char* capture_env = std::getenv("FCEUX11_P3B_ANCHOR_CAPTURE");
	const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

	if (capture) {
		if (!children_ok) {
			printf("FAIL: child failure; refusing to write the fixtures\n");
			return 1;
		}
		for (const FamilySpec& fam : kFamilies) {
			const std::vector<Record>& recs = live[family_index(fam.family)];
			if (recs.empty()) {
				printf("FAIL: no records for %s\n", fam.name);
				return 1;
			}
			std::ofstream out(fam.path, std::ios::trunc);
			if (!out) {
				printf("FAIL: cannot write %s\n", fam.path);
				return 1;
			}
			out << "# mapper family " << fam.name
			    << " behavioural fingerprint v1 (P3 batch 2 anchor)\n";
			out << "# captured from the legacy implementation (legacy HEAD 72fb9e7)"
			    << " before migration\n";
			out << "# one line per step: <scenario>_<label> <snapshot>\n";
			out << "# p= 20 CPU pages $6000-$FFFF (2 KiB each) as chip:pageIndex\n";
			out << "# c= 8 PPU pages $0000-$1FFF (1 KiB each) as CHR 1KiB page index\n";
			out << "# m= 4 nametable pages (0/1/x) + PPUNTARAM; i= FCEU_IQEXT level;"
			    << " d= CPU DB\n";
			out << "# r= reads through installed read handlers at the scenario list\n";
			out << "# k= savestate chunks in registration order (tag:hex)\n";
			out << "# init= hook flags; windows_post= non-default read/write windows\n";
			out << "steps " << recs.size() << "\n";
			for (const Record& r : recs) {
				out << "  " << r.label << ' ' << r.snapshot << "\n";
			}
			out.flush();
			printf("captured %zu steps into %s\n", recs.size(), fam.path);
		}
		return 0;
	}

	for (const FamilySpec& fam : kFamilies) {
		const std::vector<Record>& got_steps = live[family_index(fam.family)];
		std::vector<Record> fixture;
		int declared = -1;
		printf("--- %s ---\n", fam.name);
		if (!read_fixture(fam.path, fixture, declared)) {
			printf("FAIL: cannot read %s\n", fam.path);
			++g_fail;
			continue;
		}
		check(children_ok, "every scenario child process produced its steps");
		check(declared == static_cast<int>(fixture.size()),
		      std::string(fam.name) + " steps header matches fixture size");
		check(fixture.size() == got_steps.size(),
		      std::string(fam.name) + " fixture covers every step under test (" +
		      std::to_string(got_steps.size()) + " steps)");
		for (size_t i = 0; i < got_steps.size() && i < fixture.size(); ++i) {
			const Record& want = fixture[i];
			const Record& got = got_steps[i];
			if (got.label != want.label) {
				printf("      step %zu label mismatch: captured %s, live %s\n",
				       i, want.label.c_str(), got.label.c_str());
				check(false, want.label);
				continue;
			}
			if (got.snapshot == want.snapshot) {
				check(true, want.label);
			} else {
				printf("      captured: %s\n      live:     %s\n",
				       want.snapshot.c_str(), got.snapshot.c_str());
				check(false, want.label);
			}
		}
	}

	printf("\n=== Results ===\n");
	printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
	printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
	return g_fail == 0 ? 0 : 1;
}
