/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2012 CaH4e3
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
 * Taito X1-017 board, battery backed
 *
 */

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase E.2 step 9.3

// P3 batch 3 worker A (origH01): mapper 82 runs on the Rust backend
// (src/mapper_p3e_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h01.rs).
// The legacy statics, register table and write handler that used to live
// here are gone; Mapper82_Init is a trampoline kept for the loader table.

#include "mapper_p3e_rust.h"

void Mapper82_Init(CartInfo *info) {
	fceu11::P3ERustInit(info, 82);
}

// v1.8 Masonry Phase E.2 step 9.3: MapperEntryRegister for mapper 82
// (TAITO X1-017).  Cart subclass inherits MapperStrategyA (16-byte default body).
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper82Register{
    MapperEntry{82, "TAITO X1-017", &Mapper82_Init,
        [](Bus& bus) { return std::make_unique<Mapper82Cart>(bus); } }
};
}  // namespace
}  // namespace fceu11
