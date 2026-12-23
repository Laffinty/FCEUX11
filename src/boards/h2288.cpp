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
 */

// h2288 (iNES 123) — on the Rust MMC3 backend (external plan P2b,
// 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P2).  The board owns the PRG wrap (16 KiB / 32 KiB modes behind
// EXPREGS[0]), a low write window in $5000-$5FFF and a high one in
// $8000-$9FFF that permutes the command write through the M114 table.
// Those live in the Rust state machine
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/); the engine wiring and
// the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loaders call: src/ines_bmap.h
// (123) and src/unif_bmap.h ("H2288") are unchanged.  The registration
// moved to the bridge with the same number and the same name.

#include "mapper_mmc3_rust.h"

void UNLH2288_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, 123); }
