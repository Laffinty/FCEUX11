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
 *
 */
// P3 batch 2 worker C (origF19): mapper 181 / 185 run on the Rust backend
// (src/rust/crates/fceux11-mapper/src/boards/f19.rs; bridge
// src/mapper_p3c_rust.cpp).  The legacy file statics, Sync and handlers that
// used to live here are gone; both Init functions are trampolines and the two
// MapperEntryRegister rows below stay untouched.

#include "mapinc_bus.h"
#include "mapper_p3c_rust.h"
#include "simple_carts.h"          // v1.8 Phase F

void Mapper185_Init(CartInfo *info) {
	fceu11::F19RustInit(info, 185);
}

void Mapper181_Init(CartInfo *info) {
	fceu11::F19RustInit(info, 181);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper181Register{
    MapperEntry{181, "", &Mapper181_Init,
        [](Bus& bus) { return std::make_unique<Mapper181Cart>(bus); }}
};
static MapperEntryRegister kMapper185Register{
    MapperEntry{185, "", &Mapper185_Init,
        [](Bus& bus) { return std::make_unique<Mapper185Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
