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
 * Many-in-one hacked mapper crap.
 *
 * Original BNROM is actually AxROM variations without mirroring control,
 * and haven't SRAM on-board, so it must be removed from here
 *
 * Difficult banking is what NINA board doing, most hacks for 34 mapper are
 * NINA hacks, so this is actually 34 mapper
 *
 */

#include "mapinc_bus.h"
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"

// P3 batch 3 worker A (origH01): mapper 34 runs on the Rust backend
// (src/mapper_p3e_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h01.rs).
// The legacy statics, register table and write handler that used to live
// here are gone; Mapper34_Init is a trampoline kept for the loader table.

#include "mapper_p3e_rust.h"

void Mapper34_Init(CartInfo *info) {
	fceu11::P3ERustInit(info, 34);
}

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper34Register{
    MapperEntry{34, "NINA-001", &Mapper34_Init,
        [](Bus& bus) { return std::make_unique<Mapper34Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
