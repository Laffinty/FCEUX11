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
// mapper_rust_exec.cpp — the single plan executor (see the header for why).
//
// The op table this file implements is `plan.rs`'s: 13 kinds, numbered 1..13,
// frozen.  Kinds 9 and 10 exist in the table but are not implementable in one
// op (they need c/d or a memory pointer), so they are refused rather than
// approximated.  A family that needs a new capability adds an op kind there
// and a case here — never a private fork of this switch.

#include "mapper_rust_exec.h"

#include "boards/mapinc_bus.h"   // setprg*/setchr*/setmirror, CartBR/CartBW, FCEU_CheatAddRAM

namespace fceu11 {
namespace mapper_exec {

namespace {

// The engine's own handlers, which every family shares under id 0.
readfunc engine_read_handler() noexcept { return CartBR; }
writefunc engine_write_handler() noexcept { return CartBW; }

// Look a handler id up in a family's table.  Null when the family does not
// know it, which the caller turns into a hard error.
readfunc find_read(const Env& env, uint8_t id) noexcept {
    for (size_t i = 0; i < env.n_reads; ++i) {
        if (env.reads[i].id == id) return env.reads[i].fn;
    }
    return nullptr;
}

writefunc find_write(const Env& env, uint8_t id) noexcept {
    for (size_t i = 0; i < env.n_writes; ++i) {
        if (env.writes[i].id == id) return env.writes[i].fn;
    }
    return nullptr;
}

}  // namespace

bool apply_op(const PlanOp& op, const Env& env) noexcept {
    switch (op.kind) {
        case 1:  // SETPRG8
            setprg8(op.a, op.b);
            return true;
        case 2:  // SETPRG8R (aux = chip)
            setprg8r(op.aux, op.a, op.b);
            return true;
        case 3:  // SETPRG16
            setprg16(op.a, op.b);
            return true;
        case 4:  // SETPRG32
            setprg32(op.a, op.b);
            return true;
        case 5:  // SETCHR1
            setchr1(op.a, op.b);
            return true;
        case 6:  // SETCHR4
            setchr4(op.a, op.b);
            return true;
        case 7:  // SETCHR8
            setchr8(op.b);
            return true;
        case 8:  // SETMIRROR
            setmirror(op.a);
            return true;
        case 9:  // SETMIRRORW — c/d are not representable in one op yet.
            FCEU_PrintError("%s: SETMIRRORW is not implemented", env.tag);
            return false;
        case 10:  // SETNTAMEM — the memory pointer is not representable in one op.
            FCEU_PrintError("%s: SETNTAMEM is not implemented", env.tag);
            return false;
        case 11: {  // INSTALL_READ
            const readfunc fn = (op.aux == 0) ? engine_read_handler()
                                              : find_read(env, op.aux);
            if (!fn) {
                FCEU_PrintError("%s: unknown read handler id %u", env.tag,
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetReadHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), fn);
            return true;
        }
        case 12: {  // INSTALL_WRITE
            const writefunc fn = (op.aux == 0) ? engine_write_handler()
                                               : find_write(env, op.aux);
            if (!fn) {
                FCEU_PrintError("%s: unknown write handler id %u", env.tag,
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetWriteHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), fn);
            return true;
        }
        case 13:  // CHEAT_RAM (a = pages, b = addr)
            FCEU_CheatAddRAM(static_cast<int>(op.a), op.b, env.wram);
            return true;
        default:
            FCEU_PrintError("%s: unknown plan op kind %u", env.tag,
                            static_cast<unsigned>(op.kind));
            return false;
    }
}

void apply_plan(const Plan& plan, const Env& env) noexcept {
    if (env.last_plan_len) *env.last_plan_len = 0;
    if (env.last_plan_errors) *env.last_plan_errors = 0;

    // `len` is bounded by the Rust side: `Plan::push` refuses to overflow
    // rather than truncating, so it can never exceed the 16 slots of `ops`.
    const uint32_t n = plan.len;
    for (uint32_t i = 0; i < n; ++i) {
        if (!apply_op(plan.ops[i], env)) {
            if (env.last_plan_errors) ++*env.last_plan_errors;
            if (env.init_failed) *env.init_failed = true;
            return;
        }
        if (env.last_plan_len) ++*env.last_plan_len;
    }
}

}  // namespace mapper_exec
}  // namespace fceu11
