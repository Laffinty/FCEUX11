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
// mapper_p3d_rust.h -- P3 batch 2 worker D Rust-backed UNIF-only families
// (origF03: boards 617..=624; origF04: boards 625..=629).
//
// The Rust side (boards/f03.rs, boards/f04.rs) owns every legacy StateRegs cell, the mapping
// plans, the write decisions and the reset/resync plans.  This bridge only
// does the engine wiring: the CartInfo Power/Reset pointers, the
// GameStateRestore trampoline, the handler table entries and the EH8813A read
// thunk (which reads the Rust-owned ADRL/HWMO cells and forwards to CartBR).

#ifndef FCEUX11_MAPPER_P3D_RUST_H
#define FCEUX11_MAPPER_P3D_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for the UNIF-only family origF03 (board codes 617..=624).
void P3DRustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void P3DRustPower(void);
void P3DRustReset(void);
void P3DRustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3D_RUST_H
