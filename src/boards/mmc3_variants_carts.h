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
// MMC3 P3/P4 moved all 41 Init boards in boards/mmc3.cpp to the Rust backend
// (Mmc3RustCart in src/mapper_mmc3_rust.h). The two entries mmc3.cpp still
// registers belong to external board files that remain on the legacy kernel:
// 116.cpp (UNLSL12_Init) and 199.cpp (Mapper199_Init). Only the
// MapperEntryRegister table entries live in mmc3.cpp; the Init bodies live
// outside it. They keep Mmc3BaseCart's legacy GenMMC3Power / MMC3RegReset path
// and only override on_power to call their own board-power function directly
// (the loader overwrites info->Power with the cart forwarder).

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

class Mapper199Cart : public Mmc3BaseCart {
public:
    explicit Mapper199Cart(Bus& bus) noexcept : Mmc3BaseCart(bus) {}
    // boards/199.cpp: M199Power (Waixing DBZ expanded registers).
    void on_power() noexcept override;
};

} // namespace fceu11

#endif // FCEU11_BOARDS_MMC3_VARIANTS_CARTS_H
