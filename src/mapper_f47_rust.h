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
// mapper_f47_rust.h -- mapper 168 (F47, P3 batch 1) on the Rust backend.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
// The Rust side (boards/f47.rs) owns the register, the CRAM cell and the
// mapping decisions.  This bridge only does the engine wiring: the two
// write-handler thunks (ids 143 / 144), the ex-state cell registration, the
// two phase thunks (Power, StateRestore) and the Init-phase begin call.

#ifndef FCEUX11_MAPPER_F47_RUST_H
#define FCEUX11_MAPPER_F47_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Shared entry point for mapper 168 (iNES 168).
void F47RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine globals.
void F47RustPower(void);
void F47RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F47_RUST_H
