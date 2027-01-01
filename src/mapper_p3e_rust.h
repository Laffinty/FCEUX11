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
// mapper_p3e_rust.h -- P3 batch 3 worker A family bridge (origH01: iNES 34 /
// 82 / 99 / 125 / 156 / 177 / 246 and UNIF KS7012 board code 630) on the Rust
// backend.
//
// One header / one translation unit (mapper_p3e_rust.cpp) covers the family;
// the Rust side lives in src/rust/crates/fceux11-mapper/src/boards/h01.rs.
// This header only declares the entry point the legacy board trampolines call
// and the phase thunks installed on CartInfo / the engine global.

#ifndef FCEUX11_MAPPER_P3E_RUST_H
#define FCEUX11_MAPPER_P3E_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for the origH01 family (board 34 / 82 / 99 / 125 / 156 / 177 /
/// 246 and the UNIF-only sentinel 630).
void P3ERustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void P3ERustPower(void);
void P3ERustReset(void);
void P3ERustClose(void);
void P3ERustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3E_RUST_H
