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
// P3 batch 1 (F15): mappers 33 and 48 run on the Rust backend
// (src/mapper_f15_rust.cpp -> boards/f15.rs).  The legacy statics and
// handlers that used to live here are gone; both Inits are trampolines.

#include "mapinc_bus.h"
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"
#include "../mapper_f15_rust.h"
#include "simple_carts.h"

void Mapper33_Init(CartInfo *info) {
	fceu11::F15RustInit(info, 33);
}

void Mapper48_Init(CartInfo *info) {
	fceu11::F15RustInit(info, 48);
}


namespace fceu11 {
namespace {
static MapperEntryRegister kMapper33Register{
    MapperEntry{33, "TENGEN RBI Baseball", &Mapper33_Init,
        [](Bus& bus) { return std::make_unique<Mapper33Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper48Register{
    MapperEntry{48, "Taito MMC3 variant", &Mapper48_Init,
        [](Bus& bus) { return std::make_unique<Mapper48Cart>(bus); }}
};
}  // namespace
} // namespace fceu11
