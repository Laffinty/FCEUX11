/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2005 CaH4e3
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

// P3 batch 2 worker A (origF02): mappers 166 / 167 run on the Rust backend
// (src/mapper_p3a_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f02.rs).
// The legacy statics, StateRegs and write handler that used to live here are
// gone; Mapper166_Init / Mapper167_Init are trampolines kept for the loader
// table and the registration block is untouched.

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3a_rust.h"

void Mapper166_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 166);
}

void Mapper167_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 167);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper166Register{
    MapperEntry{166, "SUBOR Rev. A", &Mapper166_Init,
        [](Bus& bus) { return std::make_unique<Mapper166Cart>(bus); }}
};
static MapperEntryRegister kMapper167Register{
    MapperEntry{167, "SUBOR Rev. B", &Mapper167_Init,
        [](Bus& bus) { return std::make_unique<Mapper167Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
