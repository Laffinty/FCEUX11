/* FCE Ultra - NES/Famicom Emulator
*
* Copyright notice for this file:
*  Copyright (C) 2011 CaH4e3
* Copyright (C) 2019 Libretro Team
*  Copyright (C) 2020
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
* PCB-018 board, discrete multigame cart 110-in-1
*
* Mapper 225
* Mapper 255
*
*/

/* 2020-2-20 - merge mapper 255, re-implement extra RAM */

// P3 batch 2 worker B (origF11): mappers 225 and 255 run on the Rust backend
// (src/mapper_p3b_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f11.rs).
// The legacy statics, StateRegs and handlers that used to live here are gone;
// both Inits are trampolines kept for the loader table (ines_bmap.h).

#include "mapinc_bus.h"
#include "mapper_p3b_rust.h"

void Mapper225_Init(CartInfo *info) {
	fceu11::F11RustInit(info, 225);
}

void Mapper255_Init(CartInfo *info) {
	fceu11::F11RustInit(info, 255);
}
