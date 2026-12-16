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
// mapper_dipswitch_state_test.cpp — addrlatch P1-d (D4): the shared
// dipswitch byte.
//
// Two addrlatch boards own a one-byte dipswitch: mapper 60 (BMCD1038, whose
// read handler returns it and whose reset advances it) and UNIF 43272
// (which registers it but never reads it — a legacy quirk, reproduced).
// Rust owns the byte; C++ registers it with the engine's state table as the
// "DIPSW" chunk.
//
// The observable is the savestate itself: the engine serialises every
// registered ex-state chunk as <4-byte tag><4-byte size><data>, so a
// registered dipswitch shows up in the written state as the tag "DIPS"
// (the fifth character of "DIPSW" is not part of the 4-byte tag), a size
// of 1, and the live byte. The state is written uncompressed (level 0) so
// the chunk is readable without decompressing it.
//
// What it pins:
//   * no chunk before the byte is registered;
//   * a null pointer registers nothing (a board without a dipswitch must not
//     grow an empty chunk);
//   * a registered byte appears in the savestate with size 1 and its live
//     value -- and it follows the byte when the byte changes;
//   * the current board families (NROM, datalatch) report a null
//     dipswitch pointer through the ABI.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

#include "types.h"
#include "emufile.h"
#include "state.h"      // FCEUSS_SaveMS, AddExState
#include "core_api.h"   // fceu11::Initialize / Kill
#include "rust/fceux11_rust.h"
#include "mapper_rust_exec.h"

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

// Write the engine's savestate into memory, uncompressed.
std::vector<uint8_t> save_state() {
    EMUFILE_MEMORY mem;
    if (!FCEUSS_SaveMS(&mem, 0)) {
        return {};
    }
    const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
    return std::vector<uint8_t>(p, p + mem.size());
}

// Find the DIPSW chunk: the tag "DIPS", a 4-byte little-endian size of 1,
// and the byte itself. Returns the byte value, or -1 when there is none.
int find_dipswitch(const std::vector<uint8_t>& buf) {
    for (size_t i = 0; i + 9 <= buf.size(); ++i) {
        if (buf[i] != 'D' || buf[i + 1] != 'I' || buf[i + 2] != 'P' ||
            buf[i + 3] != 'S') {
            continue;
        }
        const uint32_t size = static_cast<uint32_t>(buf[i + 4]) |
                              (static_cast<uint32_t>(buf[i + 5]) << 8) |
                              (static_cast<uint32_t>(buf[i + 6]) << 16) |
                              (static_cast<uint32_t>(buf[i + 7]) << 24);
        if (size != 1) continue;
        return static_cast<int>(buf[i + 8]);
    }
    return -1;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper dipswitch state lock (addrlatch P1-d) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- leg 1: nothing is registered yet ---------------------------------
    {
        const std::vector<uint8_t> state = save_state();
        check(!state.empty(), "the engine writes a savestate");
        check(find_dipswitch(state) < 0,
              "no DIPSW chunk exists before the byte is registered");
    }

    // ---- leg 2: a null pointer registers nothing --------------------------
    {
        fceu11::mapper_exec::register_dipswitch_state(nullptr);
        const std::vector<uint8_t> state = save_state();
        check(!state.empty(), "the engine writes a savestate");
        check(find_dipswitch(state) < 0,
              "a null pointer registers no DIPSW chunk");
    }

    // ---- leg 3: the registered byte reaches the savestate -----------------
    uint8_t dip = 0x2A;
    {
        fceu11::mapper_exec::register_dipswitch_state(&dip);
        const std::vector<uint8_t> state = save_state();
        check(!state.empty(), "the engine writes a savestate");
        check(find_dipswitch(state) == 0x2A,
              "the DIPSW chunk carries the live byte");
    }

    // ---- leg 4: the chunk follows the byte, it is not a copy --------------
    {
        dip = 0x37;
        const std::vector<uint8_t> state = save_state();
        check(find_dipswitch(state) == 0x37,
              "the DIPSW chunk points at the live byte, not a snapshot");
    }

    // ---- leg 5: the current families have no dipswitch --------------------
    {
        MapperSpec spec;
        std::memset(&spec, 0, sizeof(spec));
        spec.board = 0;
        spec.prg_banks_16k = 2;
        spec.chr_banks_8k = 1;
        MapperInit init;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&spec, &init) == 0,
              "an NROM context is created");
        check(init.dipswitch_ptr == nullptr,
              "NROM reports no dipswitch byte");
        fceux11_mapper_close(init.ctx);

        std::memset(&spec, 0, sizeof(spec));
        spec.board = 2;
        std::memset(&init, 0, sizeof(init));
        check(fceux11_mapper_create(&spec, &init) == 0,
              "a datalatch context is created");
        check(init.dipswitch_ptr == nullptr,
              "the datalatch family reports no dipswitch byte");
        fceux11_mapper_close(init.ctx);
    }

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
