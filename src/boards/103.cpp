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
 */
// P3 batch 2 worker C (origF21): mapper 103 runs on the Rust backend
// (src/rust/crates/fceux11-mapper/src/boards/f21.rs; bridge
// src/mapper_p3c_rust.cpp).  The legacy file statics, Sync and handlers that
// used to live here are gone; Init is a trampoline and the MapperEntryRegister
// row below stays untouched.

#include "mapinc_bus.h"
#include "mapper_p3c_rust.h"
#include "simple_carts.h"          // v1.8 Phase F

void Mapper103_Init(CartInfo *info) {
	fceu11::F21RustInit(info, 103);
}

// v1.8 Phase F: MapperEntryRegister.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper103Register{
    MapperEntry{103, "FDS DOKIDOKI FULL", &Mapper103_Init,
        [](Bus& bus) { return std::make_unique<Mapper103Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
