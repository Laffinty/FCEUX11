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
 */

// 603-5052 — on the Rust MMC3 backend (external plan P1, 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P1).  The board's whole behaviour is the protection register in
// $4020-$7FFF: a write stores lut[V & 3] into it, a read answers with
// it.  The register, the board's write and read windows and the
// power/reset bodies now live in the Rust state machine
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/); the engine wiring
// and the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loaders call: src/ines_bmap.h
// (238) and src/unif_bmap.h ("603-5052") are unchanged.

#include "mapper_mmc3_rust.h"

void UNL6035052_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3Board6035052); }
