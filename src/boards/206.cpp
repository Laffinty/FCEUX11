/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2002 Xodnizel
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

// P3 batch 2 worker A (origF02): mapper 206 runs on the Rust backend
// (src/mapper_p3a_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f02.rs).
// The legacy statics, StateRegs and handler that used to live here are gone;
// Mapper206_Init is a trampoline kept for the loader table and the
// registration block is untouched.

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase E.2 step 9.6
#include "mapper_p3a_rust.h"

void Mapper206_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 206);
}

// v1.8 Masonry Phase E.2 step 9.6: MapperEntryRegister for mapper 206
// (Namco 108 variant / DxROM).
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper206Register{
    MapperEntry{206, "Namco 108 variant", &Mapper206_Init,
        [](Bus& bus) { return std::make_unique<Mapper206Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
