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
 * TXC mappers, originally much complex banksitching
 *
 * P/N           PRG            MAP, UNIF     Name
 * 01-22111-000 (05-00002-010) (132, 22211) - MGC-001 Qi Wang
 * 01-22110-000 (52S         )              - MGC-002 2-in-1 Gun
 * 01-22111-100 (02-00002-010) (173       ) - MGC-008 Mahjong Block
 *                             (079       ) - MGC-012 Poke Block
 * 01-22110-200 (05-00002-010) (036       ) - MGC-014 Strike Wolf
 * 01-22000-400 (05-00002-010) (036       ) - MGC-015 Policeman
 * 01-22017-000 (05-PT017-080) (189       ) - MGC-017 Thunder Warrior
 * 01-11160-000 (04-02310-000) (   , 11160) - MGC-023 6-in-1
 * 01-22026-000 (05-04010-090) (          ) - MGC-026 4-in-1
 * 01-22270-000 (05-00002-010) (132, 22211) - MGC-xxx Creatom
 * 01-22200-400 (------------) (079       ) - ET.03   F-15 City War
 *                             (172       ) -         1991 Du Ma Racing
 *
 */

// P3 batch 2 worker B (origF11): mappers 132 (and UNIF 22211), 172 and 173
// run on the Rust backend (src/mapper_p3b_rust.cpp ->
// src/rust/crates/fceux11-mapper/src/boards/f11.rs).  The legacy statics,
// StateRegs and handlers that used to live here are gone; the three Inits are
// trampolines kept for the loader tables (ines_bmap.h / unif_bmap.h).

#include "mapinc_bus.h"
#include "../unif.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3b_rust.h"

void UNL22211_Init(CartInfo *info) {
	fceu11::F11RustInit(info, 132);
}

void Mapper172_Init(CartInfo *info) {
	fceu11::F11RustInit(info, 172);
}

void Mapper173_Init(CartInfo *info) {
	fceu11::F11RustInit(info, 173);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper132Register{
    MapperEntry{132, "TXC/MGENIUS 22111", &UNL22211_Init,
        [](Bus& bus) { return std::make_unique<Mapper132Cart>(bus); }}
};
static MapperEntryRegister kMapper172Register{
    MapperEntry{172, "", &Mapper172_Init,
        [](Bus& bus) { return std::make_unique<Mapper172Cart>(bus); }}
};
static MapperEntryRegister kMapper173Register{
    MapperEntry{173, "", &Mapper173_Init,
        [](Bus& bus) { return std::make_unique<Mapper173Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
