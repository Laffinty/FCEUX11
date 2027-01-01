/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2009 CaH4e3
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
 *
 * Wario Land II (Kirby hack)
 */

// P3 batch 3 worker B (origH02): mapper 35 runs on the Rust backend
// (src/mapper_p3f_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h02.rs).
// The legacy statics, StateRegs and handlers that used to live here are gone;
// UNLSC127_Init is a trampoline kept for the loader table.

#include "mapinc_bus.h"
#include "../ppu.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3f_rust.h"

void UNLSC127_Init(CartInfo *info) {
	fceu11::P3FRustInit(info, 35);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper35Register{
    MapperEntry{35, "Wario Land 2", &UNLSC127_Init,
        [](Bus& bus) { return std::make_unique<Mapper35Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
