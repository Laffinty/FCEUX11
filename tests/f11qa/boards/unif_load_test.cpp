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

    const std::string name = std::string(board) + '\0';
    append_chunk(out, "MAPR", reinterpret_cast<const uint8_t*>(name.data()),
                 static_cast<uint32_t>(name.size()));
    const uint8_t mirror = 0;   // horizontal
    append_chunk(out, "MIRR", &mirror, 1);
    append_chunk(out, "PRG0", prg.data(), static_cast<uint32_t>(prg.size()));
    append_chunk(out, "CHR0", chr.data(), static_cast<uint32_t>(chr.size()));
    return out;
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

        bool saw_power_error = false;
        for (const std::string& e : g_engine_errors) {
            if (e.find("power without a context") != std::string::npos) {
                saw_power_error = true;
            }
        }
        check(!saw_power_error, "no 'power without a context' at power-on");
        fceu11::CloseGame();
    }

    std::filesystem::remove_all(dir, ec);

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
