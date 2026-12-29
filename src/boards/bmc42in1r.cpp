/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2005 CaH4e3
 *  Copyright (C) 2009 qeed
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
 * BMC 42-in-1 "reset switch" + "select switch"
 */

// P3 batch 2 worker A (origF02): mappers 226 / 233 run on the Rust backend
// (src/mapper_p3a_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f02.rs).
// The legacy statics, StateRegs, Sync and handlers that used to live here are
// gone; Mapper226_Init / Mapper233_Init are trampolines kept for the loader
// table.

#include "mapinc_bus.h"
#include "mapper_p3a_rust.h"

void Mapper226_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 226);
}

void Mapper233_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 233);
}
