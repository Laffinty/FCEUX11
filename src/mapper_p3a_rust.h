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
// mapper_p3a_rust.h -- P3 batch 2 worker A (stable keys origF02 / origF06 /
// origF07) on the Rust backend.
//
// This header declares the phase thunks for the three families:
//
//   F02: boards 151, 166, 167, 206, 226, 233, 230, 244, 354 (+ UNIF 600)
//   F06: boards 175, 193, 221, 232, 234 (+ UNIF 601 / 602 / 603)
//   F07: board 604 (UNIF KS7013B)
//
// Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f02.rs / f06.rs / f07.rs.

#ifndef FCEUX11_MAPPER_P3A_RUST_H
#define FCEUX11_MAPPER_P3A_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// origF02 family entry point (board code selects the legacy Init body).
void F02RustInit(CartInfo* info, uint32_t board);
void F02RustPower(void);
void F02RustReset(void);
void F02RustStateRestore(int version);

/// origF06 family entry point (board code selects the legacy Init body).
void F06RustInit(CartInfo* info, uint32_t board);
void F06RustPower(void);
void F06RustReset(void);
void F06RustStateRestore(int version);

/// origF07 family entry point (board code selects the legacy Init body).
void F07RustInit(CartInfo* info, uint32_t board);
void F07RustPower(void);
void F07RustReset(void);
void F07RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3A_RUST_H
