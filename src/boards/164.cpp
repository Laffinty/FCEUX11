/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2002 Xodnizel 2006 CaH4e3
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
 * It seems that 162/163/164 mappers are the same mapper with just different
 * mapper modes enabled or disabled in software or hardware, need more nanjing
 * carts
 */

// P3 batch 3 worker B (origH04): mappers 162/163/164 run on the Rust backend
// (src/mapper_p3f_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h04.rs;
// UNIF FS304 shares UNLFS304_Init with mapper 162 and therefore carries board
// code 162).  The legacy statics, StateRegs and handlers that used to live
// here are gone; the three Init symbols are trampolines kept for the loader
// tables.

#include "mapinc_bus.h"
#include "../ppu.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3f_rust.h"

void Mapper164_Init(CartInfo *info) {
	fceu11::P3FRustInit(info, 164);
}

void Mapper163_Init(CartInfo *info) {
	fceu11::P3FRustInit(info, 163);
}

void UNLFS304_Init(CartInfo *info) {
	fceu11::P3FRustInit(info, 162);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper162Register{
    MapperEntry{162, "", &UNLFS304_Init,
        [](Bus& bus) { return std::make_unique<Mapper162Cart>(bus); }}
};
static MapperEntryRegister kMapper163Register{
    MapperEntry{163, "", &Mapper163_Init,
        [](Bus& bus) { return std::make_unique<Mapper163Cart>(bus); }}
};
static MapperEntryRegister kMapper164Register{
    MapperEntry{164, "", &Mapper164_Init,
        [](Bus& bus) { return std::make_unique<Mapper164Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
