/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2006 CaH4e3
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

// SHERO (UNIF-only) — on the Rust MMC3 backend (external plan P2b,
// 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P2).  The board owns the CHR wrap (either the whole window
// becomes its CHR-RAM, or four masked 1 KiB windows), an 8 KiB CHR-RAM,
// a DIPSW byte its read handler answers with, and a Reset that toggles
// that byte.  Those live in the Rust state machine
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/); the engine wiring and
// the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loader calls: src/unif_bmap.h
// ("SHERO") is unchanged and the board is NOT registered, so this
// migration changes no loader behaviour.

#include "mapper_mmc3_rust.h"

void UNLSHeroes_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardSheroes); }
