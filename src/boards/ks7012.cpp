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

#include "mapinc_bus.h"

// P3 batch 3 worker A (origH01): UNIF KS7012 runs on the Rust backend
// (src/mapper_p3e_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/h01.rs).
// The legacy statics, register table and write handler that used to live
// here are gone; UNLKS7012_Init is a trampoline kept for the loader table.

#include "mapper_p3e_rust.h"

void UNLKS7012_Init(CartInfo *info) {
	fceu11::P3ERustInit(info, 630);
}
