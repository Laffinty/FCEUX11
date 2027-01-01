/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2002 Xodnizel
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

#include "mapinc_bus.h"
#include "../unif.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3h_rust.h"

void S74LS374N_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 150);
}

void S74LS374NA_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 243);
}

void S8259A_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 141);
}

void S8259B_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 138);
}

void S8259C_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 139);
}

void S8259D_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 137);
}

void SA0161M_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 146);
}

void SA72007_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 145);
}

void SA72008_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 133);
}

void SA009_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 160);
}

void SA0036_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 149);
}

void SA0037_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 148);
}

void TCU01_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 147);
}

void TCU02_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 136);
}

void TCA01_Init(CartInfo *info) {
	fceu11::P3HRustInit(info, 143);
}

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper133Register{
    MapperEntry{133, "SA72008", &SA72008_Init,
        [](Bus& bus) { return std::make_unique<Mapper133Cart>(bus); }}
};
static MapperEntryRegister kMapper136Register{
    MapperEntry{136, "TCU02", &TCU02_Init,
        [](Bus& bus) { return std::make_unique<Mapper136Cart>(bus); }}
};
static MapperEntryRegister kMapper137Register{
    MapperEntry{137, "S8259D", &S8259D_Init,
        [](Bus& bus) { return std::make_unique<Mapper137Cart>(bus); }}
};
static MapperEntryRegister kMapper138Register{
    MapperEntry{138, "S8259B", &S8259B_Init,
        [](Bus& bus) { return std::make_unique<Mapper138Cart>(bus); }}
};
static MapperEntryRegister kMapper139Register{
    MapperEntry{139, "S8259C", &S8259C_Init,
        [](Bus& bus) { return std::make_unique<Mapper139Cart>(bus); }}
};
static MapperEntryRegister kMapper141Register{
    MapperEntry{141, "S8259A", &S8259A_Init,
        [](Bus& bus) { return std::make_unique<Mapper141Cart>(bus); }}
};
static MapperEntryRegister kMapper143Register{
    MapperEntry{143, "TCA01", &TCA01_Init,
        [](Bus& bus) { return std::make_unique<Mapper143Cart>(bus); }}
};
static MapperEntryRegister kMapper145Register{
    MapperEntry{145, "SA72007", &SA72007_Init,
        [](Bus& bus) { return std::make_unique<Mapper145Cart>(bus); }}
};
static MapperEntryRegister kMapper146Register{
    MapperEntry{146, "SA0161M", &SA0161M_Init,
        [](Bus& bus) { return std::make_unique<Mapper146Cart>(bus); }}
};
static MapperEntryRegister kMapper147Register{
    MapperEntry{147, "TCU01", &TCU01_Init,
        [](Bus& bus) { return std::make_unique<Mapper147Cart>(bus); }}
};
static MapperEntryRegister kMapper148Register{
    MapperEntry{148, "SA0037", &SA0037_Init,
        [](Bus& bus) { return std::make_unique<Mapper148Cart>(bus); }}
};
static MapperEntryRegister kMapper149Register{
    MapperEntry{149, "SA0036", &SA0036_Init,
        [](Bus& bus) { return std::make_unique<Mapper149Cart>(bus); }}
};
static MapperEntryRegister kMapper150Register{
    MapperEntry{150, "S74LS374N", &S74LS374N_Init,
        [](Bus& bus) { return std::make_unique<Mapper150Cart>(bus); }}
};
static MapperEntryRegister kMapper160Register{
    MapperEntry{160, "SA009", &SA009_Init,
        [](Bus& bus) { return std::make_unique<Mapper160Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
