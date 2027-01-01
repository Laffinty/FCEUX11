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
// mapper_p3f_rust.h -- P3 batch 3 worker B Rust-backed families
// (origH02: boards 35 / 631; origH03: boards 15 / 632;
//  origH04: boards 162 / 163 / 164; origH05: board 112).
//
// The Rust side (boards/h02.rs .. boards/h05.rs) owns every legacy StateRegs
// cell, the mapping plans, the write / event decisions and the reset /
// resync plans.  This bridge only does the engine wiring: the CartInfo
// Power / Reset / Close pointers, the GameStateRestore trampoline, the HBlank
// hook, the handler table entries and the three read thunks (SC-127's
// constant protection byte, SSS-NROM-256's self-test read and mapper 163's
// ReadLow), which read the Rust-owned cells exactly like the legacy bodies.

#ifndef FCEUX11_MAPPER_P3F_RUST_H
#define FCEUX11_MAPPER_P3F_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for the four origH02..origH05 families.
void P3FRustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void P3FRustPower(void);
void P3FRustReset(void);
void P3FRustClose(void);
void P3FRustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3F_RUST_H
