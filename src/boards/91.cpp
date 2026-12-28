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
 */
// P3 batch 1 (F15): mapper 91 runs on the Rust backend
// (src/mapper_f15_rust.cpp -> boards/f15.rs).

#include "mapinc_bus.h"
#include "../mapper_f15_rust.h"
#include "simple_carts.h"          // v1.8 Phase E.2 step 9.3

void Mapper91_Init(CartInfo *info) {
	fceu11::F15RustInit(info, 91);
}


// v1.8 Masonry Phase E.2 step 9.3: MapperEntryRegister for mapper 91
// (EARLY HUMMER/JY BOARD).  Cart subclass inherits MapperStrategyA (16-byte default body).
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper91Register{
    MapperEntry{91, "EARLY HUMMER/JY BOARD", &Mapper91_Init,
        [](Bus& bus) { return std::make_unique<Mapper91Cart>(bus); } }
};
}  // namespace
}  // namespace fceu11
