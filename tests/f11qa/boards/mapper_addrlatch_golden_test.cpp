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
// mapper_addrlatch_golden_test.cpp — addrlatch P2: the A class on Rust.
//
// Mappers 58 / 59 / 60 / 61 / 92 moved to the Rust backend in P2.  Their
// state body is `MapperStrategyA`'s 16-byte default, and the frozen goldens
// (tests/fixtures/golden_mapper/mapper58.bin and its four siblings) were
// captured from the **legacy** implementation before any Rust code existed.
// This test therefore compares the Rust-produced body against those files
// byte for byte.
//
// The golden file layout is the byte-diff harness's: a 16-byte header
// (magic "FMAP", version, body size) followed by the body.
//
// It also pins the two savestate chunks the family owns:
//   * "LATC" is **two** bytes wide here (a 16-bit latch), where the
//     datalatch family's is one;
//   * "DIPSW" exists only for mapper 60, the one board with a dipswitch.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "emufile.h"
#include "state.h"      // FCEUSS_SaveMS
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill / LoadGame / CloseGame
#include "cart_class.h"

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

struct BoardCase {
    int         mapper;
    const char* rom;
    const char* golden;
    bool        has_dipswitch;
};

const BoardCase kBoards[] = {
    {58, "fixtures/mapper_mapper58.nes", "fixtures/golden_mapper/mapper58.bin", false},
    {59, "fixtures/mapper_mapper59.nes", "fixtures/golden_mapper/mapper59.bin", false},
    {60, "fixtures/mapper_mapper60.nes", "fixtures/golden_mapper/mapper60.bin", true},
    {61, "fixtures/mapper_mapper61.nes", "fixtures/golden_mapper/mapper61.bin", false},
    {92, "fixtures/mapper_mapper92.nes", "fixtures/golden_mapper/mapper92.bin", false},
};

constexpr size_t kGoldenHeaderSize = 16;

bool read_file(const char* path, std::vector<uint8_t>& out) {
    FILE* f = std::fopen(path, "rb");
    if (!f) return false;
    std::fseek(f, 0, SEEK_END);
    const long size = std::ftell(f);
    std::fseek(f, 0, SEEK_SET);
    out.resize(size > 0 ? static_cast<size_t>(size) : 0);
    const size_t got = out.empty() ? 0 : std::fread(out.data(), 1, out.size(), f);
    std::fclose(f);
    return got == out.size();
}

// The engine writes the savestate uncompressed at level 0, so the chunk
// tags are readable in the byte stream: <4-byte tag><4-byte size><data>.
int find_chunk(const std::vector<uint8_t>& buf, const char* tag, uint32_t want_size) {
    if (buf.size() < kGoldenHeaderSize + 4) return -1;
    for (size_t i = 0; i + 8 + want_size <= buf.size(); ++i) {
        if (std::memcmp(&buf[i], tag, 4) != 0) continue;
        const uint32_t size = static_cast<uint32_t>(buf[i + 4]) |
                              (static_cast<uint32_t>(buf[i + 5]) << 8) |
                              (static_cast<uint32_t>(buf[i + 6]) << 16) |
                              (static_cast<uint32_t>(buf[i + 7]) << 24);
        if (size == want_size) return static_cast<int>(i);
    }
    return -1;
}

std::vector<uint8_t> save_state() {
    EMUFILE_MEMORY mem;
    if (!FCEUSS_SaveMS(&mem, 0)) return {};
    const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
    return std::vector<uint8_t>(p, p + mem.size());
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== addrlatch A-class golden lock (P2) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    for (const BoardCase& b : kBoards) {
        printf("[mapper %d] %s\n", b.mapper, b.rom);

        std::vector<uint8_t> golden;
        if (!read_file(b.golden, golden)) {
            printf("      FAIL: cannot read %s\n", b.golden);
            ++g_fail;
            continue;
        }
        check(golden.size() > kGoldenHeaderSize, "the golden file has a body");
        if (golden.size() <= kGoldenHeaderSize) continue;
        const uint32_t body_size = static_cast<uint32_t>(golden[kGoldenHeaderSize - 4]) |
                                    (static_cast<uint32_t>(golden[kGoldenHeaderSize - 3]) << 8) |
                                    (static_cast<uint32_t>(golden[kGoldenHeaderSize - 2]) << 16) |
                                    (static_cast<uint32_t>(golden[kGoldenHeaderSize - 1]) << 24);
        check(body_size == 16, "the golden body is 16 bytes (MapperStrategyA default)");

        FCEUGI* gi = fceu11::LoadGame(b.rom, 1, true);
        if (!gi) {
            printf("      FAIL: %s did not load\n", b.rom);
            ++g_fail;
            continue;
        }

        std::vector<uint8_t> body;
        if (fceu11::g_cart) {
            body = fceu11::g_cart->save_mapper_state();
        }
        check(body.size() == golden.size() - kGoldenHeaderSize,
              "the state body has the golden's length");
        bool same = body.size() == golden.size() - kGoldenHeaderSize;
        if (same) {
            for (size_t i = 0; i < body.size(); ++i) {
                if (body[i] != golden[kGoldenHeaderSize + i]) {
                    same = false;
                    printf("      body differs at offset %zu: %02x vs %02x\n", i,
                           body[i], golden[kGoldenHeaderSize + i]);
                    break;
                }
            }
        }
        check(same, "the state body is byte-identical to the legacy golden");

        // The two savestate chunks the family owns.
        const std::vector<uint8_t> state = save_state();
        check(!state.empty(), "the engine writes a savestate");
        check(find_chunk(state, "LATC", 2) >= 0,
              "the LATC chunk is two bytes wide (a 16-bit latch)");
        check(find_chunk(state, "LATC", 1) < 0,
              "there is no one-byte LATC chunk");
        if (b.has_dipswitch) {
            check(find_chunk(state, "DIPS", 1) >= 0,
                  "mapper 60 registers the DIPSW chunk");
        } else {
            check(find_chunk(state, "DIPS", 1) < 0,
                  "no DIPSW chunk on a board without a dipswitch");
        }

        // The custom read handlers' *behaviour* (the fingerprint only checks
        // handler identity): mapper 59's bit-8 branch and mapper 60's
        // dipswitch branch.
        if (b.mapper == 59) {
            readfunc reader = GetReadHandler(0x6000);
            writefunc writer = GetWriteHandler(0x8000);
            check(reader != nullptr && writer != nullptr,
                  "mapper 59 installs its read/write handlers");
            const uint8_t mapped = reader(0x8000);
            check(mapped == 0xEA, "mapper 59 returns CartBR(A) while bit 8 is clear");
            writer(0x8100, 0x00);   // latch = 0x8100: bit 8 set
            check(reader(0x8000) == 0, "mapper 59 returns 0 while latch bit 8 is set");
            writer(0x8000, 0x00);   // latch = 0x8000: bit 8 clear
            check(reader(0x8000) == mapped,
                  "mapper 59 returns CartBR(A) again after bit 8 clears");
        }
        if (b.mapper == 60) {
            readfunc reader = GetReadHandler(0x6000);
            writefunc writer = GetWriteHandler(0x8000);
            check(reader != nullptr && writer != nullptr,
                  "mapper 60 installs its read/write handlers");
            writer(0x8100, 0x00);   // latch bit 8 set -> read the dipswitch
            check(reader(0x8000) == 0, "mapper 60 returns the dipswitch byte (0)");
            fceu11::g_cart->on_reset();   // BMCD1038Reset: dipswitch -> 1, latch kept
            check(reader(0x8000) == 1,
                  "mapper 60 returns the advanced dipswitch after reset");
        }

        fceu11::CloseGame();
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
