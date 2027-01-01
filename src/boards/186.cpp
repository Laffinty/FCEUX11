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
 * Family Study Box by Fukutake Shoten
 *
 */

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3g_rust.h"

// P3 batch 3 worker C: iNES 186.  The legacy implementation moved to
// src/mapper_p3g_rust.cpp + boards/h10.rs; the public Init symbol stays here
// as a trampoline.
void Mapper186_Init(CartInfo *info) { fceu11::P3GRustInit(info, 186); }

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper186Register{
    MapperEntry{186, "", &Mapper186_Init,
        [](Bus& bus) { return std::make_unique<Mapper186Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
