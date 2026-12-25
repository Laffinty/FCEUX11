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
// mapper_extmmc3_fingerprint_test.cpp — the external MMC3-derived boards
// against the fingerprint captured from the legacy implementation.
//
// The 22 board files of the external MMC3 family that had **no**
// `golden_mapper/*.bin` had no behavioural anchor at all: the plan's
// §三 2 ("锚优先") forbids migrating a board without one.  This test is the
// anchor.
//
// The capture was taken from the **legacy** implementation (plan P0) with the
// same driver the addrlatch family uses (tests/f11qa/boards/
// mapper_addrlatch_probe.h): the board's public `*_Init` symbol, its
// `Power`, a fixed write sequence, and its `Reset`.  The fixture is
// tests/fixtures/golden_extmmc3_fingerprint.txt.
//
// Because the driver calls the board's **Init symbol** — which the migration
// keeps — the same fixture stays valid after the board moves to Rust: the
// test then compares the Rust-backed board against the legacy capture.
//
// Capture mode (once, before the family is migrated):
//   FCEUX11_EXTMMC3_CAPTURE=1 mapper_extmmc3_fingerprint_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the **legacy** code.

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_extmmc3_probe.h"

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

/// One recorded step.
struct Record {
    std::string label;
    std::string snapshot;
};

/// One board's recorded steps.
struct BoardRecords {
    std::string            name;
    std::string            mapper;   // the iNES number, or "-" for a UNIF-only board
    std::string            unif;     // the UNIF board name, or "-"
    std::vector<Record>    steps;
};

constexpr const char* kGoldenPath = "fixtures/golden_extmmc3_fingerprint.txt";

bool read_fixture(std::vector<BoardRecords>& out) {
    std::ifstream in(kGoldenPath);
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
            ss >> tag >> current.mapper >> current.unif;
            // The name is the LAST field, so it may contain spaces.
            std::getline(ss, current.name);
            const size_t first = current.name.find_first_not_of(" \t");
            current.name = (first == std::string::npos) ? "" : current.name.substr(first);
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

/// Drive one board and record every step.
std::vector<Record> drive(const extmmc3_probe::BoardCase& board) {
    std::vector<Record> steps;
    extmmc3_probe::Driver driver(board);
    driver.setup_bus();
    driver.init_board();
    driver.power();
    steps.push_back(Record{"power", driver.snapshot().text});

    for (const extmmc3_probe::Write& w : extmmc3_probe::base_writes()) {
        driver.cpu_write(w.addr, w.value);
        char label[16];
        std::snprintf(label, sizeof(label), "write%04x", w.addr);
        steps.push_back(Record{label, driver.snapshot().text});
    }
    for (const extmmc3_probe::Write& w : extmmc3_probe::extra_writes(board)) {
        driver.cpu_write(w.addr, w.value);
        char label[16];
        std::snprintf(label, sizeof(label), "write%04x", w.addr);
        steps.push_back(Record{label, driver.snapshot().text});
    }
    driver.reset();
    // The board's own read path, when it has one the mapping snapshot
    // cannot see (603-5052's protection register, 158B's protection
    // window, SHERO's DIPSW byte).  Read through the installed read
    // handler, exactly as the CPU would -- AFTER the reset, because
    // SHERO's Reset toggles the byte it answers with.
    const uint32_t probe_addr = extmmc3_probe::read_probe_addr(board);
    if (probe_addr != 0) {
        readfunc reader = GetReadHandler(static_cast<int32_t>(probe_addr));
        const uint8_t value = reader ? reader(probe_addr) : 0;
        char label[16];
        std::snprintf(label, sizeof(label), "read%04x", probe_addr);
        steps.push_back(Record{label, extmmc3_probe::hex_byte(value)});
    }
    steps.push_back(Record{"reset", driver.snapshot().text});
    // External plan P3c-2 (anchor-first, captured from the legacy code):
    // post-reset steps for t-227-1 / fk23c that the fixed sequence cannot
    // reach.
    auto add_write = [&](uint32_t addr, uint8_t value, const char* label) {
        driver.cpu_write(addr, value);
        steps.push_back(Record{label, driver.snapshot().text});
    };
    if (std::strcmp(board.name, "T-227-1") == 0) {
        // Reset advances reset_flag (0x07 -> 0x08).  Re-latch EXPREGS[0]
        // bit 6 and read $8000: the handler substitutes the flag into the
        // low nibble, so CartBR sees $8008 (byte 0x48 under the fine fill).
        add_write(0x6040, 0x01, "p6040b");
        readfunc reader = GetReadHandler(0x8000);
        const uint8_t value = reader ? reader(0x8000) : 0;
        steps.push_back(Record{"p8000b", extmmc3_probe::hex_byte(value)});
    }
    if (board.unif && (std::strcmp(board.unif, "FK23C") == 0 ||
                       std::strcmp(board.unif, "FK23CA") == 0)) {
        // After Reset dipswitch == 1, so the low-write gate is address bit 5.
        add_write(0x5020, 0x01, "p5020a");  // E0=1 (latch passes)
        add_write(0x5022, 0x10, "p5022a");  // E2=0x10
        add_write(0x5023, 0x02, "p5023a");  // E3=2 (extra banking; FK23CA clears E0&7)
        add_write(0x8000, 0x46, "p8000a");  // command write through the high handler
        add_write(0x5020, 0x40, "p5020b");  // E0=0x40 (CHR8 mode)
        add_write(0x8000, 0x03, "p8000b");  // unromchr=3, CHR8=E2|3
        add_write(0x8000, 0x02, "p8000c");  // unromchr=2, CHR8=E2|2
        add_write(0x5020, 0x50, "p5020c");  // E0=0x50: high write no longer fixes CHR
        add_write(0x8000, 0x01, "p8000d");  // unromchr=0 without FixMMC3CHR
        add_write(0x5020, 0x00, "p5020d");  // E0=0
        add_write(0x8008, 0x48, "p8008a");  // cmd=0x48 (bit 3 set)
        add_write(0x8001, 0x07, "p8001a");  // E4=7; FixPRG + FixCHR (E3&2)
    }
    // External plan P3d-1 (anchor-first): BMW8544's read handler latches a
    // low-bus byte into EXPREGS[1] (E0 & 0xE0 == 0xC0, bus $6a) or
    // EXPREGS[2] (otherwise, bus $ff) and re-runs FixMMC3CHR(cmd & 0x7F).
    if (std::strcmp(board.name, "DRAGONFIGHTER") == 0) {
        add_write(0x6000, 0xC0, "p6000c");  // E0=0xC0 selects the $6a branch
        readfunc reader = GetReadHandler(0x6000);
        if (reader) (void)reader(0x6000);
        steps.push_back(Record{"p6000r", driver.snapshot().text});
        add_write(0x6001, 0x11, "p6001a");  // odd address: ignored
    }
    // External plan P3d-1 (anchor-first): et-4320's multicart register only
    // accepts writes while $A001 bits 7:6 == 10 and EXPREGS[0] & 7 == 0.
    if (std::strcmp(board.name, "81-01-31-C") == 0) {
        add_write(0xA001, 0x80, "pA001");
        add_write(0x6021, 0x00, "p6021");   // E0=0x21: S=1, BBB=1
        driver.reset();                     // Reset clears E0, keeps $A001
        steps.push_back(Record{"pResetB", driver.snapshot().text});
        add_write(0x6030, 0x00, "p6030");   // E0=0x30: R=1 (CHR-RAM mode)
    }
    // External plan P3d-2: bs4xxxr's $6800-$6FFF latch (E3 bit 7 clear)
    // and the E3 bit 4 special modes; E0=0x02 distinguishes offset 1 from 6.
    if (std::strncmp(board.name, "BS-400", 6) == 0 ||
        std::strcmp(board.name, "BS-4040R") == 0) {
        add_write(0x6840, 0x02, "p6840a"); // E0=2
        add_write(0x6841, 0x11, "p6841a"); // E1=0x11
        add_write(0x6842, 0x2A, "p6842a"); // E2=0x2A
        add_write(0x6843, 0x10, "p6843a"); // E3=0x10: special PRG/CHR modes
    }
    return steps;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== external MMC3 family fingerprint (P0 capture / verify) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    const std::vector<extmmc3_probe::BoardCase>& boards = extmmc3_probe::boards();
    const char* capture_env = std::getenv("FCEUX11_EXTMMC3_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            fceu11::Kill();
            return 1;
        }
        out << "# external MMC3 family behavioural fingerprint v1\n";
        out << "# captured from the legacy implementation (external MMC3 plan P0)\n";
        out << "# one line per step: <label> <bus state>\n";
        out << "# the bus state is 16 CPU pages (2 KiB each) + 8 CHR pages\n";
        out << "# (1 KiB each) as the CONTENT they map to, plus the CHR-RAM\n";
        out << "# flag mask of every chip\n";
        for (const extmmc3_probe::BoardCase& board : boards) {
            const std::vector<Record> steps = drive(board);
            out << "board " << board.mapper << " "
                << (board.unif ? board.unif : "-") << " "
                << board.name << "\n";
            for (const Record& r : steps) {
                out << "  " << r.label << " " << r.snapshot << "\n";
            }
        }
        out.flush();
        printf("captured %zu boards into %s\n", boards.size(), kGoldenPath);
        fceu11::Kill();
        return 0;
    }

    std::vector<BoardRecords> fixture;
    if (!read_fixture(fixture)) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        fceu11::Kill();
        return 1;
    }
    check(fixture.size() == boards.size(),
          "the fixture covers every board under test");

    for (size_t i = 0; i < boards.size() && i < fixture.size(); ++i) {
        const extmmc3_probe::BoardCase& board = boards[i];
        const BoardRecords& want = fixture[i];
        printf("[board %s (%s / %s)]\n", board.name,
               board.mapper, board.unif ? board.unif : "-");
        check(want.name == board.name, "the fixture row is the board under test");

        const std::vector<Record> got = drive(board);
        check(got.size() == want.steps.size(), "the step count matches the capture");
        for (size_t s = 0; s < got.size() && s < want.steps.size(); ++s) {
            if (got[s].snapshot == want.steps[s].snapshot) {
                check(true, want.steps[s].label);
            } else {
                printf("      captured: %s\n      live:     %s\n",
                       want.steps[s].snapshot.c_str(), got[s].snapshot.c_str());
                check(false, want.steps[s].label);
            }
        }
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
