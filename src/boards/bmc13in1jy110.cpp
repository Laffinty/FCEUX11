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
 * BMC 42-in-1 "reset switch" type
 */
// P3 batch 2 worker C (origF19): UNIF 13in1JY110 (board code 609) runs on the
// Rust backend (src/rust/crates/fceux11-mapper/src/boards/f19.rs; bridge
// src/mapper_p3c_rust.cpp).  The legacy file statics, Sync and write handler
// that used to live here are gone; Init is a trampoline.

#include "mapinc_bus.h"
#include "mapper_p3c_rust.h"

void BMC13in1JY110_Init(CartInfo *info) {
	fceu11::F19RustInit(info, 609);
}
