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
// security_p0_c_test.cpp — Security P0 S-04 regression (savestate chunk-6).
//
// S-04 (docs/plans/FCEUX11-安全扫描报告核实与修复计划-2027-01-01.md §二):
//   1. The chunk-6 (movie sformat) dispatch in FCEUSS_LoadFP called
//      ReadStateChunkFromBuffer() directly, skipping the
//      fceux11_rust_sformat_validate() gate every other sformat chunk uses.
//   2. ReadStateChunkFromBuffer() kept its cursor in an `int` and advanced
//      it with `pos += tsize` (uint32 -> int) with no bounds gate, so a
//      corrupt size field wrapped the cursor negative and the next
//      `memcpy(toa, data + pos, 4)` read out of bounds.
//
// Legs:
//   L1  malicious chunk-6 `.fcs` (valid "FCNT" entry followed by a size
//       field that wraps `int pos` negative): the load must be rejected and
//       the FCNT entry must NOT have been applied — the validator rejects
//       the whole stream before any field is written. (If the chunk-6
//       bypass is restored, the raw reader applies FCNT before failing, so
//       the sentinel check turns red.)
//   L2  control: a well-formed chunk-6 stream still restores `currFrameCounter`.
//   L3  direct reader legs (`ReadStateChunkFromBuffer` is non-static for
//       this — the Rust validator in front of it rejects the same corrupt
//       streams first, which would mask a mutation of the bounds guard):
//       - L3a size 0x80000000 wraps the old `int pos` to a large negative
//         value (old code reads ~2 GiB before the buffer);
//       - L3b size 0x7FFFFFF0 is a positive overflow the old code silently
//         accepted (returns true) — deterministic red without ASan;
//       - L3c well-formed stream still returns true and applies FCNT.

#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "driver.h"
#include "cart.h"
#include "state.h"
#include "emufile.h"
#include "movie.h"
#include "golden_common.h"

extern SFORMAT FCEUMOV_STATEINFO[];

// Security P0 S-04: exposed (non-static) in src/state.cpp so the bounds
// guard can be driven directly. The Rust validator rejects the same corrupt
// streams on the FCEUSS_LoadFP path first.
bool ReadStateChunkFromBuffer(const uint8_t* data, int size, SFORMAT *sf);

using namespace fceu11_golden;

namespace {

Gate g_gate;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_gate.pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_gate.fail;
        printf("      FAIL: %s\n", what);
    }
}

void put_u32le(std::vector<uint8_t>& out, uint32_t v) {
    out.push_back(static_cast<uint8_t>(v & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
}

// [desc: 4][size: u32 LE][data: size] — the SFORMAT on-disk entry shape.
void appendEntry(std::vector<uint8_t>& out, const char* desc4, uint32_t size,
                 const uint8_t* data) {
    out.insert(out.end(), desc4, desc4 + 4);
    put_u32le(out, size);
    if (data && size) out.insert(out.end(), data, data + size);
}

// V1 (FCSX) savestate envelope holding exactly one chunk.
std::vector<std::byte> buildV1State(uint8_t chunkType,
                                    const std::vector<uint8_t>& chunkData) {
    std::vector<uint8_t> payload;
    payload.push_back(chunkType);
    put_u32le(payload, static_cast<uint32_t>(chunkData.size()));
    payload.insert(payload.end(), chunkData.begin(), chunkData.end());

    std::vector<std::byte> file;
    file.push_back(static_cast<std::byte>('F'));
    file.push_back(static_cast<std::byte>('C'));
    file.push_back(static_cast<std::byte>('S'));
    file.push_back(static_cast<std::byte>('X'));
    std::vector<uint8_t> hdr;
    put_u32le(hdr, static_cast<uint32_t>(payload.size()));  // totalsize
    put_u32le(hdr, 20004u);                                 // version
    put_u32le(hdr, 0xFFFFFFFFu);                            // ~0 = uncompressed
    for (uint8_t b : hdr) file.push_back(static_cast<std::byte>(b));
    for (uint8_t b : payload) file.push_back(static_cast<std::byte>(b));
    return file;
}

// The FCNT entry of FCEUMOV_STATEINFO (4-byte currFrameCounter, RLSB).
std::vector<uint8_t> makeFcntEntry(uint32_t value) {
    std::vector<uint8_t> v;
    std::vector<uint8_t> bytes;
    put_u32le(bytes, value);
    appendEntry(v, "FCNT", 4, bytes.data());
    return v;
}

bool loadStateFile(const std::vector<std::byte>& file) {
    EMUFILE_MEMORY r(const_cast<std::byte*>(file.data()), file.size());
    return FCEUSS_LoadFP(&r, SSLOADPARAM_NOBACKUP);
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== Security P0 S-04: savestate chunk-6 validation / bounds ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    headless_setup(true);

    FCEUGI* gi = fceu11::LoadGame("fixtures/nestest.nes", 1, true);
    if (!gi) {
        printf("FAIL: could not load fixtures/nestest.nes\n");
        fceu11::Kill();
        return 1;
    }

    const EMOVIEMODE savedMode = movieMode;
    const int savedCounter = currFrameCounter;

    // ---- L1: malicious chunk-6 .fcs on the load path ----
    printf("[L1] chunk-6 .fcs: valid FCNT entry + size wrapping int pos negative\n");
    {
        movieMode = MOVIEMODE_RECORD;  // arms the chunk-6 dispatch
        currFrameCounter = 0x11223344;
        std::vector<uint8_t> chunk6 = makeFcntEntry(0xAABBCCDDu);
        appendEntry(chunk6, "ZZZZ", 0x80000000u, nullptr);  // int pos -> negative
        std::vector<std::byte> file = buildV1State(6, chunk6);
        bool ok = loadStateFile(file);
        check(!ok, "malformed chunk-6 is rejected by the load");
        check(currFrameCounter == 0x11223344,
              "FCNT was not applied (validator rejects the stream before any copy)");
        movieMode = savedMode;
    }

    // ---- L2: control — well-formed chunk-6 still loads ----
    printf("[L2] chunk-6 .fcs: well-formed FCNT entry still loads\n");
    {
        movieMode = MOVIEMODE_RECORD;
        currFrameCounter = 0x55667788;
        std::vector<uint8_t> chunk6 = makeFcntEntry(0x0A0B0C0Du);
        std::vector<std::byte> file = buildV1State(6, chunk6);
        loadStateFile(file);  // return is gated by FCEUMOV_PostLoad (no chunk-7)
        check(currFrameCounter == 0x0A0B0C0D,
              "well-formed chunk-6 restores currFrameCounter");
        movieMode = savedMode;
    }

    // ---- L3: direct reader (bounds guard layer, independent of validator) ----
    printf("[L3] ReadStateChunkFromBuffer bounds legs\n");
    {
        uint8_t wrapNeg[8] = {'Z','Z','Z','Z', 0x00,0x00,0x00,0x80};
        currFrameCounter = 0x11223344;
        bool ok = ReadStateChunkFromBuffer(wrapNeg, sizeof(wrapNeg),
                                           FCEUMOV_STATEINFO);
        check(!ok, "L3a: size 0x80000000 (wraps int pos negative) returns false");
        check(currFrameCounter == 0x11223344, "L3a: no field applied");

        uint8_t overflow[8] = {'Z','Z','Z','Z', 0xF0,0xFF,0xFF,0x7F};
        ok = ReadStateChunkFromBuffer(overflow, sizeof(overflow),
                                      FCEUMOV_STATEINFO);
        check(!ok, "L3b: size 0x7FFFFFF0 past end returns false (old code returned true)");

        currFrameCounter = 0;
        std::vector<uint8_t> good = makeFcntEntry(0xCAFEBABEu);
        ok = ReadStateChunkFromBuffer(good.data(), static_cast<int>(good.size()),
                                      FCEUMOV_STATEINFO);
        check(ok && currFrameCounter == static_cast<int>(0xCAFEBABEu),
              "L3c: well-formed stream returns true and applies FCNT");
    }

    movieMode = savedMode;
    currFrameCounter = savedCounter;
    fceu11::CloseGame();
    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
