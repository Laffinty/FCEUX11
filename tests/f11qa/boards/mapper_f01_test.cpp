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
// mapper_f01_test.cpp -- family F01 (62/71/72/75/79/88+154/108/120) against
// the behavioural fingerprint captured from the legacy implementation before
// migration.
//
// Each board is driven in its own fresh subprocess: the legacy boards keep
// file-scope statics (and 88 / 154 share them), while the Rust backend gives
// every context a fresh zero state.  The parent aggregates the children into
// one fixture, so the same golden stays valid after the boards move to Rust.
//
// Capture mode (once, before the migration):
//   FCEUX11_MAPPER_F01_CAPTURE=1 mapper_f01_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the legacy code.  After the migration the same fixture
// stays valid because the drivers only call the public Init symbols and the
// engine-facing hooks / readers.

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_f01_probe.h"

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

struct Scenario {
	const char* name;
	uint32_t board;
	int mirror;
};

// The legacy statics are per process, so every board (and both hardmirr
// values for mapper 71) runs in its own child process.
const Scenario kScenarios[] = {
	{"62", 62, 0},
	{"71m0", 71, 0},
	{"71m1", 71, 1},
	{"72", 72, 1},
	{"75", 75, 1},
	{"79", 79, 1},
	{"88", 88, 1},
	{"154", 154, 1},
	{"108", 108, 1},
	{"120", 120, 1},
};

constexpr const char* kGoldenPath = "fixtures/golden_f01_fingerprint.txt";

std::string quote_arg(const std::string& s) {
	return "\"" + s + "\"";
}

int run_child(uint32_t board, int mirror, const std::string& out_path) {
	if (!fceu11::Initialize()) {
		printf("FAIL: fceu11::Initialize() returned false\n");
		return 2;
	}
	const std::vector<mapper_f01_probe::Step> steps =
		mapper_f01_probe::drive(board, mirror);
	std::ofstream out(out_path, std::ios::trunc);
	if (!out) {
		printf("FAIL: cannot write %s\n", out_path.c_str());
		fceu11::Kill();
		return 3;
	}
	for (const mapper_f01_probe::Step& s : steps) {
		out << s.label << ' ' << s.snapshot << "\n";
	}
	out.flush();
	fceu11::Kill();
	return out ? 0 : 4;
}

bool read_fixture(std::vector<Record>& out) {
	std::ifstream in(kGoldenPath);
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

}  // namespace

int main(int argc, char** argv) {
	setvbuf(stdout, NULL, _IONBF, 0);

	uint32_t child_board = 0;
	int child_mirror = 0;
	std::string child_out;
	bool child_mode = false;
	for (int i = 1; i < argc; ++i) {
		const std::string arg = argv[i];
		if (arg == "--board" && i + 1 < argc) {
			child_board = static_cast<uint32_t>(std::strtoul(argv[++i], nullptr, 0));
			child_mode = true;
		} else if (arg == "--mirror" && i + 1 < argc) {
			child_mirror = std::atoi(argv[++i]);
		} else if (arg == "--out" && i + 1 < argc) {
			child_out = argv[++i];
		}
	}
	if (child_mode) return run_child(child_board, child_mirror, child_out);

	printf("=== mapper family F01 behavioural fingerprint (P3 batch 1 anchor) ===\n\n");

	const std::string exe = std::filesystem::absolute(argv[0]).string();
	std::vector<Record> steps;
	bool children_ok = true;
	for (const Scenario& sc : kScenarios) {
		const std::string tmp = std::string("f01_probe_tmp_") + sc.name + ".txt";
		std::error_code ec;
		std::filesystem::remove(tmp, ec);
		// cmd.exe strips only the first and last quote of the /c argument, so
		// the whole command is wrapped once more around the quoted paths.
		std::string cmd = "\"" + quote_arg(exe) + " --board " +
			std::to_string(sc.board) + " --mirror " + std::to_string(sc.mirror) +
			" --out " + quote_arg(tmp) + "\"";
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
		std::string line;
		while (std::getline(in, line)) {
			if (!line.empty() && line.back() == '\r') line.pop_back();
			if (line.empty()) continue;
			std::istringstream ss(line);
			Record rec;
			ss >> rec.label >> rec.snapshot;
			if (rec.label.empty()) continue;
			rec.label = std::string(sc.name) + "_" + rec.label;
			steps.push_back(rec);
		}
		in.close();
		std::filesystem::remove(tmp, ec);
	}

	const char* capture_env = std::getenv("FCEUX11_MAPPER_F01_CAPTURE");
	const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

	if (capture) {
		if (!children_ok) {
			printf("FAIL: child failure; refusing to write the fixture\n");
			return 1;
		}
		std::ofstream out(kGoldenPath, std::ios::trunc);
		if (!out) {
			printf("FAIL: cannot write %s\n", kGoldenPath);
			return 1;
		}
		out << "# mapper family F01 behavioural fingerprint v1 (P3 batch 1 anchor)\n";
		out << "# captured from the legacy implementation before migration\n";
		out << "# one line per step: <scenario>_<label> <snapshot>\n";
		out << "# p= 20 CPU pages $6000-$FFFF (2 KiB each) bank-fill byte\n";
		out << "# c= 8 PPU pages $0000-$1FFF (1 KiB each) two page-id bytes\n";
		out << "# m= 4 nametable pages (0/1/x) + PPUNTARAM; i= FCEU_IQEXT level\n";
		out << "# r= reads at 6000/7000/8000/A000/C000/E000 (-- when default)\n";
		out << "# k= board savestate chunks in registration order (tag:hex)\n";
		out << "steps " << steps.size() << "\n";
		for (const Record& r : steps) {
			out << "  " << r.label << ' ' << r.snapshot << "\n";
		}
		out.flush();
		printf("captured %zu steps into %s\n", steps.size(), kGoldenPath);
		return out ? 0 : 1;
	}

	std::vector<Record> fixture;
	if (!read_fixture(fixture)) {
		printf("FAIL: cannot read %s\n", kGoldenPath);
		return 1;
	}
	check(children_ok, "every board child process produced its steps");
	check(fixture.size() == steps.size(),
	      "the fixture covers every step under test (" + std::to_string(steps.size()) + " steps)");
	for (size_t i = 0; i < steps.size() && i < fixture.size(); ++i) {
		const Record& want = fixture[i];
		const Record& got = steps[i];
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

	printf("\n=== Results ===\n");
	printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
	printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
	return g_fail == 0 ? 0 : 1;
}
