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
 * GG1 boards, similar to T-262, with no Data latch
 *
 */

// P3 batch 2 worker B (origF12): UNIF 8157 runs on the Rust backend
// (src/mapper_p3b_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f12.rs).
// The legacy statics, StateRegs and handlers that used to live here are gone;
// UNL8157_Init is a trampoline kept for the loader table (unif_bmap.h).

#include "mapinc_bus.h"
#include "mapper_p3b_rust.h"

void UNL8157_Init(CartInfo *info) {
	fceu11::F12RustInit(info, 605);
}
