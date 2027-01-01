/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2007 CaH4e3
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
 * FDS Conversion
 *
 */

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase F

// P3 batch 3 worker A (origH01): mapper 125 (FDS LH32) runs on the Rust backend
// (src/mapper_p3e_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h01.rs).
// The legacy statics, register table and write handler that used to live
// here are gone; LH32_Init is a trampoline kept for the loader table.

#include "mapper_p3e_rust.h"

void LH32_Init(CartInfo *info) {
	fceu11::P3ERustInit(info, 125);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper125Register{
    MapperEntry{125, "FDS LH32", &LH32_Init,
        [](Bus& bus) { return std::make_unique<Mapper125Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
