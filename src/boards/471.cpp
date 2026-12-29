/* FCEUmm - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2024 negativeExponent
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

/* NES 2.0 Mapper 471 denotes the Impact Soft IM1 circuit board, used for
 * Haratyler (without HG or MP) and Haraforce. It is basically INES Mapper 201
 * with the addition of a scanline IRQ.*/

// P3 batch 2 pilot (origF41): mapper 471 runs on the Rust backend
// (src/mapper_f41_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f41.rs).
// The legacy latch, Sync, Write, Reset, Power, StateRestore and HBHook that
// used to live here are gone; Mapper471_Init is a trampoline kept for the
// loader table (ines_bmap.h) and the MapperEntryRegister below.

#include "mapinc_bus.h"
#include "simple_carts.h"          // Mapper471Cart full type for the factory
#include "mapper_f41_rust.h"       // P3 batch 2 pilot: mapper 471 rust bridge

void Mapper471_Init(CartInfo *info) {
	fceu11::F41RustInit(info, 471);
}


// v2.0.5 A8: MapperEntryRegister for NES 2.0 mapper 471 (Impact Soft IM1).
// Cart subclass inherits MapperStrategyA (16-byte default body); the board's
// whole state is the 4-byte latch registered as "LATC" by the Rust bridge.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper471Register{
    MapperEntry{471, "Impact Soft IM1", &Mapper471_Init,
        [](Bus& bus) { return std::make_unique<Mapper471Cart>(bus); } }
};
}  // namespace
}  // namespace fceu11
