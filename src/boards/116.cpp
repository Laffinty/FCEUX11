/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2011 CaH4e3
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
 * SL12 Protected 3-in-1 mapper hardware (VRC2, MMC3, MMC1)
 * the same as 603-5052 board (TODO: add reading registers, merge)
 * SL1632 2-in-1 protected board, similar to SL12 (TODO: find difference)
 *
 * Known PCB:
 *
 * Garou Densetsu Special (G0904.PCB, Huang-1, GAL dip: W conf.)
 * Kart Fighter (008, Huang-1, GAL dip: W conf.)
 * Somari (008, C5052-13, GAL dip: P conf., GK2-P/GK2-V maskroms)
 * Somari (008, Huang-1, GAL dip: W conf., GK1-P/GK1-V maskroms)
 * AV Mei Shao Nv Zhan Shi (aka AV Pretty Girl Fighting) (SL-12 PCB, Hunag-1, GAL dip: unk conf. SL-11A/SL-11B maskroms)
 * Samurai Spirits (Full version) (Huang-1, GAL dip: unk conf. GS-2A/GS-4A maskroms)
 * Contra Fighter (603-5052 PCB, C5052-3, GAL dip: unk conf. SC603-A/SCB603-B maskroms)
 *
 */
// P3 batch 1 (F15): mapper 116 (iNES) and UNIF SL12 run on the Rust backend
// (src/mapper_f15_rust.cpp -> boards/f15.rs).  The legacy statics and
// handlers that used to live here are gone; UNLSL12_Init is a trampoline.

#include "mapinc_bus.h"
#include "mmc3_variants_carts.h"
#include "registry.h"
#include "../mapper_f15_rust.h"

void UNLSL12_Init(CartInfo *info) {
	fceu11::F15RustInit(info, 116);
}

// External plan P3e (D3-B) + P3 batch 1 (F15): mapper 116 keeps its own
// Cart subclass and registration here; on_power delegates to the Rust power
// thunk (the legacy UNLSL12Power symbol is gone).
namespace fceu11 {

void Mapper116Cart::on_power() noexcept {
    F15RustPower();
}

namespace {
static MapperEntryRegister kMapper116Register{
    MapperEntry{116, "MMC1/MMC3/VRC PIRATE", &UNLSL12_Init,
        [](Bus& bus) { return std::make_unique<Mapper116Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
