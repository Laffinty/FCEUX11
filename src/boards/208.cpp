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

// 208 — on the Rust MMC3 backend (external plan P2, 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P2).  The board owns the PRG wrap (a 32 KiB window behind
// EXPREGS[5]), two write windows in $4800-$4FFF / $6800-$6FFF and a
// protection window in $5000-$5FFF with its own xor table.  Those live in
// the Rust state machine (src/rust/crates/fceux11-mapper/src/boards/mmc3/);
// the engine wiring and the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loaders call: src/ines_bmap.h
// (208) is unchanged and the board is NOT registered, so this migration
// changes no loader behaviour.

#include "mapper_mmc3_rust.h"

void Mapper208_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, 208); }
