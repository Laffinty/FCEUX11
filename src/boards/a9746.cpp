/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2007 CaH4e3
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

// a9746 (iNES 219) — on the Rust MMC3 backend (external plan P1,
// 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P1).  The board replaces the kernel's command window with its own
// $8000-$BFFF decoder: it latches two bytes and then sets the PRG and
// CHR banks directly, never through the kernel's wraps.  That decoder
// and the power/reset bodies now live in the Rust state machine
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/); the engine wiring
// and the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loaders call: src/ines_bmap.h
// (219) is unchanged.  The board is NOT registered (it is still in the
// A1 sweep list), so this migration changes no loader behaviour.

#include "mapper_mmc3_rust.h"

void UNLA9746_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardA9746); }
