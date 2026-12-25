/* FCE Ultra - NES/Famicom Emulator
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
// FCEUX11 — MMC3 family: the two external legacy Cart subclasses.
//
// External plan P4: only mapper 116 keeps a legacy C++ Cart (its own
// implementation in boards/116.cpp); mapper 199 runs on the Rust backend and
// every other MMC3 board is Rust-backed.  Mmc3BaseCart is a thin base without
// legacy kernel calls.

#ifndef FCEU11_BOARDS_MMC3_VARIANTS_CARTS_H
#define FCEU11_BOARDS_MMC3_VARIANTS_CARTS_H

#include "mmc3_base_cart.h"

namespace fceu11 {

class Mapper116Cart : public Mmc3BaseCart {
public:
    explicit Mapper116Cart(Bus& bus) noexcept : Mmc3BaseCart(bus) {}
    // boards/116.cpp: UNLSL12Power (VRC2 / MMC1 / MMC3 multiplexer board).
    void on_power() noexcept override;
};

} // namespace fceu11

#endif // FCEU11_BOARDS_MMC3_VARIANTS_CARTS_H
