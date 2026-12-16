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
// mapper_init_failure_test.cpp — mapper Rust P2: the failure contract.
//
// Two properties, and until P2 neither had a test:
//
//   1. **A Rust board init failure must fail the load.** Both loaders turn
//      `fceu11::mapper_init_failed()` into a load error
//      (`src/ines_init.cpp`, `src/unif_load.cpp`), and since P2 both Rust
//      families report through that one flag — the latch family's own flag
//      used to be written and never read, so a failed latch init left a
//      half-initialised cartridge running.
//
//   2. **A failed load must not poison the next one (R23).** The flag used to
//      be cleared only by `NROM_Init`, so any other board left it set and the
//      next load — of any board — was rejected. P2 clears it at the entry of
//      each loader instead, which covers boards that never call a Rust init.
//
// The failure is injected through `FCEUX11_TEST_MAPPER_INIT_FAIL`, which arms
// a probe that fires **once per board per process** (`mapper_rust_exec.cpp`).
// That is what lets one process assert both halves: the injected load must
// fail, and the very next load — same process, no `Kill()` in between — must
// succeed.

#include <cstdio>
#include <cstdlib>
#include <string>

#include "types.h"
#include "fceu.h"
#include "driver.h"
#include "cart.h"
#include "cart_class.h"
#include "ines.h"
#include "sound.h"
#include "mapper0_rust.h"   // fceu11::mapper_init_failed()

#include "golden_common.h"

using namespace fceu11_golden;

namespace {

Gate g_gate;

// A board whose Rust init the probe will fail, and the family it belongs to.
struct Case {
    const char* rom;
    const char* what;
};

const Case kCases[] = {
    {"fixtures/mapper_nrom.nes", "mapper 0 (NROM)"},
    {"fixtures/mapper_uxrom.nes", "mapper 2 (UNROM, datalatch family)"},
    {"fixtures/mapper_mapper58.nes", "mapper 58 (BMCGK192, addrlatch family)"},
};

void check(bool ok, const char* what) {
    if (ok) {
        ++g_gate.pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_gate.fail;
        printf("      FAIL: %s\n", what);
    }
}

void arm_probe() {
#ifdef _WIN32
    _putenv_s("FCEUX11_TEST_MAPPER_INIT_FAIL", "1");
#else
    setenv("FCEUX11_TEST_MAPPER_INIT_FAIL", "1", 1);
#endif
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper Rust init-failure contract (P2) ===\n\n");

    arm_probe();

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }
    // The engine's error channel on stdout: a rejected load is otherwise only
    // visible as "did not load", which says nothing about why.
    headless_setup(true);

    for (const Case& c : kCases) {
        printf("[%s]\n", c.what);

        // 1) The probe fires for this board: the load must fail, and the flag
        //    the loaders consult must be the one that was set.
        FCEUGI* gi = fceu11::LoadGame(c.rom, 1, true);
        check(gi == nullptr, "an injected Rust init failure fails the load");
        check(fceu11::mapper_init_failed(), "the shared init-failure flag is set");

        // 2) The probe is spent now, and the loader cleared the flag on entry:
        //    the very next load must succeed. This is the R23 regression.
        gi = fceu11::LoadGame(c.rom, 1, true);
        check(gi != nullptr,
              "the load right after a failed one succeeds (R23: no poisoning)");
        check(!fceu11::mapper_init_failed(),
              "a successful load leaves the flag clear");

        if (gi) fceu11::CloseGame();
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
