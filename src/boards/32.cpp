/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2012 CaH4e3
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
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"
#include "mapper_p3g_rust.h"

// P3 batch 3 worker C: iNES 32.  The legacy implementation moved to
// src/mapper_p3g_rust.cpp + boards/h09.rs; the public Init symbol stays here
// as a trampoline.
void Mapper32_Init(CartInfo *info) { fceu11::P3GRustInit(info, 32); }

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper32Register{
    MapperEntry{32, "IREM G-101", &Mapper32_Init,
        [](Bus& bus) { return std::make_unique<Mapper32Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
