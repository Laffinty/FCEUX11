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
// mapper_unif_table_test.cpp -- P1-5a: the UNIF board table, end to end.
//
// Before P1-5 the UNIF board-name knowledge lived in two places that nothing
// compared: the C++ loader table (src/unif_bmap.h, name -> Init) and the Rust
// hardware-flags table (fceux11-formats::unif, name -> flags).  P1-5 adds the
// board code (the iNES number or the UNIF-only sentinel the Init registers
// under) to the Rust table, so Rust owns name -> {flags, board code}.
//
// What this gate pins (G19 / G20):
//
//   * every one of the 158 C++ names resolves through the Rust lookup
//     (the Rust table is the complete name set, not a subset);
//   * the two Rust queries agree on the flags of every board;
//   * for every Rust-covered board (board_code >= 0) the registry entry its
//     Init resolves to carries the SAME mapper number -- this is the
//     sentinel-consistency lock (a board code 317 vs 318 transposition or a
//     sentinel changed on one side only turns this red);
//   * the Rust coverage count is frozen at 66 (the P0 face count: 158 UNIF
//     names = 66 Rust + 92 legacy).  It may only grow: a migration updates
//     this number and the Rust table in the same change;
//   * a sentinel board code is NOT an iNES mapper number (find_mapper must
//     still refuse it);
//   * an unknown name misses on both queries.

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "cart.h"
#include "unif.h"                 // most UNIF Init declarations
#include "ines.h"                 // the remaining Init declarations (Mapper226 / 90 / ...)
#include "boards/registry.h"      // find_mapper / find_mapper_by_init
#include "rust/fceux11_rust.h"    // fceux11_rust_unif_lookup_board

// Mirror of the loader's own typedef (unif_load.cpp) so the real table can be
// included and walked here: the gate must look at the SAME table the loader
// uses, not a copy.
typedef struct {
    const char *name;
    void (*init)(CartInfo *);
} BMAPPING;
#include "unif_bmap.h"

// The Rust side pins the same offsets (formats/unif.rs test_board_info_layout_is_pinned).
static_assert(offsetof(UnifBoardInfo, name) == 0, "UnifBoardInfo::name offset");
static_assert(offsetof(UnifBoardInfo, flags) == 8, "UnifBoardInfo::flags offset");
static_assert(offsetof(UnifBoardInfo, board_code) == 12, "UnifBoardInfo::board_code offset");
static_assert(sizeof(UnifBoardInfo) == 16, "UnifBoardInfo size");

namespace {

int g_fail = 0;

void check(bool ok, const char* what) {
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        ++g_fail;
    }
}

}  // namespace

int main() {
    std::printf("=== UNIF board table: Rust name -> board code lock (P1-5a) ===\n");

    int total = 0;
    int covered = 0;
    int legacy = 0;
    int flags_mismatch = 0;
    int missing_in_rust = 0;
    int matched = 0;
    int unregistered_covered = 0;
    int code_mismatch = 0;

    for (int i = 0; bmap[i].name != nullptr; ++i) {
        const char* name = bmap[i].name;
        ++total;
        const UnifBoardInfo* info = fceux11_rust_unif_lookup_board(name);
        if (!info) {
            std::printf("  missing in Rust table: %s\n", name);
            ++missing_in_rust;
            continue;
        }
        if (fceux11_rust_unif_board_flags(name) != info->flags) {
            ++flags_mismatch;
            std::printf("  flags disagree for %s: lookup %d vs flags query %d\n",
                        name, static_cast<int>(info->flags),
                        fceux11_rust_unif_board_flags(name));
        }
        if (info->board_code >= 0) {
            ++covered;
            const fceu11::MapperEntry* entry =
                fceu11::find_mapper_by_init(bmap[i].init);
            if (!entry) {
                // 22 of the 66 are the external MMC3-derived UNIF-only boards
                // (411120-C, KOF97, ...): their Init lives only in
                // src/unif_bmap.h and was never registered by number, so the
                // registry has nothing to compare -- their board code is the
                // sentinel / iNES number the Init trampoline passes, which
                // the Rust table + gen_unif_board_codes.py derive from source.
                ++unregistered_covered;
            } else {
                ++matched;
                if (entry->mapper_number !=
                    static_cast<uint32_t>(info->board_code)) {
                    ++code_mismatch;
                    std::printf("  board code mismatch for %s: Rust %d vs registry %u\n",
                                name, static_cast<int>(info->board_code),
                                static_cast<unsigned>(entry->mapper_number));
                }
            }
        } else {
            ++legacy;
        }
    }

    check(total == 158, "the C++ UNIF table has 158 named boards");
    check(missing_in_rust == 0,
          "every C++ UNIF board name exists in the Rust table");
    check(flags_mismatch == 0,
          "the Rust lookup flags and the flags query agree for every board");
    check(code_mismatch == 0,
          "every registered Rust-covered board code equals its registry number");
    check(matched == 45 && unregistered_covered == 24,
          "45 Rust-covered names resolve through the registry and 24 are the "
          "external UNIF-only boards that were never registered by number");
    // G20: the frozen coverage count.  Raise it deliberately when a UNIF board
    // migrates to Rust (the Rust table entry changes in the same commit);
    // never lower it.
    check(covered == 69, "UNIF Rust coverage is the frozen 69 (69 Rust + 89 legacy)");
    check(legacy == 89, "the remaining 89 UNIF boards are legacy");
    check(covered + legacy == total, "every board is either Rust-covered or legacy");

    // A sentinel board code is a UNIF-only identity, not an iNES mapper number.
    {
        const UnifBoardInfo* kof97 = fceux11_rust_unif_lookup_board("KOF97");
        check(kof97 != nullptr && kof97->board_code == 317,
              "KOF97 carries the 317 sentinel board code");
        check(fceu11::find_mapper(317) == nullptr,
              "a sentinel board code is not registered as an iNES mapper number");
        const UnifBoardInfo* nrom = fceux11_rust_unif_lookup_board("NROM");
        check(nrom != nullptr && nrom->board_code == 0,
              "NROM carries board code 0");
        const UnifBoardInfo* unrom = fceux11_rust_unif_lookup_board("UNROM");
        check(unrom != nullptr && unrom->board_code == 2,
              "UNROM carries board code 2");
    }

    // An unknown name misses on both queries.
    check(fceux11_rust_unif_lookup_board("NO-SUCH-UNIF-BOARD") == nullptr,
          "an unknown UNIF name has no Rust table entry");
    check(fceux11_rust_unif_board_flags("NO-SUCH-UNIF-BOARD") == -1,
          "an unknown UNIF name answers flags -1");

    std::printf("total %d, rust-covered %d, legacy %d\n", total, covered, legacy);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
