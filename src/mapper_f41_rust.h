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
// mapper_f41_rust.h -- mapper 471 (origF41, current generator F38) on the
// Rust backend (P3 batch 2 pilot).
//
// The Rust side (boards/f41.rs) owns the 4-byte LATC latch cell, the mapping
// decisions, the reset latch clear, the HBlank IRQ line and the 16-byte
// snapshot body.  This bridge only does the engine wiring: the CartInfo
// Power/Reset pointers, the GameStateRestore trampoline, the GameHBIRQHook
// HBlank thunk and the handler table entry (226 write thunk).

#ifndef FCEUX11_MAPPER_F41_RUST_H
#define FCEUX11_MAPPER_F41_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for mapper 471.
void F41RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void F41RustPower(void);
void F41RustReset(void);
void F41RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F41_RUST_H
