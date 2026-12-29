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
// mapper_p3b_rust.h -- P3 batch 2 worker B: origF11 (boards 28 / 132 / 172 /
// 173 / 216 / 225 / 255 / 228, current generator F09), origF12 (boards 31 /
// 235 / 605 (UNIF 8157) / 606 (UNIF 70in1) / 607 (UNIF 70in1B), current
// generator F10) and origF14 (boards 117 / 183 / 608 (UNIF TF1201), current
// generator F12) on the Rust backend.
//
// One bridge translation unit, three independent contexts (one per family)
// because the three families are independent and never run at the same time.
// Each family has its own BridgeState, handler tables, cell pointers and
// phase thunks.

#ifndef FCEUX11_MAPPER_P3B_RUST_H
#define FCEUX11_MAPPER_P3B_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// origF11 (current F09): boards 28/132/172/173/216/225/255/228.
void F11RustInit(CartInfo* info, uint32_t board);
void F11RustPower(void);
void F11RustReset(void);
void F11RustStateRestore(int version);

/// origF12 (current F10): boards 31/235/605/606/607.
void F12RustInit(CartInfo* info, uint32_t board);
void F12RustPower(void);
void F12RustReset(void);
void F12RustStateRestore(int version);

/// origF14 (current F12): boards 117/183/608 (UNIF TF1201).
void F14RustInit(CartInfo* info, uint32_t board);
void F14RustPower(void);
void F14RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3B_RUST_H
