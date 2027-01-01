/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2006 CaH4e3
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

// P3 batch 3 worker B (origH03): mapper 15 runs on the Rust backend
// (src/mapper_p3f_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h03.rs).
// The legacy statics, StateRegs and handlers that used to live here are gone;
// Mapper15_Init is a trampoline kept for the loader table.

#include "mapinc_bus.h"
#include "mapper_p3f_rust.h"

void Mapper15_Init(CartInfo *info) {
	fceu11::P3FRustInit(info, 15);
}

#include "simple_carts.h"
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper15Register{
    MapperEntry{15, "100-in-1", &Mapper15_Init,
        [](Bus& bus) { return std::make_unique<Mapper15Cart>(bus); }}
};
}  // namespace
} // namespace fceu11
