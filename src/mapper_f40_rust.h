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
// mapper_f40_rust.h -- mapper 222 (origF40, current generator F37) on the
// Rust backend (P3 batch 2 pilot).
//
// The Rust side (boards/f40.rs) owns the five legacy StateRegs cells, the
// mapping decisions, the $F000 scanline branch, the HBlank IRQ counter and
// the 16-byte snapshot body.  This bridge only does the engine wiring: the
// CartInfo Power pointer, the GameStateRestore trampoline, the GameHBIRQHook
// HBlank thunk and the handler table entry (225 write thunk).

#ifndef FCEUX11_MAPPER_F40_RUST_H
#define FCEUX11_MAPPER_F40_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for mapper 222.
void F40RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void F40RustPower(void);
void F40RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F40_RUST_H
