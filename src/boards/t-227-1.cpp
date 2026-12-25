/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2008 CaH4e3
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

// T-227-1, 820632, MMC3 based, multimenu, 60000in1 (0010) dip switches

// External plan P3c-2: the board lives in the Rust MMC3 state machine
// (boards/mmc3/mod.rs, Board::UnlT2271); this file keeps only the Init symbol
// the UNIF loader calls (unif_bmap.h is unchanged).

#include "mapper_mmc3_rust.h"

void BMCT2271_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardT2271); }
