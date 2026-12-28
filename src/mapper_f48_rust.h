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
// mapper_f48_rust.h -- mapper 188 (karaoke, F48) on the Rust backend (P3
// batch 1).
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
// The Rust side (boards/f48.rs) owns the latche register, the $8000 PRG16
// sync decision and the 1-byte "LATC" savestate cell.  This bridge only does
// the engine wiring: the CartInfo Power pointer, the GameStateRestore
// trampoline, the two handler table entries (145 write thunk, 146 ExtDev
// read returning 3) and the ROM_size -> spec.prg_banks_16k hand-off.

#ifndef FCEUX11_MAPPER_F48_RUST_H
#define FCEUX11_MAPPER_F48_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Entry point for mapper 188.
void F48RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine global.
void F48RustPower(void);
void F48RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F48_RUST_H
