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
 *
 * TXC/Micro Genius simplified mapper
 */

// mapper 36 on the Rust F05 backend (P3 batch 1): src/boards/f05.rs +
// src/mapper_f05_rust.cpp.

#include "mapinc_bus.h"
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"
#include "mapper_f05_rust.h"

void Mapper36_Init(CartInfo *info) {
	fceu11::F05RustInit(info, 36);
}

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper36Register{
    MapperEntry{36, "TXC Policeman", &Mapper36_Init,
        [](Bus& bus) { return std::make_unique<Mapper36Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
