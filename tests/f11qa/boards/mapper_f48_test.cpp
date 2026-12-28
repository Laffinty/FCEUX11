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
// mapper_f48_test.cpp -- mapper 188 (karaoke, F48) against the behavioural
// fingerprint captured from the legacy implementation before migration.
//
// The plan (docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md,
// P3) requires a family anchor that covers the board's real behaviour (the
// existing golden_mapper/mapper188.bin only captures the 16-byte StrategyA
// cart metadata).  This test drives the board through its public Init symbol
// and compares every step against tests/fixtures/golden_f48_fingerprint.txt.
//
// Capture mode (once, before the migration):
//   FCEUX11_MAPPER_F48_CAPTURE=1 mapper_f48_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the legacy code.  After the migration the same fixture
// stays valid because the driver only calls public symbols and the
// engine-facing hooks/readers.

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper_f48_probe.h"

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

constexpr const char* kGoldenPath = "fixtures/golden_f48_fingerprint.txt";

/// One fixed write/read/restore sequence per ROM_size scenario.  ROM_size is
/// the iNES loader value (16 KiB bank count); 0x08 -> 8 banks (128 KiB) and
/// 0x40 -> 64 banks (1 MiB) make 7 + (ROM_size >> 4) = 7 vs 11.
std::vector<Record> drive() {
    std::vector<Record> steps;
    const uint32_t saved_rom_size = ROM_size;
    struct Scenario {
        uint32_t rom_size;
        const char* prefix;
    };
    const Scenario scenarios[2] = {
        {0x08, "rom08_"},
        {0x40, "rom40_"},
    };

    for (int s = 0; s < 2; ++s) {
        mapper_f48_probe::Driver d;
        d.setup_bus(scenarios[s].rom_size);
        d.init_board();
        const std::string pre = scenarios[s].prefix;

        steps.push_back(Record{pre + "hooks", d.hook_flags()});
        d.power();

        auto snap = [&](const std::string& label, bool chunks = false) {
            steps.push_back(Record{pre + label, d.snapshot(chunks)});
        };
        auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };

        // Power: latche = 0 -> prg16($8000, 7 + (ROM_size >> 4)),
        // chr8(0), prg16($C000, 7), read/write windows installed.
        snap("power");
        snap("power_chunks", true);

        // ---- $8000-$FFFF write -> latche = V; Sync() -----------------------
        w(0x8000, 0x00);        // latche = 0 -> 7 + (ROM_size >> 4)
        snap("w00");
        w(0x8000, 0x10);        // latche & 0x10 -> bank 0
        snap("w10");
        w(0x8000, 0x13);        // latche & 0x10 -> bank 3
        snap("w13");
        snap("w13_chunks", true);
        w(0x8000, 0x17);        // latche & 0x10 -> bank 7
        snap("w17");
        w(0x8000, 0x1F);        // latche & 0x10 -> bank 7
        snap("w1f");
        w(0x8000, 0x18);        // latche & 0x10 -> bank 0
        snap("w18");
        w(0x8000, 0x01);        // no bit 4 -> bank (1 | 8) = 9
        snap("w01");
        w(0x8000, 0x07);        // no bit 4 -> bank (7 | 8) = 15
        snap("w07");
        w(0x8000, 0x08);        // bit 4 clear -> bank (0 | 8) = 8
        snap("w08");
        w(0x8000, 0x0F);        // no bit 4 -> bank (7 | 8) = 15
        snap("w0f");
        w(0x8000, 0x0A);        // no bit 4 -> bank (2 | 8) = 10
        snap("w0a");
        snap("w0a_chunks", true);
        w(0x8000, 0x02);        // no bit 4 -> bank (2 | 8) = 10
        snap("w02");
        w(0x8000, 0x04);        // no bit 4 -> bank (4 | 8) = 12
        snap("w04");
        // High bits in latche do not disturb the bit-4 / low-3 branch.
        w(0x8000, 0x25);        // bit 4 clear -> bank (5 | 8) = 13
        snap("w25");
        w(0x8000, 0x30);        // bit 4 set -> bank 0
        snap("w30");
        w(0x8000, 0xB7);        // bit 4 set -> bank 7
        snap("wb7");
        w(0x8000, 0xE8);        // bit 4 clear -> bank (0 | 8) = 8
        snap("we8");
        w(0x8000, 0xDF);        // bit 4 set -> bank 7
        snap("wdf");
        w(0x8000, 0x4A);        // bit 4 clear -> bank (2 | 8) = 10
        snap("w4a");
        w(0x8000, 0xC5);        // bit 4 clear -> bank (5 | 8) = 13
        snap("wc5");
        w(0x8000, 0x9F);        // bit 4 set -> bank 7
        snap("w9f");
        // The whole $8000-$FFFF window reaches M188Write.
        w(0xFFFF, 0x15);        // bit 4 set -> bank 5
        snap("wff15");
        snap("wff15_chunks", true);
        w(0xC123, 0x0A);        // bit 4 clear -> bank 10
        snap("wc123_0a");
        w(0x9ABC, 0x00);        // latche = 0 -> 7 + (ROM_size >> 4)
        snap("w9abc_00");

        // ---- GameStateRestore(0) -> Sync() ---------------------------------
        // bit-4-set branch: restore $8000 only; CHR and $C000 stay corrupted.
        w(0x8000, 0x13);        // bank 3
        fceu11::g_bus.setprg16(0x8000, 0x00);
        fceu11::g_bus.setchr8(1);
        fceu11::g_bus.setprg16(0xC000, 0x00);
        snap("restore_corrupt13");
        d.state_restore();
        snap("restore_after13");

        // bit-4-clear branch.
        w(0x8000, 0x0A);        // bank 10
        fceu11::g_bus.setprg16(0x8000, 0x00);
        snap("restore_corrupt0a");
        d.state_restore();
        snap("restore_after0a");

        // latche == 0 branch (ROM_size dependent).
        w(0x8000, 0x00);
        fceu11::g_bus.setprg16(0x8000, 0x00);
        snap("restore_corrupt00");
        d.state_restore();
        snap("restore_after00");
        snap("restore_after00_chunks", true);
    }

    ROM_size = saved_rom_size;
    return steps;
}

struct Fixture {
    std::string            name;
    std::vector<Record>    steps;
};

bool read_fixture(Fixture& out) {
    std::ifstream in(kGoldenPath);
    if (!in) return false;
    std::string line;
    bool have_steps = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        if (line.rfind("steps ", 0) == 0) {
            std::istringstream ss(line);
            std::string tag;
            ss >> tag >> out.name;
            have_steps = true;
            continue;
        }
        if (!have_steps) continue;
        std::istringstream ss(line);
        Record rec;
        ss >> rec.label >> rec.snapshot;
        if (!rec.label.empty()) out.steps.push_back(rec);
    }
    return !out.steps.empty();
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper 188 behavioural fingerprint (F48 anchor) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    const std::vector<Record> steps = drive();
    const char* capture_env = std::getenv("FCEUX11_MAPPER_F48_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            fceu11::Kill();
            return 1;
        }
        out << "# mapper 188 behavioural fingerprint v1 (F48 anchor)\n";
        out << "# captured from the legacy implementation before migration\n";
        out << "# two ROM_size scenarios (0x08 = 8 x 16 KiB banks, 0x40 = 64 x 16 KiB banks)\n";
        out << "# one line per step: <label> <snapshot>\n";
        out << "# p= 20 CPU pages $6000-$FFFF (2 KiB each) bank-fill byte\n";
        out << "# c= 8 PPU pages $0000-$1FFF (1 KiB each) two page-id bytes\n";
        out << "# m= 4 nametable pages (0/1/x) + PPUNTARAM\n";
        out << "# r= reads at $6000/$7FFF (ExtDev) and $8000/$C000 (CartBR)\n";
        out << "# h= hook flags; k= LATC savestate chunk; kn= LATC chunk count\n";
        out << "steps " << steps.size() << "\n";
        for (const Record& r : steps) {
            out << "  " << r.label << " " << r.snapshot << "\n";
        }
        out.flush();
        printf("captured %zu steps into %s\n", steps.size(), kGoldenPath);
        fceu11::Kill();
        return 0;
    }

    Fixture fixture;
    if (!read_fixture(fixture)) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        fceu11::Kill();
        return 1;
    }
    check(fixture.steps.size() == steps.size(),
          "the fixture covers every step under test");
    for (size_t i = 0; i < steps.size() && i < fixture.steps.size(); ++i) {
        const Record& want = fixture.steps[i];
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

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
