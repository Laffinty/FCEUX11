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
// mapper_f01_rust.h -- mapper family F01 (62 / 71 / 72 / 75 / 79 / 88+154 /
// 108 / 120) on the Rust backend (P3 batch 1).
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P3).
// The Rust side (boards/f01.rs) owns the registers, the mapping decisions and
// the legacy ex-state cells.  This bridge only does the engine wiring: the 8
// write thunks (one per board, preallocated handler ids 113..=120), the
// CartInfo Power/Reset pointers and the GameStateRestore trampoline.  Every
// read window of the family is the engine CartBR (id 0), so there is no read
// handler table here.

#ifndef FCEUX11_MAPPER_F01_RUST_H
#define FCEUX11_MAPPER_F01_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Shared entry point for family F01; `board` selects the board profile
/// (62, 71, 72, 75, 79, 88, 154, 108 or 120).
void F01RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine globals.
void F01RustPower(void);
void F01RustReset(void);
void F01RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F01_RUST_H
