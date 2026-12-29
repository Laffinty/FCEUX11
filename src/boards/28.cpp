/*
	Copyright (C) 2012-2017 FCEUX team

	This file is free software: you can redistribute it and/or modify
	it under the terms of the GNU General Public License as published by
	the Free Software Foundation, either version 2 of the License, or
	(at your option) any later version.

	This file is distributed in the hope that it will be useful,
	but WITHOUT ANY WARRANTY; without even the implied warranty of
	MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
	GNU General Public License for more details.

	You should have received a copy of the GNU General Public License
	along with the this software.  If not, see <http://www.gnu.org/licenses/>.
*/

// P3 batch 2 worker B (origF11): mapper 28 runs on the Rust backend
// (src/mapper_p3b_rust.cpp -> src/rust/crates/fceux11-mapper/src/boards/f11.rs).
// The legacy statics, StateRegs and handlers that used to live here are gone;
// Mapper28_Init is a trampoline kept for the loader table (ines_bmap.h).

#include "mapinc_bus.h"
#include "boards/datalatch_carts.h"
#include "boards/registry.h"
#include "mapper_p3b_rust.h"

void Mapper28_Init(CartInfo* info)
{
	fceu11::F11RustInit(info, 28);
}

namespace fceu11 {
namespace {

// v1.8 Masonry Phase D.4: MapperEntry for Action 53 (mapper 28).
static MapperEntryRegister kMapper28Register{
    MapperEntry{
        /*mapper_number=*/28,
        /*name=*/"Action 53",
        /*legacy_init=*/&Mapper28_Init,
        /*factory=*/[](Bus& bus) { return std::make_unique<Mapper28Cart>(bus); }
    }
};

}  // namespace
}  // namespace fceu11
