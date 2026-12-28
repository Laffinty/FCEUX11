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
// mapper_f47_test.cpp -- mapper 168 (F47, P3 batch 1) against the behavioural
// fingerprint captured from the legacy implementation before migration.
//
// The plan requires a mapper 168 anchor that covers the board's real
// behaviour (the existing golden_mapper/mapper168.bin only captures the
// 16-byte StrategyA cart metadata).  This test drives the board through its
// public Init symbol and compares every step against
// tests/fixtures/golden_f47_fingerprint.txt.
//
// Capture mode (once, before the migration):
//   FCEUX11_MAPPER_F47_CAPTURE=1 mapper_f47_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the legacy code.  After the migration the same fixture
// stays valid because the driver only calls the public Init symbol and the
// engine-facing hooks / bus tables / savestate.

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "types.h"
#include "emufile.h"
#include "state.h"       // FCEUSS_SaveMS
#include "fceu.h"        // GetReadHandler / GetWriteHandler / CartBR
#include "core_api.h"    // fceu11::Initialize / LoadGame / CloseGame / Kill
#include "cart_class.h"  // fceu11::g_cart, Mapper
#include "cart.h"        // CartBR
#include "mapper_f47_probe.h"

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

constexpr const char* kGoldenPath = "fixtures/golden_f47_fingerprint.txt";

/// One fixed sequence over every mapper 168 behaviour surface.
std::vector<Record> drive() {
    std::vector<Record> steps;
    mapper_f47_probe::Driver d;
    d.setup_bus();
    d.init_board();

    steps.push_back(Record{"hooks", d.hooks_flags()});

    auto snap = [&](const std::string& label) {
        steps.push_back(Record{label, d.snapshot(true)});
    };
    auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };

    // Before Power: Init has already run SetupCartCHRMapping(0x10, ...);
    // no write/read handler is installed yet.
    snap("init");

    d.power();
    snap("power");

    // ---- $B000 register: reg & 0x0f -> CHR high 4K bank, reg >> 6 -> PRG
    // low 16K bank (the high 16K bank is always ~0).
    const uint8_t kRegs[] = {0x01, 0x0F, 0x3F, 0xFF, 0x00, 0x40, 0x82, 0xC7, 0x51};
    for (uint8_t v : kRegs) {
        char label[32];
        std::snprintf(label, sizeof(label), "w_b000_%02x", static_cast<unsigned>(v));
        w(0xB000, v);
        snap(label);
    }

    // ---- Dummy windows ($4020-$7FFF, $F000, $F080) and addresses outside
    // every installed write window (default handler: no effect).
    w(0x4020, 0xEE); snap("dummy_4020");
    w(0x7FFF, 0xDD); snap("dummy_7fff");
    w(0xF000, 0xCC); snap("dummy_f000");
    w(0xF080, 0xBB); snap("dummy_f080");
    w(0xB001, 0xAA); snap("outside_b001");
    w(0xAFFF, 0x99); snap("outside_afff");
    w(0xF081, 0x88); snap("outside_f081");
    w(0xF001, 0x77); snap("outside_f001");
    w(0xFFFF, 0x66); snap("outside_ffff");
    w(0x401F, 0x55); snap("outside_401f");
    w(0x8000, 0x44); snap("outside_8000");

    // ---- CRAM is the live CHR buffer behind chip 0x10: write through the
    // mapped PPU page pointers and read the same bytes back through another
    // page / the CRAM savestate chunk.
    // reg = 0x51: page 0 maps CRAM+0x0000, page 4 maps CRAM+0x1000.
    if (uint8_t* p0 = d.chr_page_start(0)) {
        for (int i = 0; i < 16; ++i) p0[i] = static_cast<uint8_t>(0xA0 + i);
    }
    snap("cram_page0_write");

    // reg = 0x0F: page 4 maps CRAM+0xF000, page 7's last byte CRAM+0xFFFF.
    w(0xB000, 0x0F);
    snap("w_b000_0f_again");
    if (uint8_t* p4 = d.chr_page_start(4)) p4[0] = 0x77;
    if (uint8_t* p7 = d.chr_page_start(7)) p7[0x3FF] = 0x5A;
    snap("cram_high_write");

    // reg = 0x00: page 4 aliases page 0 (CRAM+0x0000).
    w(0xB000, 0x00);
    snap("w_b000_00_again");
    if (uint8_t* p4 = d.chr_page_start(4)) p4[5] = 0xAB;
    snap("cram_alias_page4");
    if (uint8_t* p0 = d.chr_page_start(0)) p0[5] = 0xCD;
    snap("cram_alias_page0");

    // ---- StateRestore hook (StateRestore = Sync) restores the mapping from
    // the live reg cell after the engine tables are corrupted.
    w(0xB000, 0x82);
    snap("restore_before");
    fceu11::g_bus.setprg16(0x8000, 0);
    ::setchr4r(0x10, 0x1000, 0);
    snap("restore_corrupt");
    d.state_restore();
    snap("restore_after");
    w(0xB000, 0x00);
    snap("post_restore_write_00");

    return steps;
}

struct Fixture {
    std::string         name;
    std::vector<Record> steps;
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
    printf("=== mapper 168 (F47) behavioural fingerprint (P3 batch 1 anchor) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    const std::vector<Record> steps = drive();
    const char* capture_env = std::getenv("FCEUX11_MAPPER_F47_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            fceu11::Kill();
            return 1;
        }
        out << "# mapper 168 (F47) behavioural fingerprint v1 (P3 batch 1 anchor)\n";
        out << "# captured from the legacy implementation before migration\n";
        out << "# one line per step: <label> <snapshot>\n";
        out << "# p= 16 CPU pages $8000-$FFFF (2 KiB each) bank-fill byte\n";
        out << "# c= 8 PPU pages $0000-$1FFF (CRAM/user CHR offset)\n";
        out << "# x= CHR chip 0x10 size:ram:mask4:has_ptr; m= 4 NT pages + PPUNTARAM\n";
        out << "# h= write-handler identity d/u/w; hr= read-handler identity\n";
        out << "# v= 6 bytes through mapped CHR pages; k= REGS(1) then CRAM(65536)\n";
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

    // Lifecycle smoke: the full loader path (LoadGame -> Power -> CloseGame)
    // twice in a row must not crash or double free the board's CHR RAM.
    {
        bool round_ok[2] = {false, false};
        for (int round = 0; round < 2; ++round) {
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper168.nes", 1, true);
            if (gi && gi->mappernum == 168) {
                writefunc wb = GetWriteHandler(0xB000);
                readfunc rb = GetReadHandler(0x8000);
                if (wb && rb) {
                    wb(0xB000, 0x82);
                    round_ok[round] = true;
                }
            }
            fceu11::CloseGame();
        }
        check(round_ok[0] && round_ok[1],
              "the full loader path loads and closes mapper 168 twice");
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
