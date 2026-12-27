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
// mapper90_unif_test.cpp -- UNIF TEK90 smoke test (P2-1).
//
// The UNIF board name TEK90 resolves to the same Init symbol as iNES mapper
// 90 (src/unif_bmap.h: { "TEK90", Mapper90_Init }).  P2-0 D3 = A moved
// mapper 90 to the Rust backend, so TEK90 follows automatically; this test
// synthesises a minimal UNIF container and verifies that the Rust backend
// really owns the loaded board: the power plan installed the mapping, the
// TEK register read handler is the Rust thunk and the mode write re-maps
// the PRG window through the Rust plan executor.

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
#include "bus.h"
#include "mapper_rust_exec.h"

#include "golden_common.h"

using namespace fceu11_golden;

namespace {

Gate g_gate;

std::vector<uint8_t> make_prg() {
    // 4 x 8 KiB banks, each with a distinct fill byte.
    std::vector<uint8_t> prg(32768, 0x00);
    for (int b = 0; b < 4; ++b) {
        std::memset(prg.data() + b * 8192, 0x11 * (b + 1), 8192);
    }
    return prg;
}

std::vector<uint8_t> make_chr() {
    std::vector<uint8_t> chr(8192, 0x5A);
    chr[0] = 0xC3;
    return chr;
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

std::vector<uint8_t> make_tek90_unif(const std::vector<uint8_t>& prg,
                                     const std::vector<uint8_t>& chr) {
    std::vector<uint8_t> out;
    out.insert(out.end(), {'U', 'N', 'I', 'F'});
    const uint8_t version[4] = {7, 0, 0, 0};
    out.insert(out.end(), version, version + 4);
    out.resize(0x20, 0);
    const std::string name = std::string("TEK90") + '\0';
    append_chunk(out, "MAPR", reinterpret_cast<const uint8_t*>(name.data()),
                 static_cast<uint32_t>(name.size()));
    const uint8_t mirror = 0;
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
        std::printf("      ok: %s\n", what);
    } else {
        ++g_gate.fail;
        std::printf("      FAIL: %s\n", what);
    }
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    std::printf("=== UNIF TEK90 smoke (mapper 90 Rust backend, P2-1) ===\n\n");

    const std::filesystem::path dir =
        std::filesystem::temp_directory_path() / "f11qa_mapper90_unif";
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir, ec);
    if (ec) {
        std::printf("FAIL: cannot create the fixture directory\n");
        return 1;
    }

    if (!fceu11::Initialize()) {
        std::printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    headless_setup(false);

    const std::filesystem::path path = dir / "tek90.unf";
    if (!write_file(path, make_tek90_unif(make_prg(), make_chr()))) {
        std::printf("FAIL: cannot write the fixture\n");
        fceu11::Kill();
        return 1;
    }

    FCEUGI* gi = fceu11::LoadGame(path.string().c_str(), 1, true);
    check(gi != nullptr, "a UNIF TEK90 container loads");

    if (gi) {
        check(!fceu11::mapper_exec::init_failed(),
              "the Rust mapper init did not fail");
        // power: setprg32($8000, 0x0F) masked by PRGmask32[0] = 0 (32 KiB PRG)
        // maps bank 0 first: ARead[0x8000] is the 0x11 fill.
        check(fceu11::g_bus.prg_size()[0] == 32768,
              "the PRG chip carries the 32 KiB PRG0 chunk");
        check(fceu11::g_bus.chr_size()[0] == 8192,
              "the CHR chip carries the 8 KiB CHR0 chunk");
        check(ARead[0x8000](0x8000) == 0x11,
              "power maps PRG bank 0 from the Rust backend");
        check(fceu11::g_bus.chr_ptr()[0] != nullptr &&
                  fceu11::g_bus.chr_ptr()[0][0] == 0xC3,
              "the CHR0 data is mapped and readable");

        // TEK register writes go through the Rust write thunk (handler id
        // 102) and the read thunk (id 111): 0x12 * 0x34 = 0x03A8.
        writefunc w = GetWriteHandler(0x5800);
        readfunc r = GetReadHandler(0x5800);
        check(w != nullptr && r != nullptr, "the $5000-$5FFF handlers are installed");
        if (w && r) {
            w(0x5800, 0x12);
            w(0x5801, 0x34);
            check(r(0x5800) == 0xA8 && r(0x5801) == 0x03,
                  "M90TekRead returns mul[0] * mul[1] from the Rust cells");
            w(0x5803, 0x77);
            check(r(0x5803) == 0x77, "M90TekRead returns regie");
        }

        // Mode write through the Rust plan: tkcom[0] = 0x82 maps prgb[0]
        // (0xFF reset value) & 0x3F = 0x3F; setprg8 masks it by PRGmask8[0]
        // = 3 -> the last 8 KiB bank (fill 0x44).
        writefunc wm = GetWriteHandler(0xD000);
        check(wm != nullptr, "the $D000-$D5FF write handler is installed");
        if (wm) {
            wm(0xD000, 0x82);
            check(ARead[0x8000](0x8000) == 0x44,
                  "the mode write remaps PRG through the Rust plan executor");
        }
        check(!fceu11::mapper_exec::init_failed(),
              "no mapper write/event/plan error was flagged");
        fceu11::CloseGame();
    }

    fceu11::Kill();
    std::printf("\n=== Results ===\nPassed: %d\nFailed: %d\n", g_gate.pass,
                g_gate.fail);
    std::printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
