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
// mapper_rust_exec.h — the ONE plan executor every Rust mapper runs through.
//
// Plan: docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md (§四 P1)
//
// Before P1 each family carried its own copy of `apply_op` / `apply_plan`
// (src/mapper0_rust.cpp and src/mapper_latch_rust.cpp).  The two copies were
// textually identical except for one thing — which write-handler ids the
// family accepts — so the duplication bought nothing and was certain to drift
// the first time the op table grew.  P1 collapses them into this one.
//
// What deliberately stays OUT of this file:
//   * which handler ids a family knows — the Env's tables own that;
//   * where the failure flags live — each bridge passes its own storage, so
//     P1 does not change which failures the loaders can see (that is P2);
//   * the bank-mask math, which is still the engine's (Bus::setprg* / setchr*).
//
// The two rules the executor exists to enforce are unchanged:
//   * Rust decides, C++ executes — every op lands on the same Bus entry points
//     the legacy code uses.
//   * An unknown op kind or handler id is a hard error, never a skipped item.

#ifndef FCEUX11_MAPPER_RUST_EXEC_H
#define FCEUX11_MAPPER_RUST_EXEC_H

#include <cstddef>
#include <cstdint>

#include "types.h"               // readfunc / writefunc
#include "rust/fceux11_rust.h"   // Plan / PlanOp

namespace fceu11 {
namespace mapper_exec {

// One handler a family adds on top of the engine's own (id 0 = CartBR / CartBW).
struct ReadHandlerEntry {
    uint8_t  id;
    readfunc fn;
};

struct WriteHandlerEntry {
    uint8_t   id;
    writefunc fn;
};

// Everything the executor needs that is family-specific.
struct Env {
    // Error-message prefix, without the colon: "mapper0 rust",
    // "mapper latch rust", ...
    const char* tag = "";

    // The WRAM buffer the CheatRam op hands to FCEU_CheatAddRAM and the
    // memory source id 0 (MEM_WRAM) resolves to.
    uint8_t* wram = nullptr;

    // The per-context state-cell table (P1-4).  Memory source id 1+k resolves
    // to cell k's bytes; the buffer-taking ops (10 / 13 / 22 / 23) refuse an
    // id the table does not cover.  Null / 0 when the family reports none.
    const MapperCell* cells = nullptr;
    uint32_t cell_count = 0;

    // Handlers this family adds beyond id 0.  A null table means "id 0 only",
    // which is exactly what mapper 0 wants.
    const ReadHandlerEntry*  reads    = nullptr;
    size_t                   n_reads  = 0;
    const WriteHandlerEntry* writes   = nullptr;
    size_t                   n_writes = 0;

    // Diagnostics for the phase lock.  These stay per-family: only mapper 0
    // exposes them, and nothing about the load contract depends on them.
    // A null pointer is tolerated and simply not recorded.
    int* last_plan_len    = nullptr;
    int* last_plan_errors = nullptr;
};

// ---------------------------------------------------------------------------
// The one init-failure flag (P2)
// ---------------------------------------------------------------------------
//
// Every Rust board path reports through this single flag, and both loaders
// turn it into a load failure (`src/ines_init.cpp`, `src/unif_load.cpp`).
// It used to be two flags — mapper 0's was the one the loaders read and the
// latch family's was never read at all, so a latch init failure left a
// half-initialised cartridge running.
//
// ⚠️ The flag is cleared at the ENTRY of each loader, before any board init
// runs (`iNES_Init` / `InitializeBoard`). That is what keeps a failed load
// from poisoning the next one (R23): clearing it inside each board init would
// not cover a later load of a board that never calls a Rust init at all.
bool init_failed() noexcept;
void clear_init_failed() noexcept;
void set_init_failed() noexcept;

// Test probe: make the next Rust board init for `board` fail, once per board
// per process. Armed by `FCEUX11_TEST_MAPPER_INIT_FAIL` (any non-empty value
// other than "0"). Without it this returns false and nothing else changes.
//
// It fires exactly once per board so one test process can assert both halves
// of the contract: the injected failure must fail the load, and the load right
// after it must succeed.
bool test_inject_init_failure(uint32_t board) noexcept;

// Register the shared one-byte dipswitch as the "DIPSW" savestate chunk.
//
// The addrlatch family owns one such byte (mapper 60's BMCD1038 read handler
// reads it; UNIF 43272 registers it but never reads it — a legacy quirk that
// is reproduced verbatim).  Rust owns the byte and hands out its address
// through MapperInit::dipswitch_ptr, so this helper only has to give the
// address to the engine's state table.
//
// A null pointer is ignored: AddExState refuses a null address as well, and
// a board without a dipswitch must not grow an empty chunk.
void register_dipswitch_state(uint8_t* dipswitch) noexcept;

// Apply one op.  Returns false on anything it does not recognise — a refused
// op is never skipped, because the bus would end up in a state no mapper
// asked for.
bool apply_op(const PlanOp& op, const Env& env) noexcept;

// Apply a whole plan, stopping at the first op it cannot apply.
void apply_plan(const Plan& plan, const Env& env) noexcept;

}  // namespace mapper_exec
}  // namespace fceu11

#endif  // FCEUX11_MAPPER_RUST_EXEC_H
