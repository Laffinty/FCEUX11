/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2018 CaH4e3, Cluster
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
 * SMD132 and SMD133 ASICs, MMC3 clones that can address up to 32 MiB of PRG-ROM, 256 KiB of CHR-RAM, and 8 KiB of WRAM.
 *
 */

// External plan P3d-2b: the board lives in the Rust MMC3 state machine
// (boards/mmc3/mod.rs, Board::BmcCoolboy / BmcMindkids / M268); this file
// keeps only the three Init symbols the loaders call (unif_bmap.h and
// ines_bmap.h are unchanged).

#include "mapper_mmc3_rust.h"

#include <cstdint>

namespace fceu11 {
void Mmc3RustInit(CartInfo* info, uint32_t board);
}

void COOLBOY_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardCoolboy); }
void MINDKIDS_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardMindkids); }
void AA6023_Init(CartInfo* info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardAA6023); }
