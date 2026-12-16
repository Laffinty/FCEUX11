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
// mapper_addrlatch_fingerprint_test.cpp — addrlatch P3: the B and C class
// against the legacy fingerprint.
//
// The B class (14 iNES boards) and the C class (4 UNIF-only boards) are
// registered for the first time in P3, so they had no golden to compare
// against.  The plan's Q5 allowed one temporary capture: the legacy
// implementation was run over a fixed sequence of latch writes and the
// resulting bus state recorded into
// tests/fixtures/golden_addrlatch_fingerprint.txt.
//
// This test replays the same sequence through the **Rust** path and requires
// the bus state to be identical, step by step.  The legacy capture tool was
// deleted at the end of P3 — running it again would measure the Rust path
// against itself, which the plan calls out as worthless.

#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "fceu.h"         // GetReadHandler
#include "cpu.h"          // cpu_instance() — set the data-bus latch for the read check
#include "mapper_addrlatch_probe.h"

namespace {

int g_pass = 0;
int g_fail = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
    }
}

/// One recorded step of the legacy run.
struct Record {
    std::string label;
    std::string snapshot;
};

struct BoardRecords {
    int         mapper = 0;
    uint32_t    code = 0;
    std::string name;
    std::vector<Record> steps;
};

bool read_fixture(std::vector<BoardRecords>& out) {
    std::ifstream in("fixtures/golden_addrlatch_fingerprint.txt");
    if (!in) return false;
    std::string line;
    BoardRecords current;
    bool have_board = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("board ", 0) == 0) {
            if (have_board) out.push_back(current);
            current = BoardRecords();
            std::istringstream ss(line);
            std::string tag;
            ss >> tag >> current.mapper >> current.code >> current.name;
            have_board = true;
            continue;
        }
        if (!have_board) continue;
        std::istringstream ss(line);
        Record rec;
        ss >> rec.label >> rec.snapshot;
        if (!rec.label.empty()) current.steps.push_back(rec);
    }
    if (have_board) out.push_back(current);
    return !out.empty();
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== addrlatch B/C class fingerprint (P3) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    std::vector<BoardRecords> fixture;
    if (!read_fixture(fixture)) {
        printf("FAIL: cannot read fixtures/golden_addrlatch_fingerprint.txt\n");
        fceu11::Kill();
        return 1;
    }

    const auto& boards = addrlatch_probe::boards();
    check(fixture.size() == boards.size(),
          "the fixture covers every board under test");

    for (size_t i = 0; i < boards.size() && i < fixture.size(); ++i) {
        const auto& board = boards[i];
        const auto& want = fixture[i];
        printf("[board %u %s]\n", board.rust_code, board.name);
        check(want.code == board.rust_code && want.mapper == board.mapper,
              "the fixture row is the board under test");

        addrlatch_probe::Driver driver(board);
        driver.setup_bus();
        driver.init_rust();
        driver.power();

        // The read handler's identity is process-independent (the open-bus
        // reader's *value* is the CPU's data-bus latch and is not), so the
        // board's reader is checked separately from the fingerprint.
        check(GetReadHandler(0x6000) == fceu11::addr_latch_read_handler(board.read_id),
              "the board installs the reader its profile names");

        // Mapper 212's reader behaviour: the mask is 0xE010 (not 0xE000) and
        // it forces bit 7 on a match. The open-bus value is the CPU's DB
        // latch, so pin it to a known value first.
        if (board.rust_code == 212) {
            fceu11::cpu_instance().native_layout().DB = 0x12;
            readfunc reader = GetReadHandler(0x6000);
            check(reader(0x6000) == (CartBROB(0x6000) | 0x80),
                  "mapper 212 forces bit 7 when (A & 0xE010) == 0x6000");
            check(reader(0x6010) == CartBROB(0x6010),
                  "mapper 212 does not force bit 7 for A=0x6010 (mask is 0xE010)");
        }

        std::vector<std::string> got;
        got.push_back(driver.snapshot().text);
        for (uint32_t addr : addrlatch_probe::write_addresses()) {
            driver.latch_write(addr);
            got.push_back(driver.snapshot().text);
        }
        driver.reset();
        got.push_back(driver.snapshot().text);

        check(got.size() == want.steps.size(),
              "the step count matches the legacy capture");
        for (size_t s = 0; s < got.size() && s < want.steps.size(); ++s) {
            if (got[s] == want.steps[s].snapshot) {
                check(true, want.steps[s].label.c_str());
            } else {
                printf("      legacy: %s\n      rust:   %s\n",
                       want.steps[s].snapshot.c_str(), got[s].c_str());
                check(false, want.steps[s].label.c_str());
            }
        }
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
