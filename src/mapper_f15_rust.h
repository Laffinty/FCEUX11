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
// mapper_f15_rust.h -- mapper family F15 (33 / 48 / 91 / 116 + UNIF SL12) on
// the Rust backend (P3 batch 1).
//
// The Rust side (boards/f15.rs) owns the registers, the mapping decisions,
// the HBlank IRQ counters and the ex-state cells.  This bridge only does the
// engine wiring: the HBlank hook for 48 / 91 / 116 (mapper 33 has none), the
// six write thunks, the CartInfo Power pointer and the GameStateRestore
// trampoline.  There is no custom read handler (all reads are CartBR).

#ifndef FCEUX11_MAPPER_F15_RUST_H
#define FCEUX11_MAPPER_F15_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Shared entry point for boards 33 / 48 / 91 / 116 (and UNIF SL12 via 116).
void F15RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine globals.
void F15RustPower(void);
void F15RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F15_RUST_H
