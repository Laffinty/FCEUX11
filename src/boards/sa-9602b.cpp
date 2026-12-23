/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2012 CaH4e3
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
 */

// SA-9602B (UNIF-only) — on the Rust MMC3 backend (external plan P2b,
// 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P2).  The board owns the PRG wrap (a chip-selecting setprg8r
// behind EXPREGS[1]) and a write window in $8000-$BFFF that latches its
// own registers and then still calls the kernel's command write.  It also
// sets the battery bit in the process cell and registers the UNIF CHR-RAM
// as its battery buffer -- the first half lives in the Rust state machine,
// the second (the buffer) in the bridge.
//
// What stays here is the Init symbol the loader calls: src/unif_bmap.h
// ("SA-9602B") is unchanged and the board is NOT registered, so this
// migration changes no loader behaviour.

#include "mapper_mmc3_rust.h"

void SA9602B_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardSa9602b); }
