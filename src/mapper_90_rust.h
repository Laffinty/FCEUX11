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
// mapper_90_rust.h -- mapper 90 (HUMMER/JY BOARD, UNIF TEK90) on the Rust
// backend (P2-1).
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
// P2-0 D3 = A: only mapper 90 is migrated; mapper 209 / 211 stay on the
// legacy implementation in src/boards/90.cpp.  The legacy file keeps its
// shared statics and functions for 209 / 211; Mapper90_Init becomes a
// trampoline into M90RustInit.
//
// The Rust side (boards/m90.rs) owns the registers, the mapping decisions
// and the 18 savestate cells.  This bridge only does the engine wiring: the
// hook registration, the 8 write thunks, the M90TekRead reader, the
// CartInfo Power/Reset pointers and the GameStateRestore trampoline.

#ifndef FCEUX11_MAPPER_90_RUST_H
#define FCEUX11_MAPPER_90_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Shared entry point for mapper 90 (iNES 90 and UNIF TEK90).
void M90RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine globals.
void M90RustPower(void);
void M90RustReset(void);
void M90RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_90_RUST_H
