/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2015 CaH4e3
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
 * "Blood Of Jurassic" protected MMC3 based board (GD-98 Cart ID, 158B PCB ID) */

// 158B — on the Rust MMC3 backend (external plan P2, 2026-12-23).
//
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md
// (§四 P2).  The board owns the PRG wrap (16 KiB / 32 KiB modes behind
// EXPREGS[0]) and a protection window in $5000-$5FFF that both writes and
// reads.  Those live in the Rust state machine
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/); the engine wiring and
// the handler tables are in src/mapper_mmc3_rust.cpp.
//
// What stays here is the Init symbol the loaders call: src/ines_bmap.h
// (258) and src/unif_bmap.h ("158B") are unchanged, and the board is NOT
// registered, so this migration changes no loader behaviour.

#include "mapper_mmc3_rust.h"

void UNL158B_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, 258); }
