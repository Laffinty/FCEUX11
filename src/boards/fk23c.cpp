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
 */

// FK23C / FK23CA — on the Rust MMC3 backend (external plan P3c-2).
//
// Both Init symbols stay here (UNIF mapinc table + mapper 176 registration);
// the registration itself lives in src/mapper_mmc3_rust.cpp (number 176 and
// name "BMCFK23C" unchanged).  The PRG bonus mask is read from the game
// database by the bridge at Init time, exactly as the legacy Init did.
// Plan: docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md (§15.8).

#include "mapper_mmc3_rust.h"

void BMCFK23C_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardFk23c); }
void BMCFK23CA_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardFk23ca); }
