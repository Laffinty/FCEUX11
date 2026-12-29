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
 * 63in1 ghostbusters
 */
// P3 batch 2 worker C (origF20): UNIF Ghostbusters63in1 (board code 610) runs
// on the Rust backend (src/rust/crates/fceux11-mapper/src/boards/f20.rs;
// bridge src/mapper_p3c_rust.cpp).  The legacy file statics, Sync and handlers
// that used to live here are gone; Init is a trampoline.

#include "mapinc_bus.h"
#include "mapper_p3c_rust.h"

void BMCGhostbusters63in1_Init(CartInfo *info) {
	fceu11::F20RustInit(info, 610);
}
