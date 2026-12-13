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
// golden_common.h — what the mapper golden-fingerprint tests share.
//
// Plan: docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md (§四 P1 / §2.6)
//
// Before P1 each golden test carried its own copy of the same harness pieces:
// the FNV-1a hash, the file reader, the tiny JSON field extractor, the
// assertion printers, the byte differ, the headless engine setup. The copies
// were textually identical, so a fix to one silently left the others wrong.
//
// Everything here is `inline` and lives in one namespace, so each test still
// compiles as its own translation unit.
//
// Two load-bearing harness rules are easy to lose in a refactor, so they are
// stated once here:
//   * **A fresh `Kill()` + `Initialize()` per case.** The engine keeps global
//     state between loads; reusing one initialisation is a known false-red
//     source.
//   * **The PRNG is seeded explicitly before the load.** `RAMInitOption 3`
//     draws from xoroshiro128+, and `disableBatteryLoading` stops PowerNES from
//     re-randomising the seed.

#ifndef FCEUX11_GOLDEN_COMMON_H
#define FCEUX11_GOLDEN_COMMON_H

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "driver.h"
#include "cart.h"
#include "cart_class.h"
#include "ines.h"
#include "sound.h"
#include "state.h"        // FCEUSS_SaveMS
#include "emufile.h"      // EMUFILE_MEMORY
#include "driver_callbacks.h"  // fceu11::register_driver (error / message sinks)
#include "drivers/common/nes_shm.h"

// File-level in fceu.cpp / cart.cpp; no header declares them.
//
// ⚠️ These must stay at GLOBAL scope: inside `fceu11_golden` they would declare
// `fceu11_golden::RAMInitSeed` and the link would fail on the engine's own
// globals.
extern int RAMInitSeed;
extern int disableBatteryLoading;
extern void xoroshiro128plus_seed(unsigned int input);

namespace fceu11_golden {

constexpr int kFrameW = 256;
constexpr int kFrameH = 240;

// FNV-1a, 32-bit. The fingerprint values were captured with exactly this
// construction, so it must not change.
inline uint32_t fnv1a(const uint8_t* p, size_t n, uint32_t seed = 2166136261u) {
    uint32_t h = seed;
    for (size_t i = 0; i < n; ++i) {
        h ^= p[i];
        h *= 16777619u;
    }
    return h;
}

// A deliberately small JSON reader: the golden files are ours, flat, and only
// need string/number extraction per case. Pulling in a JSON library would add
// a dependency to the test targets for no benefit.
inline std::string read_file(const std::string& path) {
    FILE* fp = std::fopen(path.c_str(), "rb");
    if (!fp) return {};
    std::string out;
    char buf[4096];
    size_t n;
    while ((n = std::fread(buf, 1, sizeof(buf), fp)) > 0) out.append(buf, n);
    std::fclose(fp);
    return out;
}

// Extract the value of "key" from the object that starts at `obj_start`.
//
// ⚠️ Known limitation, registered rather than fixed in P1: the search is not
// bounded by the object, so a field missing from one case silently picks up
// the next case's value instead of failing loudly.
inline std::string field_after(const std::string& json, size_t obj_start,
                               const std::string& key) {
    const std::string needle = "\"" + key + "\"";
    const size_t k = json.find(needle, obj_start);
    if (k == std::string::npos) return {};
    const size_t colon = json.find(':', k);
    if (colon == std::string::npos) return {};
    size_t p = json.find_first_not_of(" \t\r\n", colon + 1);
    if (p == std::string::npos) return {};
    if (json[p] == '"') {
        const size_t end = json.find('"', p + 1);
        return json.substr(p + 1, end - p - 1);
    }
    size_t end = p;
    while (end < json.size() && json[end] != ',' && json[end] != '}' &&
           json[end] != '\n' && json[end] != '\r') {
        ++end;
    }
    return json.substr(p, end - p);
}

// Replace every occurrence of `needle` in `buf` with 0x00 bytes, so a path
// embedded in a savestate cannot make a fingerprint machine-specific.
//
// The scan deliberately does NOT skip past a match: the fingerprints were
// captured with the overlapping scan, and a needle that can overlap itself
// (e.g. "ABA" inside "ABABA") masks different bytes with and without a skip.
inline void mask_in_place(std::vector<uint8_t>& buf, const std::string& needle) {
    if (needle.empty()) return;
    for (size_t i = 0; i + needle.size() <= buf.size(); ++i) {
        if (std::memcmp(buf.data() + i, needle.data(), needle.size()) == 0) {
            std::memset(buf.data() + i, 0, needle.size());
        }
    }
}

inline std::string hex8(uint32_t v) {
    char buf[16];
    std::snprintf(buf, sizeof(buf), "%08X", v);
    return std::string(buf);
}

// The engine reports loader failures through the driver callbacks, and these
// tests run without a driver — so without these two, a cartridge that fails
// to load is silent and the gate only says "did not load".
inline void gate_print_error(const char* s) {
    printf("      [engine error] %s\n", s ? s : "");
}

inline void gate_message(const char* s) {
    printf("      [engine msg] %s\n", s ? s : "");
}

// The headless recipe: without the shared-memory handle and with the input
// devices left unset, the first Emulate() faults.
//
// `install_driver_sinks` makes the loader's error / message channels visible
// on stdout. The mapper-0 test does not install them; the latch test does,
// because that is how its UNIF loader defects were originally pinned.
inline void headless_setup(bool install_driver_sinks) {
    close_nes_shm();
    nes_shm = open_nes_shm();
    AutoResumePlay = false;
    FCEU_StateRecorderSetEnabled(false);
    FCEUI_SetInput(0, static_cast<ESI>(SI_NONE), nullptr, 0);
    FCEUI_SetInput(1, static_cast<ESI>(SI_NONE), nullptr, 0);
    FCEUI_SetInputFC(static_cast<ESIFC>(SIFC_NONE), nullptr, 0);
    FCEUI_SetInputFourscore(false);
    FCEUI_Sound(44100);
    if (install_driver_sinks) {
        // Keep every callback the driver may already own, and only make the
        // error / message channels visible.
        fceu11::DriverCallbacks cb = fceu11::g_driver();
        cb.print_error = gate_print_error;
        cb.message = gate_message;
        fceu11::register_driver(cb);
    }
}

// Assertion counters plus the current case id. The mapper-0 fingerprint has no
// per-case ids (its cases are ROM paths), so `case_id` stays null there and the
// printers fall back to the plain format.
struct Gate {
    int pass = 0;
    int fail = 0;
    const char* case_id = nullptr;
};

inline void expect_eq(Gate& g, const char* what, uint32_t got, uint32_t want) {
    if (got == want) {
        ++g.pass;
        printf("      ok: %-22s %08X\n", what, got);
    } else {
        ++g.fail;
        if (g.case_id) {
            printf("      FAIL: [%s] %-20s got=%08X want=%08X\n", g.case_id, what,
                   got, want);
        } else {
            printf("      FAIL: %-20s got=%08X want=%08X\n", what, got, want);
        }
    }
}

inline void expect_len(Gate& g, const char* what, size_t got, size_t want) {
    if (got == want) {
        ++g.pass;
        printf("      ok: %-22s %zu bytes\n", what, got);
    } else {
        ++g.fail;
        if (g.case_id) {
            printf("      FAIL: [%s] %-20s got=%zu want=%zu\n", g.case_id, what,
                   got, want);
        } else {
            printf("      FAIL: %-20s got=%zu want=%zu\n", what, got, want);
        }
    }
}

inline void expect_str(Gate& g, const char* what, const std::string& got,
                       const std::string& want) {
    if (got == want) {
        ++g.pass;
        printf("      ok: %-22s %s\n", what, got.c_str());
    } else {
        ++g.fail;
        if (g.case_id) {
            printf("      FAIL: [%s] %-20s got=%s want=%s\n", g.case_id, what,
                   got.c_str(), want.c_str());
        } else {
            printf("      FAIL: %-20s got=%s want=%s\n", what, got.c_str(),
                   want.c_str());
        }
    }
}

// Report the first differing byte of two buffers, for when a hash mismatches.
//
// ⚠️ Known limitation, registered rather than fixed in P1: every call site
// passes the SAME vector twice, so this never prints anything today. It is
// kept because the intent is right and the call sites are the thing to fix.
inline void diff_bytes(const char* what, const std::vector<uint8_t>& a,
                       const std::vector<uint8_t>& b) {
    const size_t n = a.size() < b.size() ? a.size() : b.size();
    for (size_t i = 0; i < n; ++i) {
        if (a[i] != b[i]) {
            printf("        %s first diff at offset 0x%zX: got=%02X want=%02X\n",
                   what, i, a[i], b[i]);
            return;
        }
    }
    if (a.size() != b.size()) {
        printf("        %s length differs: got=%zu want=%zu\n", what, a.size(),
               b.size());
    }
}

}  // namespace fceu11_golden

#endif  // FCEUX11_GOLDEN_COMMON_H
