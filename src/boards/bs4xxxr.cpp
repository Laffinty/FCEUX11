/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2020 CaH4e3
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
 * Double Dragon 310000-in-1 (4040R)
 * 700000-in-1 (BS-400R)(Unl)
 */

// External plan P3d-2a: the boards live in the Rust MMC3 state machine
// (boards/mmc3/mod.rs, Board::UnlBs400r / UnlBs4040r); this file keeps only
// the Init symbols the UNIF loader calls (unif_bmap.h is unchanged).

#include "mapper_mmc3_rust.h"

void BS400R_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBs400r); }
void BS4040R_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBs4040r); }
