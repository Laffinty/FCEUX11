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
// mapper_handler_table_test.cpp — addrlatch P1-c (D3): handler-id wiring.
//
// P1-c adds the handler ids for the addrlatch family (CartBROB + the four
// custom readers + the family's write handler) in their own 16+ segment. No
// board emits them yet, so this test drives the shared executor with a
// hand-built Env table and hand-built plans, exactly as the addrlatch bridge
// will in P2/P3.
//
// What it pins:
//   * the new constants reach C++ through the generated header (the test
//     uses the header spelling, never a literal 16..21);
//   * id 0 still selects the engine's CartBR / CartBW with no table at all;
//   * a known id in Env.reads / Env.writes is installed on the requested range;
//   * an unknown id is still a hard error: counted, sets the shared
//     init-failure flag, and leaves the range untouched;
//   * the read and write tables are separate: a write id used by InstallRead
//     (and a read id used by InstallWrite) is refused.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "types.h"
#include "fceu.h"
#include "core_api.h"   // fceu11::Initialize / Kill
#include "cart.h"       // CartBR / CartBW / CartBROB
#include "rust/fceux11_rust.h"
#include "mapper_rust_exec.h"

namespace {

int g_pass = 0;
int g_fail = 0;
int g_plan_len = 0;
int g_plan_errors = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
    }
}

uint8 ReadBmcd1038(uint32) { return 0xD1; }
uint8 ReadUnl43272(uint32) { return 0xD2; }
uint8 ReadM59(uint32) { return 0xD3; }
uint8 ReadM212(uint32) { return 0xD4; }
void WriteAddrLatch(uint32, uint8) {}

const fceu11::mapper_exec::ReadHandlerEntry kReads[] = {
    {FCEUX11_MAPPER_HANDLER_CART_BROB, CartBROB},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ, ReadBmcd1038},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ, ReadUnl43272},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ, ReadM59},
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ, ReadM212},
};

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
    {FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE, WriteAddrLatch},
};

fceu11::mapper_exec::Env make_env(bool with_tables) {
    fceu11::mapper_exec::Env env;
    env.tag = "handler table lock";
    if (with_tables) {
        env.reads = kReads;
        env.n_reads = sizeof(kReads) / sizeof(kReads[0]);
        env.writes = kWrites;
        env.n_writes = sizeof(kWrites) / sizeof(kWrites[0]);
    }
    env.last_plan_len = &g_plan_len;
    env.last_plan_errors = &g_plan_errors;
    return env;
}

void apply_install(uint8_t kind, uint8_t aux, uint32_t a, uint32_t b,
                   const fceu11::mapper_exec::Env& env) {
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    plan.len = 1;
    plan.ops[0].kind = kind;
    plan.ops[0].aux = aux;
    plan.ops[0].a = a;
    plan.ops[0].b = b;
    fceu11::mapper_exec::clear_init_failed();
    fceu11::mapper_exec::apply_plan(plan, env);
}

struct ReadCase {
    uint8_t  id;
    readfunc fn;
    uint32_t base;
    const char* name;
};

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper handler table lock (addrlatch P1-c) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- id 0 keeps its frozen meaning (engine handlers, no table) --------
    {
        const fceu11::mapper_exec::Env env = make_env(false);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_READ, FCEUX11_MAPPER_HANDLER_CART_BR,
                      0x6000, 0x601F, env);
        check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
              "InstallRead id 0 is applied with no family table");
        check(GetReadHandler(0x6000) == CartBR && GetReadHandler(0x601F) == CartBR,
              "id 0 still installs the engine CartBR");
        apply_install(FCEUX11_MAPPER_OP_INSTALL_WRITE, FCEUX11_MAPPER_HANDLER_CART_BW,
                      0x8000, 0x801F, env);
        check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
              "InstallWrite id 0 is applied with no family table");
        check(GetWriteHandler(0x8000) == CartBW && GetWriteHandler(0x801F) == CartBW,
              "id 0 still installs the engine CartBW");
    }

    // ---- the addrlatch reader ids dispatch through Env.reads --------------
    {
        const fceu11::mapper_exec::Env env = make_env(true);
        const ReadCase cases[] = {
            {FCEUX11_MAPPER_HANDLER_CART_BROB, CartBROB, 0x6100,
             "CartBROB (id 16)"},
            {FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ, ReadBmcd1038, 0x6120,
             "BMCD1038 read (id 17)"},
            {FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ, ReadUnl43272, 0x6140,
             "UNL43272 read (id 18)"},
            {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ, ReadM59, 0x6160,
             "mapper 59 read (id 19)"},
            {FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ, ReadM212, 0x6180,
             "mapper 212 read (id 20)"},
        };
        for (const ReadCase& c : cases) {
            apply_install(FCEUX11_MAPPER_OP_INSTALL_READ, c.id,
                          c.base, c.base + 0x1F, env);
            check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
                  "a known read id is applied, not refused");
            check(GetReadHandler(c.base) == c.fn &&
                      GetReadHandler(c.base + 0x1F) == c.fn,
                  c.name);
        }
    }

    // ---- the addrlatch write id dispatches through Env.writes ------------
    {
        const fceu11::mapper_exec::Env env = make_env(true);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_WRITE,
                      FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE,
                      0x8000, 0x801F, env);
        check(g_plan_errors == 0 && !fceu11::mapper_exec::init_failed(),
              "the addrlatch write id is applied, not refused");
        check(GetWriteHandler(0x8000) == WriteAddrLatch &&
                  GetWriteHandler(0x801F) == WriteAddrLatch,
              "addrlatch write (id 21) is installed on the requested range");
    }

    // ---- unknown ids are still a hard error -------------------------------
    {
        const fceu11::mapper_exec::Env env = make_env(true);
        const readfunc before_read = GetReadHandler(0x6200);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_READ, 99, 0x6200, 0x621F, env);
        check(g_plan_errors == 1, "an unknown read handler id is refused, not skipped");
        check(fceu11::mapper_exec::init_failed(),
              "an unknown read handler id sets the init-failure flag");
        check(GetReadHandler(0x6200) == before_read,
              "a refused read handler leaves the range untouched");

        const writefunc before_write = GetWriteHandler(0x8200);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_WRITE, 99, 0x8200, 0x821F, env);
        check(g_plan_errors == 1, "an unknown write handler id is refused, not skipped");
        check(fceu11::mapper_exec::init_failed(),
              "an unknown write handler id sets the init-failure flag");
        check(GetWriteHandler(0x8200) == before_write,
              "a refused write handler leaves the range untouched");
    }

    // ---- the read and write tables are separate ---------------------------
    {
        const fceu11::mapper_exec::Env env = make_env(true);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_READ,
                      FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE, 0x6300, 0x631F, env);
        check(g_plan_errors == 1,
              "a write handler id used by InstallRead is refused");
        check(fceu11::mapper_exec::init_failed(),
              "the cross-table read refusal sets the init-failure flag");

        apply_install(FCEUX11_MAPPER_OP_INSTALL_WRITE,
                      FCEUX11_MAPPER_HANDLER_CART_BROB, 0x8300, 0x831F, env);
        check(g_plan_errors == 1,
              "a read handler id used by InstallWrite is refused");
        check(fceu11::mapper_exec::init_failed(),
              "the cross-table write refusal sets the init-failure flag");
    }

    // ---- a known id absent from this family's table is refused ------------
    {
        const fceu11::mapper_exec::Env env = make_env(false);
        apply_install(FCEUX11_MAPPER_OP_INSTALL_READ,
                      FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ, 0x6400, 0x641F, env);
        check(g_plan_errors == 1,
              "an addrlatch id with no table entry is refused");
        check(fceu11::mapper_exec::init_failed(),
              "the missing-table refusal sets the init-failure flag");
    }
    fceu11::mapper_exec::clear_init_failed();

    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
