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
// unif_load_test.cpp — UNIF 装载器专项 P1: the first `.unf` fixture in the repo.
//
// Plan: docs/plans/FCEUX11-UNIF装载器专项-构建计划-2026-12-12.md (§三 P1)
//
// Until this file there was **no UNIF fixture and no UNIF test at all**, so the
// whole load path had no anchor: the chunk parser silently dropped every
// standard `PRG0`/`CHR0` (R21) and nobody noticed for as long as the format has
// been in the tree.
//
// The container is synthesised here rather than shipped as a binary fixture:
// it stays readable, reproducible, and easy to mutate.
//
// What this asserts today (P1+P2): a standard container with an NROM board
// name loads, and its `PRG0` chunk really reaches the CPU window. The CHR and
// the non-NROM cases join in P3, together with the fixes they depend on
// (N2: CHR-RAM currently lands on chip 0 and clobbers `CHR0`; R22: the loader
// builds a mapper-0 cart and overwrites the board's own Power).

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "driver.h"
#include "cart.h"
#include "cart_class.h"
#include "bus.h"     // fceu11::g_bus, ARead
#include "ines.h"    // VPageR
#include "boards/registry.h"   // find_mapper / sentinel check
#include "mapper_addrlatch_rust.h"   // addr_latch_read_handler (debug identity)

#include "golden_common.h"

using namespace fceu11_golden;

namespace {

Gate g_gate;

// Every engine error line, so a silent "power without a context" cannot pass.
std::vector<std::string> g_engine_errors;

void sink_error(const char* s) {
    g_engine_errors.emplace_back(s ? s : "");
    printf("      [engine error] %s\n", s ? s : "");
}

void sink_message(const char* s) {
    printf("      [engine msg] %s\n", s ? s : "");
}

// A 16 KiB PRG bank: NOP-filled, a three-byte `JMP $8000` at the start, and
// the reset/NMI/IRQ vectors at the end pointing back at $8000.
std::vector<uint8_t> make_prg() {
    std::vector<uint8_t> prg(16384, 0xEA);
    prg[0] = 0x4C;   // JMP
    prg[1] = 0x00;
    prg[2] = 0x80;   // $8000
    const size_t vec = prg.size() - 6;
    prg[vec + 0] = 0x00; prg[vec + 1] = 0x80;   // NMI
    prg[vec + 2] = 0x00; prg[vec + 3] = 0x80;   // RESET
    prg[vec + 4] = 0x00; prg[vec + 5] = 0x80;   // IRQ
    return prg;
}

void append_chunk(std::vector<uint8_t>& out, const char* id, const uint8_t* data,
                  uint32_t len) {
    out.insert(out.end(), id, id + 4);
    const uint8_t le[4] = {
        static_cast<uint8_t>(len & 0xFF),
        static_cast<uint8_t>((len >> 8) & 0xFF),
        static_cast<uint8_t>((len >> 16) & 0xFF),
        static_cast<uint8_t>((len >> 24) & 0xFF),
    };
    out.insert(out.end(), le, le + 4);
    out.insert(out.end(), data, data + len);
}

// A standard UNIF container: header + MAPR + MIRR + PRG0 + CHR0.
std::vector<uint8_t> make_unif(const char* board, const std::vector<uint8_t>& prg,
                               const std::vector<uint8_t>& chr) {
    std::vector<uint8_t> out;
    out.insert(out.end(), {'U', 'N', 'I', 'F'});
    const uint8_t version[4] = {7, 0, 0, 0};
    out.insert(out.end(), version, version + 4);
    out.resize(0x20, 0);

    if (board) {
        const std::string name = std::string(board) + '\0';
        append_chunk(out, "MAPR", reinterpret_cast<const uint8_t*>(name.data()),
                     static_cast<uint32_t>(name.size()));
    }
    const uint8_t mirror = 0;   // horizontal
    append_chunk(out, "MIRR", &mirror, 1);
    append_chunk(out, "PRG0", prg.data(), static_cast<uint32_t>(prg.size()));
    append_chunk(out, "CHR0", chr.data(), static_cast<uint32_t>(chr.size()));
    return out;
}

// A 64 KiB PRG whose four 16 KiB banks are distinguishable, with a small
// position-independent program in EVERY bank: it writes one distinctive value
// to the board's write window, then spins on a taken branch.
//
// The program must survive a re-mapping mid-run, and its vectors must point at
// $8000 (offset 0 of whatever bank is mapped there), so every bank carries
// both.
std::vector<uint8_t> make_banked_prg(uint16_t write_addr, uint8_t value) {
    std::vector<uint8_t> prg(4 * 16384);
    const uint8_t lo = static_cast<uint8_t>(write_addr & 0xFF);
    const uint8_t hi = static_cast<uint8_t>(write_addr >> 8);
    const std::vector<uint8_t> prog = {
        0xA9, value,        // LDA #value
        0x8D, lo, hi,       // STA write_addr
        0xA9, 0x00,         // LDA #$00
        0xF0, 0xFE,         // BEQ *-0  (position independent spin)
    };
    for (int b = 0; b < 4; ++b) {
        uint8_t* bank = prg.data() + b * 16384;
        std::memset(bank, static_cast<int>(0x10 + b), 16384);
        std::memcpy(bank, prog.data(), prog.size());
        bank[0x3FFA] = 0x00; bank[0x3FFB] = 0x80;  // NMI   -> $8000
        bank[0x3FFC] = 0x00; bank[0x3FFD] = 0x80;  // RESET -> $8000
        bank[0x3FFE] = 0x00; bank[0x3FFF] = 0x80;  // IRQ   -> $8000
    }
    return prg;
}

// A 64 KiB PRG whose four 16 KiB banks are distinguishable, so a latch write
// can be observed switching banks.
std::vector<uint8_t> make_banked_prg() {
    std::vector<uint8_t> prg(4 * 16384);
    for (int b = 0; b < 4; ++b) {
        std::memset(prg.data() + b * 16384, static_cast<int>(0x10 + b), 16384);
    }
    // A program in the last bank ($C000, fixed on UNROM) that writes 1 to
    // $8000 and then spins.
    const size_t base = 3 * 16384;
    prg[base + 0] = 0xA9;   // LDA #$01
    prg[base + 1] = 0x01;
    prg[base + 2] = 0x8D;   // STA $8000
    prg[base + 3] = 0x00;
    prg[base + 4] = 0x80;
    prg[base + 5] = 0x4C;   // JMP $C005
    prg[base + 6] = 0x05;
    prg[base + 7] = 0xC0;
    const size_t vec = prg.size() - 6;
    prg[vec + 0] = 0x00; prg[vec + 1] = 0xC0;   // NMI
    prg[vec + 2] = 0x00; prg[vec + 3] = 0xC0;   // RESET
    prg[vec + 4] = 0x00; prg[vec + 5] = 0xC0;   // IRQ
    return prg;
}

bool write_file(const std::filesystem::path& path, const std::vector<uint8_t>& bytes) {
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(bytes.data()),
            static_cast<std::streamsize>(bytes.size()));
    return static_cast<bool>(f);
}

void check(bool ok, const char* what) {
    if (ok) {
        ++g_gate.pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_gate.fail;
        printf("      FAIL: %s\n", what);
    }
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== UNIF load path (UNIF 装载器专项 P1) ===\n\n");

    const std::filesystem::path dir =
        std::filesystem::temp_directory_path() / "f11qa_unif_load";
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir, ec);
    if (ec) {
        printf("FAIL: cannot create the fixture directory\n");
        return 1;
    }

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    headless_setup(false);
    {
        // Our own sinks: the engine errors are part of the assertion surface.
        fceu11::DriverCallbacks cb = fceu11::g_driver();
        cb.print_error = sink_error;
        cb.message = sink_message;
        fceu11::register_driver(cb);
    }

    const std::vector<uint8_t> prg = make_prg();
    const std::vector<uint8_t> chr(8192, 0x5A);
    const std::filesystem::path path = dir / "std_nrom.unf";
    if (!write_file(path, make_unif("NROM", prg, chr))) {
        printf("FAIL: cannot write the fixture\n");
        return 1;
    }

    printf("[standard container, board NROM]\n");
    g_engine_errors.clear();
    FCEUGI* gi = fceu11::LoadGame(path.string().c_str(), 1, true);
    check(gi != nullptr, "a standard UNIF container loads");

    if (gi) {
        // R21: `PRG0` used to be dropped, so the window read back as
        // whatever the engine's empty mapping pointed at.
        check(ARead[0x8000](0x8000) == 0x4C, "PRG0 reaches $8000 (byte 0)");
        check(ARead[0x8001](0x8001) == 0x00, "PRG0 reaches $8000 (byte 1)");
        check(ARead[0x8002](0x8002) == 0x80, "PRG0 reaches $8000 (byte 2)");
        check(ARead[0xA000](0xA000) == 0xEA,
              "the middle of the bank is the NOP fill");

        // N2: CHR-RAM used to be allocated at chip 0 unconditionally, which
        // overwrote the `CHR0` chunk. The CHR chip must carry our data.
        const uint8_t* chr0 = fceu11::g_bus.chr_ptr()[0];
        check(chr0 != nullptr, "CHR0 is mapped");
        check(chr0 && chr0[0] == 0x5A, "CHR0 carries the fixture's data (not CHR-RAM)");

        bool saw_power_error = false;
        for (const std::string& e : g_engine_errors) {
            if (e.find("power without a context") != std::string::npos) {
                saw_power_error = true;
            }
        }
        check(!saw_power_error, "no 'power without a context' at power-on");
        fceu11::CloseGame();
    }

    // ---- R22: a non-NROM board must get ITS cart, not a mapper-0 one --------
    printf("[board UNROM — the board's own Power must run]\n");
    const std::filesystem::path unrom_path = dir / "std_unrom.unf";
    if (!write_file(unrom_path, make_unif("UNROM", make_banked_prg(), chr))) {
        printf("FAIL: cannot write the UNROM fixture\n");
        return 1;
    }
    g_engine_errors.clear();
    gi = fceu11::LoadGame(unrom_path.string().c_str(), 1, true);
    check(gi != nullptr, "a UNROM container loads");
    if (gi) {
        bool saw_power_error = false;
        for (const std::string& e : g_engine_errors) {
            if (e.find("power without a context") != std::string::npos) {
                saw_power_error = true;
            }
        }
        check(!saw_power_error, "the board's own Power ran (no mapper-0 context)");

        // The registry cart must be the latch one: its mapper-state body is
        // 17 bytes, where the mapper-0 cart the old code always built has 16.
        const size_t state_len =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state().size() : 0;
        check(state_len == 17, "the cart is the latch family's (17-byte state body)");

        // And the latch write window must be installed: a write to $8000
        // switches the PRG window to another bank.
        const uint8_t before = ARead[0x8000](0x8000);
        check(before == 0x10, "power maps PRG bank 0 at $8000");
        BWrite[0x8000](0x8000, 0x01);
        check(ARead[0x8000](0x8000) == 0x11,
              "a write to $8000 switches the latch window to bank 1");
        fceu11::CloseGame();
    }

    // ---- N1: a MAPR-less container after a previous load must not touch
    // freed memory (`sboardname` used to keep pointing into a freed name).
    printf("[no MAPR chunk, loaded after another UNIF load]\n");
    const std::filesystem::path nomapr_path = dir / "no_mapr.unf";
    if (!write_file(nomapr_path, make_unif(nullptr, prg, chr))) {
        printf("FAIL: cannot write the MAPR-less fixture\n");
        return 1;
    }
    g_engine_errors.clear();
    gi = fceu11::LoadGame(nomapr_path.string().c_str(), 1, true);
    // Whether it loads or is rejected is a policy question (N4, registered and
    // not changed here); what must not happen is a crash or a read of freed
    // memory, and no board init may be invented for it.
    printf("      (MAPR-less load result: %s)\n", gi ? "loaded" : "rejected");
    if (gi) {
        const size_t state_len =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state().size() : 0;
        check(state_len == 0,
              "no board init ran, so no mapper-0 cart was invented");
        fceu11::CloseGame();
    } else {
        ++g_gate.pass;
        printf("      ok: the MAPR-less container was rejected without touching freed memory\n");
    }

    // ---- C class: the two UNIF-only boards (P3) ----------------------------
    //
    // A65AS / 11160 have no iNES mapper number; P3 registered them under the
    // sentinel ids 300/301 and gave them the family's 17-byte state body.
    // Before P3 they had no cart at all, so this is a NEW baseline with no
    // legacy anchor — the assertions below pin what that baseline is.
    struct CCase {
        const char* board;
        uint8_t value;      // the latch value the program writes
        uint8_t bank_fill;  // PRG fill expected at $8000 after the write
        uint8_t mapper_byte;
    };
    // A65AS: 0x50 has bit 6 set => 32 KiB branch, bank = (0x50 >> 1) & 0x0F = 8,
    // masked by the engine to the last 32 KiB bank of a 64 KiB cart (index 0
    // here, since 8 & 1 = 0) => fill 0x10.
    // 11160: bank = (0x50 >> 4) & 7 = 5, masked => 32 KiB bank 1 => fill 0x12.
    const CCase c_cases[] = {
        {"A65AS", 0x50, 0x10, 300 & 0xFF},
        {"11160", 0x50, 0x12, 301 & 0xFF},
    };
    for (const CCase& cc : c_cases) {
        printf("[UNIF-only board %s]\n", cc.board);
        const std::filesystem::path p = dir / (std::string(cc.board) + ".unf");
        if (!write_file(p, make_unif(cc.board, make_banked_prg(0x8000, cc.value), chr))) {
            printf("FAIL: cannot write the %s fixture\n", cc.board);
            return 1;
        }
        g_engine_errors.clear();
        FCEUGI* cgi = fceu11::LoadGame(p.string().c_str(), 1, true);
        check(cgi != nullptr, "the container loads");
        if (!cgi) continue;

        bool saw_power_error = false;
        for (const std::string& e : g_engine_errors) {
            if (e.find("power without a context") != std::string::npos) {
                saw_power_error = true;
            }
        }
        check(!saw_power_error, "the board's own Power ran");

        // The sentinel registration is what gives these boards a cart.
        const size_t state_len =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state().size() : 0;
        check(state_len == 17, "the cart is the latch family's (17-byte body)");

        // Let the program run: it writes the latch value once, then spins.
        for (int i = 0; i < 10; ++i) {
            uint8* xbuf = nullptr;
            int32* sbuf = nullptr;
            int ssize = 0;
            fceu11::Emulate(&xbuf, &sbuf, &ssize, 0);
        }

        // $9000, not $8000: every bank carries the program at offset 0, so
        // $8000 reads the same byte whatever the mapping. Offset 0x1000 is
        // pure bank fill.
        check(ARead[0x9000](0x9000) == cc.bank_fill,
              "the latch write switched the PRG window");

        const std::vector<uint8_t> body =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                           : std::vector<uint8_t>();
        check(body.size() == 17 && body[0] == cc.mapper_byte,
              "the state body carries the sentinel's low byte");
        check(body.size() == 17 && body[8] == cc.value,
              "the state body carries the live latch byte");
        fceu11::CloseGame();
    }

    // ---- C class: the four addrlatch UNIF-only boards (P3/P4) --------------
    //
    // 190in1 / 43272 / G-146 / NTD-03 have no iNES mapper number; the
    // addrlatch family registers them under sentinel ids 302-305 via
    // `UnifMapperEntryRegister`. The UNIF loader resolves them through
    // `find_mapper_by_init`, and `find_mapper()` must keep refusing the
    // sentinel ids (they are not iNES mappers). Before P3 these loads were
    // rejected outright.
    for (uint32_t sentinel = 302; sentinel <= 305; ++sentinel) {
        check(fceu11::find_mapper(sentinel) == nullptr,
              "the sentinel id is not reachable through find_mapper()");
    }
    struct AddrCCase {
        const char* board;
        uint32_t    sentinel;
    };
    const AddrCCase addr_c_cases[] = {
        {"190in1", 302},
        {"43272", 303},
        {"G-146", 304},
        {"NTD-03", 305},
    };
    for (const AddrCCase& cc : addr_c_cases) {
        printf("[addrlatch UNIF-only board %s]\n", cc.board);
        const std::filesystem::path p = dir / (std::string(cc.board) + ".unf");
        if (!write_file(p, make_unif(cc.board, make_prg(), chr))) {
            printf("FAIL: cannot write the %s fixture\n", cc.board);
            return 1;
        }
        g_engine_errors.clear();
        FCEUGI* cgi = fceu11::LoadGame(p.string().c_str(), 1, true);
        check(cgi != nullptr, "the container loads");
        if (!cgi) continue;

        bool saw_power_error = false;
        for (const std::string& e : g_engine_errors) {
            if (e.find("power without a context") != std::string::npos) {
                saw_power_error = true;
            }
        }
        check(!saw_power_error, "the board's own Power ran");

        // The sentinel registration is what gives these boards an addrlatch
        // Cart object (16-byte MapperStrategyA default body).
        const std::vector<uint8_t> body =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                           : std::vector<uint8_t>();
        check(body.size() == 16,
              "the cart is the addrlatch family's (16-byte body)");
        check(body.size() == 16 && body[0] == (cc.sentinel & 0xFF) &&
                  body[1] == ((cc.sentinel >> 8) & 0xFF),
              "the state body carries the sentinel mapper number");
        check(body.size() == 16 && body[2] == 0 && body[3] == 0 &&
                  body[4] == 0 && body[5] == 0 && body[6] == 0 && body[7] == 0,
              "the rest of the state body is the zero default");

        // Mapper 43272's read handler behaviour: CartBR(A) while latch bit 10
        // is clear, CartBR(A & 0xFE) when it is set. The PRG is mapped at
        // $8000 and the first two bytes of the program are 0x4C / 0x00.
        if (cc.sentinel == 303) {
            readfunc reader = GetReadHandler(0x8000);
            writefunc writer = GetWriteHandler(0x8000);
            check(reader == fceu11::addr_latch_read_handler(18),
                  "43272 installs its read handler");
            check(writer != nullptr, "43272 installs its write handler");
            check(reader(0x8000) == 0x4C,
                  "43272 reads CartBR(A) while latch bit 10 is clear");
            writer(0x8400, 0x00);   // latch bit 10 set
            // Legacy `CartBR(A & 0xFE)` uses the 0xFE literal, which clears
            // the high byte of A — for A=0x8000 it reads CartBR(0x0000).
            // Reproduced verbatim (parity-first); pinned here.
            check(reader(0x8000) == CartBR(0x0000),
                  "43272 masks A with the legacy 0xFE literal when bit 10 is set");
        }
        fceu11::CloseGame();
    }

    std::filesystem::remove_all(dir, ec);

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
