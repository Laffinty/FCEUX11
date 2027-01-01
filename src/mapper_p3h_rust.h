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
// mapper_p3h_rust.h -- P3 batch 3 worker D Rust-backed families
// (origH11: board 68; origH12: the 15 sachen iNES faces).
//
// The Rust side (boards/h11.rs, boards/h12.rs) owns every legacy StateRegs
// cell, the mapping plans, the write decisions and the reset/resync plans.
// This bridge only does the engine wiring: the CartInfo Power/Reset/Close
// pointers, the GameStateRestore trampoline, the handler table entries and
// the sachen read thunks (which read the Rust-owned cells and the CPU data
// bus, then return without calling back into Rust).

#ifndef FCEUX11_MAPPER_P3H_RUST_H
#define FCEUX11_MAPPER_P3H_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for origH11 (board 68) and origH12 (boards 133, 136, 137,
/// 138, 139, 141, 143, 145, 146, 147, 148, 149, 150, 160, 243).
void P3HRustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void P3HRustPower(void);
void P3HRustReset(void);
void P3HRustClose(void);
void P3HRustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3H_RUST_H
