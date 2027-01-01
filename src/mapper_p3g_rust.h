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
// mapper_p3g_rust.h -- P3 batch 3 worker C family bridges (origH06 / origH07
// / origH08 / origH09 / origH10) on the Rust backend.
//
// One header / one translation unit (mapper_p3g_rust.cpp) covers the five
// worker C families; each family keeps its own Rust state machine inside the
// shared context and its handler ids live in the single kReads / kWrites pair.
// This header only declares the entry points the legacy board trampolines
// call and the phase thunks installed on CartInfo.

#ifndef FCEUX11_MAPPER_P3G_RUST_H
#define FCEUX11_MAPPER_P3G_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// origH06: UNIF-only KS7037 (src/boards/ks7037.cpp, board code 633) and
/// LH10 (same file, board code 634).
/// origH07: iNES 257 (src/boards/pec-586.cpp).
/// origH08: iNES 190 (src/boards/190.cpp).
/// origH09: iNES 32 (src/boards/32.cpp).
/// origH10: iNES 186 (src/boards/186.cpp).
void P3GRustInit(CartInfo* info, uint32_t board);
void P3GRustPower(void);
void P3GRustClose(void);
void P3GRustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3G_RUST_H
