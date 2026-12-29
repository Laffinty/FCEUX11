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
 *
 * 7-in-1  Darkwing Duck, Snake, MagicBlock (PCB marked as "12 in 1")
 * 12-in-1 1991 New Star Co. Ltd.
 */

// P3 batch 2 worker A (origF02): BMC 12-in-1 runs on the Rust backend
// (src/mapper_p3a_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f02.rs).
// The legacy statics, StateRegs, Sync and write handler that used to live here
// are gone; BMC12IN1_Init is a trampoline kept for the loader table.

#include "mapinc_bus.h"
#include "mapper_p3a_rust.h"

void BMC12IN1_Init(CartInfo *info) {
	fceu11::F02RustInit(info, 600);
}
