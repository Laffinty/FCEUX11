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
// mapper_f05_rust.h -- the F05 family (27 / 36 / 41 / 46 / 51 / 53 / 57 / 170)
// on the Rust backend (P3 batch 1).
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//
// The Rust side (boards/f05.rs) owns the registers, the mapping decisions, the
// handler window installs and every savestate cell.  This bridge only wires the
// engine: the 13 write thunks, the 3 read thunks (36's latch, 57's hrd_flag,
// 170's reg | DB low bits), the MapperSpec fields (CHR KiB for mapper 27, and
// mapper 53's two pre-existing PRG chip probes via split_prg_chip / _pad2), the
// CartInfo Power/Reset pointers and the GameStateRestore trampoline.

#ifndef FCEUX11_MAPPER_F05_RUST_H
#define FCEUX11_MAPPER_F05_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// Shared entry point for the eight F05 boards.
void F05RustInit(CartInfo* info, uint32_t board);

/// Phase thunks installed on CartInfo / the engine globals.
void F05RustPower(void);
void F05RustReset(void);
void F05RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_F05_RUST_H
