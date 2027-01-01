/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright (C) 2017 FCEUX Team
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
 * Magic Kid GooGoo
 */

#include "mapinc_bus.h"
#include "simple_carts.h"          // v1.8 Phase F
#include "mapper_p3g_rust.h"

// P3 batch 3 worker C: iNES 190.  The legacy implementation moved to
// src/mapper_p3g_rust.cpp + boards/h08.rs; the public Init symbol stays here
// as a trampoline.
void Mapper190_Init(CartInfo *info) { fceu11::P3GRustInit(info, 190); }

// v1.8 Phase F incremental.
namespace fceu11 {
namespace {
static MapperEntryRegister kMapper190Register{
    MapperEntry{190, "", &Mapper190_Init,
        [](Bus& bus) { return std::make_unique<Mapper190Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
