/* FCE Ultra - NES Famicom Emulator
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
 * along with this program; if not, write to the Free Software Foundation,
 * Inc., 51 Franklin Street, Fifth Floor, Boston, MA  02110-1301  USA
 */
// mapper_abi_v6_test.cpp -- mapper ABI rev 6 freeze (full mapper migration P1-0).
//
// P1-0 freezes the rev-6 contract; P1-1 (the CPU tick) and P1-2 (the
// expansion audio) wire the behaviour afterwards.  This test is the C++ half
// of that freeze.  What it pins:
//
//   * the seven rev-6 entry points exist with their frozen signatures.
//     These are COMPILE-time locks: changing a signature breaks the build
//     instead of silently shipping a new ABI -- which is the whole point of
//     "one-shot ABI framing" (ruling Q3): P1-1 / P1-2 must not cause
//     another revision bump;
//   * the rev-6 constants agree with the Rust side.  The merged header is
//     generated, but its mapper #define block is written by hand in
//     src/rust/build.rs; the mapper crate's own
//     `the_mapper_constants_reach_the_generated_header` test cross-checks
//     that hand-written list against the Rust constants, and this test
//     pins the values the C++ side will use;
//   * every rev-6 entry point reports "not wired" instead of silently
//     succeeding.  A silent no-op would break parity on the first migrated
//     CPU-tick / audio board with no error surfacing anywhere -- the exact
//     failure mode the framework's "unknown == hard error" rule prevents;
//   * the audio entries do not touch the caller's buffer before they are
//     wired (guard G14: Rust only writes into the caller's buffer);
//   * no C++ file calls a rev-6 entry point yet (source scan).  An entry
//     point that is declared but not wired must not be reachable by
//     accident -- the "declared but never executed" trap (AGENTS discipline
//     10) is closed here: the scan turns "nobody calls it" from an
//     observation into an assertion;
//   * the P0 capacity ruling is realised in the ABI: `aux` is NOT widened
//     (the handler ids still stop at 101), MAX_CELLS stays 24 and
//     MAX_PLAN_OPS stays 32.
//
// Nothing here migrates a board: the four already migrated families must
// stay byte-for-byte identical, which is what the rest of the ctest suite
// (the frozen fingerprints) checks.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <type_traits>
#include <vector>

#include "rust/fceux11_rust.h"

namespace {

int g_fail = 0;

void check(bool ok, const char* what) {
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        ++g_fail;
    }
}

// ---- compile-time signature locks ---------------------------------------
// The rev-6 entry points' shapes are the frozen contract.  A signature
// change must fail here (a build break), not in some later board's
// behaviour.
using TickFn = int32_t (*)(MapperCtx*, uint32_t);
using AudioBufFn = int32_t (*)(MapperCtx*, uint32_t, int32_t*);
using AudioSyncFn = int32_t (*)(MapperCtx*, int32_t);
using AudioVoidFn = int32_t (*)(MapperCtx*);
using AudioClockFn = int32_t (*)(MapperCtx*, uint32_t, int32_t);

static_assert(std::is_same_v<decltype(&fceux11_mapper_tick), TickFn>,
              "fceux11_mapper_tick's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_fill), AudioBufFn>,
              "fceux11_mapper_audio_fill's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_neo_fill), AudioBufFn>,
              "fceux11_mapper_audio_neo_fill's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_hi_fill), AudioBufFn>,
              "fceux11_mapper_audio_hi_fill's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_hi_sync), AudioSyncFn>,
              "fceux11_mapper_audio_hi_sync's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_region_changed), AudioVoidFn>,
              "fceux11_mapper_audio_region_changed's signature is frozen by ABI rev 6");
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_kill), AudioVoidFn>,
              "fceux11_mapper_audio_kill's signature is frozen by ABI rev 6");
// Rev 7 (vrc6 P2-2): one additive read-only clock entry; the seven rev-6
// shapes above are untouched.
static_assert(std::is_same_v<decltype(&fceux11_mapper_audio_set_clock), AudioClockFn>,
              "fceux11_mapper_audio_set_clock's signature is frozen by ABI rev 7");

// ---- compile-time constant locks ----------------------------------------
static_assert(FCEUX11_MAPPER_ABI_REVISION == 7,
              "the mapper ABI revision is 7 (rev 6 + the additive vrc6 clock entry)");
static_assert(FCEUX11_MAPPER_ABI_REV6_NOT_WIRED == -1,
              "the rev-6 'not wired' status is -1");
static_assert(FCEUX11_MAPPER_TICK_RESULT_NO_IRQ == 0,
              "the tick 'no IRQ' result is 0");
static_assert(FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL == 1,
              "the tick 'assert the external IRQ line' result is 1");
static_assert(FCEUX11_MAPPER_EVENT_PPU_FULL == 3,
              "the full-address PPU event kind is 3");
static_assert(FCEUX11_MAPPER_EVENT_SCANLINE2 == 4,
              "the second scanline hook event kind is 4");
// The P0 capacity demand table: `aux` stays u8 (handler ids stop at 101),
// cells stay 24, plan ops stay 32.  A rev-6 change to any of them would be
// an ABI layout change -- the thing this freeze exists to prevent.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE == 101,
              "the MMC3 handler id block still ends at 101 (aux is not widened)");
static_assert(FCEUX11_MAPPER_HANDLER_VRC6_WRITE == 112,
              "the vrc6 pilot adds handler id 112 (102..=111 reserved for mapper 90)");
static_assert(FCEUX11_MAPPER_MAX_CELLS == 24,
              "MAX_CELLS stays 24 (P0 demand peaks at 23)");
static_assert(FCEUX11_MAPPER_MAX_PLAN_OPS == 32,
              "MAX_PLAN_OPS stays 32 (P0 demand peaks at 6)");

const char* const kRev6Symbols[] = {
    "fceux11_mapper_tick",
    "fceux11_mapper_audio_fill",
    "fceux11_mapper_audio_neo_fill",
    "fceux11_mapper_audio_hi_fill",
    "fceux11_mapper_audio_hi_sync",
    "fceux11_mapper_audio_region_changed",
    "fceux11_mapper_audio_kill",
};

// Rev 7: additive, exactly one new symbol.
const char* const kRev7Symbols[] = {
    "fceux11_mapper_audio_set_clock",
};

// Collect the call sites of `symbol` in the C++ sources (src/, minus the
// generated Rust tree).  The declarations live in the generated header
// (src/rust/fceux11_rust.h), which is inside the skipped tree.
std::vector<std::string> call_sites(const std::filesystem::path& root, const char* symbol) {
    std::vector<std::string> hits;
    std::string needle = std::string(symbol) + "(";
    for (const auto& entry : std::filesystem::recursive_directory_iterator(root)) {
        if (!entry.is_regular_file()) {
            continue;
        }
        const std::filesystem::path path = entry.path();
        const std::string ext = path.extension().string();
        if (ext != ".cpp" && ext != ".c" && ext != ".h" && ext != ".hpp") {
            continue;
        }
        // The generated header and the Rust sources carry the declarations;
        // only the hand-written C++ side is interesting here.
        const std::string rel = path.generic_string();
        if (rel.find("/rust/") != std::string::npos) {
            continue;
        }
        std::ifstream in(path, std::ios::binary);
        if (!in) {
            continue;
        }
        std::string text((std::istreambuf_iterator<char>(in)),
                         std::istreambuf_iterator<char>());
        size_t pos = 0;
        while ((pos = text.find(needle, pos)) != std::string::npos) {
            hits.push_back(rel);
            pos += needle.size();
        }
    }
    return hits;
}

}  // namespace

int main() {
    // --- the rev-6 entries exist but are not wired yet -------------------
    MapperCtx* ctx = nullptr;
    int32_t buf[4] = {7, 7, 7, 7};

    // P1-1 wired the tick entry.  A null context is still an error -- the
    // NullPointer code happens to be -1, the same number as the not-wired
    // sentinel -- so the positive path lives in mapper_tick_entry_test.
    check(fceux11_mapper_tick(ctx, 1) < 0,
          "the wired tick entry rejects a null context");
    // P1-2 wired the six audio entries.  A null context is still a hard
    // error (the NullPointer code happens to be -1, the same number as the
    // not-wired sentinel), so the positive path lives in
    // mapper_audio_entry_test.
    check(fceux11_mapper_audio_fill(ctx, 4, buf) < 0, "audio_fill rejects a null context");
    check(fceux11_mapper_audio_neo_fill(ctx, 4, buf) < 0, "audio_neo_fill rejects a null context");
    check(fceux11_mapper_audio_hi_fill(ctx, 4, buf) < 0, "audio_hi_fill rejects a null context");
    check(fceux11_mapper_audio_hi_sync(ctx, 0) < 0, "audio_hi_sync rejects a null context");
    check(fceux11_mapper_audio_region_changed(ctx) < 0, "audio_region_changed rejects a null context");
    check(fceux11_mapper_audio_kill(ctx) < 0, "audio_kill rejects a null context");
    // Rev 7: the additive clock entry is wired and also rejects a null ctx.
    check(fceux11_mapper_audio_set_clock(ctx, 0, 0) < 0,
          "audio_set_clock rejects a null context");
    check(fceux11_mapper_audio_set_clock(ctx, 166223, 264000) < 0,
          "audio_set_clock rejects a null context with live clock values");

    // --- the unwired entries must not write into the caller's buffer ----
    check(buf[0] == 7 && buf[1] == 7 && buf[2] == 7 && buf[3] == 7,
          "the unwired audio entries do not touch the caller's buffer");

    // --- call-site allowlist (G-R5, evolved in P1-1 and P1-2) -------------
    // P1-0: no C++ file calls a rev-6 entry point yet.  P1-1 wired the CPU
    // tick and P1-2 wired the six audio entries, so every rev-6 entry now has
    // exactly one C++ call site -- the shared bridge in mapper_rust_bridge.cpp.
    const std::filesystem::path src_root(FCEUX11_REPO_SRC_ROOT);
    for (const char* symbol : kRev6Symbols) {
        const std::vector<std::string> sites = call_sites(src_root, symbol);
        check(sites.size() == 1,
              "each wired rev-6 entry is called from exactly one C++ place");
        if (sites.size() == 1) {
            check(sites[0].find("mapper_rust_bridge.cpp") != std::string::npos,
                  "the rev-6 call site is the shared bridge");
        }
        for (const std::string& s : sites) {
            std::printf("      %s -> %s\n", symbol, s.c_str());
        }
    }

    // Rev 7 (P2-2): the additive clock entry is called from the shared audio
    // bridge only: once in the LQ fill helper and once in the HQ fill helper
    // (both shared by the ExpansionAudio adapter and the post-write refresh).
    // Rev 7 is additive, so the rev-6 one-call-site allowlist above is
    // unchanged.
    for (const char* symbol : kRev7Symbols) {
        const std::vector<std::string> sites = call_sites(src_root, symbol);
        check(sites.size() == 2,
              "the rev-7 clock entry is called from exactly two C++ places");
        for (const std::string& s : sites) {
            check(s.find("mapper_rust_bridge.cpp") != std::string::npos,
                  "every rev-7 clock call site is the shared bridge");
            std::printf("      %s -> %s\n", symbol, s.c_str());
        }
    }

    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}