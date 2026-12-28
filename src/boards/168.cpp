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
 */

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_f47_rust.h"       // P3 batch 1 F47: mapper 168 rust bridge

// P3 batch 1 F47: mapper 168 runs on the Rust backend (src/mapper_f47_rust.cpp,
// src/rust/crates/fceux11-mapper/src/boards/f47.rs).  The legacy statics,
// Sync/StateRestore and the handlers were deleted; the Mapper168Cart registry
// entry below is unchanged.
void Mapper168_Init(CartInfo *info) {
	fceu11::F47RustInit(info, 168);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper168Register{
    MapperEntry{168, "", &Mapper168_Init,
        [](Bus& bus) { return std::make_unique<Mapper168Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
