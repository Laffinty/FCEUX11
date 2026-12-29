/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2002 Xodnizel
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
// P3 batch 2 worker C (origF45): UNIF NovelDiamond9999999in1 (board code 614)
// runs on the Rust backend (src/rust/crates/fceux11-mapper/src/boards/f45.rs;
// bridge src/mapper_p3c_rust.cpp).  The legacy body that used to live here is
// gone; Init is a trampoline.

#include "mapinc_bus.h"
#include "mapper_p3c_rust.h"

void Novel_Init(CartInfo *info) {
	fceu11::F45RustInit(info, 614);
}
