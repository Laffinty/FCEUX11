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
// mapper90_fingerprint_test.cpp -- mapper 90 against the behavioural
// fingerprint captured from the legacy implementation before migration.
//
// The plan (docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md,
// P2-1) requires a mapper 90 anchor that covers the board's real behaviour
// (the existing golden_mapper/mapper90.bin only captures the 16-byte
// StrategyA cart metadata).  This test drives the board through its public
// Init symbol and compares every step against
// tests/fixtures/golden_mapper90_fingerprint.txt.
//
// Capture mode (once, before the migration):
//   FCEUX11_MAPPER90_CAPTURE=1 mapper90_fingerprint_test
// It rewrites the fixture from the current implementation, so it must only
// ever be run against the legacy code.  After the migration the same fixture
// stays valid because the driver only calls the public Init symbol and the
// engine-facing hooks/readers.

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "core_api.h"   // fceu11::Initialize / Kill
#include "mapper90_probe.h"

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

constexpr const char* kGoldenPath = "fixtures/golden_mapper90_fingerprint.txt";

/// One fixed write sequence over every mapper 90 behaviour surface.
std::vector<Record> drive() {
    std::vector<Record> steps;
    mapper90_probe::Driver d;
    d.setup_bus();
    d.init_board();

    // Which engine hooks did Init install?  (CPU tick / hook2 / PPU /
    // state-restore).  This is recorded as its own step so a missing hook
    // is a fingerprint mismatch, not just a silently skipped caller.
    {
        std::string flags = "cpu=";
        flags += d.has_cpu_hook() ? '1' : '0';
        flags += ";hb2=";
        flags += d.has_hb2() ? '1' : '0';
        flags += ";ppu=";
        flags += d.has_ppu_hook() ? '1' : '0';
        flags += ";restore=";
        flags += d.has_state_restore() ? '1' : '0';
        steps.push_back(Record{"hooks", flags});
    }

    d.power();

    auto snap = [&](const std::string& label, bool chunks = false) {
        steps.push_back(Record{label, d.snapshot(chunks)});
    };
    auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };

    snap("power");

    // ---- Tek registers ($5000-$5FFF) --------------------------------------
    w(0x5800, 0x12);
    w(0x5801, 0x34);
    snap("tek_mul");
    w(0x5803, 0x77);
    snap("tek_regie");
    // Writes whose (A & 0x5C03) does not hit $5800/$5801/$5803 do nothing.
    w(0x5C03, 0x55);
    w(0x5C00, 0xAA);
    w(0x5802, 0x99);
    snap("tek_masked");

    // ---- PRG write window ($8000-$8FF0) -----------------------------------
    w(0x8000, 0x05);
    snap("prg_reg0");
    w(0x8001, 0x0A);
    w(0x8002, 0x15);
    w(0x8003, 0x2A);
    snap("prg_regs");
    w(0x8FF0, 0x11);        // A & 3 == 0 -> prgb[0]
    snap("prg_8ff0");
    w(0x8FF1, 0x22);        // past the window end (the default handler)
    snap("prg_8ff1");
    w(0x8FF0, 0x05);        // restore prgb[0]
    snap("prg_restore");

    // tekprom: tkcom[0] & 7 == 0..7, with the bit 7 gate both ways.
    for (int m = 0; m < 8; ++m) {
        w(0xD000, static_cast<uint8_t>(m));
        snap(std::string("prg_m") + std::to_string(m) + "_off");
        w(0xD000, static_cast<uint8_t>(0x80 | m));
        snap(std::string("prg_m") + std::to_string(m) + "_on");
    }
    // tekprom bankmode ((tkcom[3] & 6) << 5) with mode 2 and mode 0.
    w(0xD000, 0x82);
    snap("prg_m2_on_a");
    w(0xD003, 0x02);
    snap("prg_bm2");
    w(0xD003, 0x04);
    snap("prg_bm4");
    w(0xD003, 0x06);
    snap("prg_bm6");
    w(0xD000, 0x00);
    snap("prg_m0_bm6");
    w(0xD003, 0x00);
    snap("prg_bm0");

    // ---- Mode window boundaries ($D000-$D5FF) ------------------------------
    w(0xD000, 0x82);
    snap("mode_base");
    w(0xD600, 0xFF);        // outside the window
    snap("mode_d600_outside");
    w(0xD5FF, 0x20);        // inside: A & 3 == 3 -> tkcom[3]
    snap("mode_d5ff_inside");
    w(0xD003, 0x00);
    snap("mode_d003_zero");

    // ---- CHR registers ($9000-$9FFF low, $A000-$AFFF high) ----------------
    const uint8_t lowv[8] = {0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08};
    const uint8_t highv[8] = {0x00, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70};
    for (int i = 0; i < 8; ++i) w(0x9000 + i, lowv[i]);
    snap("chr_low_all");
    for (int i = 0; i < 8; ++i) w(0xA000 + i, highv[i]);
    snap("chr_high_all");
    w(0x9008, 0x11);        // A & 7 == 0 aliases chrlow[0]
    snap("chr_low_alias");
    w(0x9000, 0x01);
    snap("chr_low_restore");
    w(0xA00F, 0x88);        // A & 7 == 7 aliases chrhigh[7]
    snap("chr_high_alias");
    w(0xA007, 0x70);
    snap("chr_high_restore");

    // ---- NT writes ($B000-$BFFF): names[0..3] and mira() mirror -----------
    w(0xB000, 0x34); w(0xB004, 0x12);        // names[0] = 0x1234
    snap("nt_names0");
    w(0xB001, 0x78); w(0xB005, 0x56);        // names[1] = 0x5678
    w(0xB002, 0x9A); w(0xB006, 0xDE);        // names[2] = 0xDE9A
    w(0xB003, 0xBC); w(0xB007, 0xF0);        // names[3] = 0xF0BC
    snap("nt_names_all");
    w(0xB00C, 0x99);        // A & 4 -> high byte of names[0]
    snap("nt_alias_hi");
    w(0xB004, 0x12);
    snap("nt_alias_restore");

    // ---- Dummy write window ($E000-$FFFF) ----------------------------------
    w(0xE000, 0x55);
    w(0xFFFF, 0xAA);
    snap("dummy");

    // ---- tkcom[1] mirror select (board 90 mira() else branch) -------------
    for (int m = 0; m < 4; ++m) {
        w(0xD001, static_cast<uint8_t>(m));
        snap(std::string("mir_") + std::to_string(m));
    }
    w(0xD001, 0x83);        // bit 7 set but mirror is tkcom[1] & 3
    snap("mir_83");

    // ---- tekvrom: 4 CHR modes x 7 tkcom[3] bank/256K-switch values --------
    // (still before any PPU hook call: chr[0] == chr[1] == 0)
    const uint8_t chr_modes[4] = {0x00, 0x08, 0x10, 0x18};
    const uint8_t tk3[7] = {0x00, 0x01, 0x08, 0x10, 0x20, 0x23, 0x3F};
    for (int mi = 0; mi < 4; ++mi) {
        w(0xD000, static_cast<uint8_t>(0x82 | chr_modes[mi]));
        for (int k = 0; k < 7; ++k) {
            w(0xD003, tk3[k]);
            snap(std::string("chr_m") + std::to_string(mi) + "_t" + std::to_string(k));
        }
    }
    w(0xD003, 0x00);

    // ---- IRQ write cases 0..7 ($C000-$CFFF) --------------------------------
    w(0xC002, 0x00);
    snap("irq_disable0");
    w(0xC006, 0x5A);        // IRQXOR
    snap("irq_xor5a");
    w(0xC004, 0x0F);        // IRQPre = 0x0F ^ 0x5A
    snap("irq_pre_xor");
    w(0xC005, 0xF0);        // IRQCount = 0xF0 ^ 0x5A
    snap("irq_cnt_xor");
    w(0xC006, 0x00);
    snap("irq_xor0");
    w(0xC007, 0x03);        // IRQPreSize (stored, not used by ClockCounter)
    snap("irq_presize");
    w(0xC001, 0x40);        // IRQMode
    snap("irq_mode40");
    w(0xC000, 0x01);        // enable
    snap("irq_c000_en");
    w(0xC000, 0x00);        // disable + IRQEnd
    snap("irq_c000_dis");
    w(0xC003, 0x00);        // enable (V ignored)
    snap("irq_c003_en");
    w(0xC002, 0x00);        // disable + IRQEnd
    snap("irq_c002_dis");

    // ---- CPU tick path (IRQMode & 3 == 0) ----------------------------------
    // count up, 8-bit prescaler: the first tick wraps both counters -> IRQ.
    w(0xC006, 0x00); w(0xC001, 0x40); w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    snap("cpu_up_a0");
    d.cpu_hook(1);
    snap("cpu_up_a1");
    w(0xC002, 0x00); w(0xC003, 0x00);
    snap("cpu_up_a2");
    d.cpu_hook(1);
    snap("cpu_up_a3");

    // count up: one tick short of the wrap, then the wrap.
    w(0xC004, 0xFE); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.cpu_hook(1);
    snap("cpu_up_b1");
    d.cpu_hook(1);
    snap("cpu_up_b2");

    // count up, 3-bit prescaler: 7 ticks stay quiet, the 8th wraps -> IRQ.
    w(0xC001, 0x44); w(0xC004, 0xF8); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    for (int i = 0; i < 7; ++i) d.cpu_hook(1);
    snap("cpu_up3_a7");
    d.cpu_hook(1);
    snap("cpu_up3_a8");

    // count up: the main counter does not wrap to 0 -> no IRQ.
    w(0xC001, 0x40); w(0xC004, 0xFF); w(0xC005, 0xFE);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.cpu_hook(1);
    snap("cpu_up_nocnt");

    // count down, 8-bit prescaler.
    w(0xC001, 0x80); w(0xC004, 0x00); w(0xC005, 0x00);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.cpu_hook(1);
    snap("cpu_down8");

    // count down, 3-bit prescaler.
    w(0xC001, 0x84); w(0xC004, 0x08); w(0xC005, 0x00);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.cpu_hook(1);
    snap("cpu_down3");

    // CPU hook is inert when IRQMode & 3 != 0.
    w(0xC001, 0x41); w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.cpu_hook(1);
    snap("cpu_mode1_noop");

    // ---- second scanline hook slot (IRQMode & 3 == 1) ----------------------
    w(0xC001, 0x41); w(0xC004, 0xF8); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.hb2();                 // 8 ClockCounter calls -> wrap -> IRQ
    snap("sl_irq");
    w(0xC001, 0x40); w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.hb2();                 // mode 0: SLWrap does nothing
    snap("sl_mode0_noop");

    // ---- full-address PPU hook (IRQMode & 3 == 2) --------------------------
    // First PPU call: lastread starts at 0, A=0x2000 differs -> 2 clocks.
    w(0xC001, 0x42); w(0xC004, 0xFE); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.ppu(0x2000);
    snap("ppu_irq_a");
    // Same address: no clock (even with a trigger-ready prescaler/counter).
    w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.ppu(0x2000);
    snap("ppu_same_addr");
    // Different address: 2 clocks, first clock wraps -> IRQ.
    d.ppu(0x2001);
    snap("ppu_irq_b");
    // Walk lastread back to 0 with IRQa cleared, then repeat A=0 (no clock).
    w(0xC004, 0x10); w(0xC005, 0x10); w(0xC002, 0x00);
    d.ppu(0x0000);
    snap("ppu_to_zero");
    w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.ppu(0x0000);
    snap("ppu_zero_same");
    // Non-mode-2 PPU call must not clock and must not update lastread.
    w(0xC001, 0x40); w(0xC004, 0xFF); w(0xC005, 0xFF);
    w(0xC002, 0x00); w(0xC003, 0x00);
    d.ppu(0x2002);
    snap("ppu_mode0_noop");
    w(0xC001, 0x42);
    d.ppu(0x0000);           // lastread is still 0 -> no clock -> no IRQ
    snap("ppu_mode2_lastread0");

    // ---- 4K CHR mode AFTER the PPU hook set chr[1] = 4 ---------------------
    w(0xD000, 0x88); w(0xD003, 0x00);
    snap("chr4k_post_00");
    w(0xD003, 0x01);
    snap("chr4k_post_01");
    w(0xD003, 0x00);

    // ---- state restore hook (M90Restore = tekprom + tekvrom + mira) --------
    w(0xD000, 0x82); w(0xD003, 0x02); w(0xD001, 0x02);
    snap("restore_before");
    fceu11::g_bus.setprg32(0x8000, 0x00);
    fceu11::g_bus.setchr8(0x00);
    fceu11::g_bus.setmirror(0);
    snap("restore_corrupt");
    d.state_restore();
    snap("restore_after");

    // ---- savestate chunk order / lengths / payloads (before reset) ---------
    snap("state_before_reset", true);

    // ---- Reset (togglie): tekker advances, tkcom/prgb reset, no mira -------
    for (int i = 1; i <= 4; ++i) {
        d.reset();
        snap(std::string("reset") + std::to_string(i));
    }
    // Reveal the reset prgb=0xFF through a mode write that uses prgb.
    w(0xD000, 0x82);
    snap("post_reset_prg_reveal");
    // And the chunk contents after Reset (IRQ regs, names, chr, mul stay).
    snap("state_after_reset", true);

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
    printf("=== mapper 90 behavioural fingerprint (P2-1 anchor) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    const std::vector<Record> steps = drive();
    const char* capture_env = std::getenv("FCEUX11_MAPPER90_CAPTURE");
    const bool capture = capture_env && capture_env[0] && capture_env[0] != '0';

    if (capture) {
        std::ofstream out(kGoldenPath, std::ios::trunc);
        if (!out) {
            printf("FAIL: cannot write %s\n", kGoldenPath);
            fceu11::Kill();
            return 1;
        }
        out << "# mapper 90 behavioural fingerprint v1 (P2-1 anchor)\n";
        out << "# captured from the legacy implementation before migration\n";
        out << "# one line per step: <label> <snapshot>\n";
        out << "# p= 20 CPU pages $6000-$FFFF (2 KiB each) bank-fill byte\n";
        out << "# c= 8 PPU pages $0000-$1FFF (1 KiB each) two page-id bytes\n";
        out << "# m= 4 nametable pages (0/1/x) + PPUNTARAM; i= FCEU_IQEXT level\n";
        out << "# r= reads at 5800/5801/5802/5803/8000/6000; k= 18 savestate chunks\n";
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
