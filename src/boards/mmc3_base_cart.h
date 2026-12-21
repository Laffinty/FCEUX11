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
// FCEUX11 — v1.8 Masonry §1.4: Mmc3BaseCart.
//
// Legacy base shared by the two remaining external MMC3-derived Cart classes
// (Mapper116Cart / Mapper199Cart in mmc3_variants_carts.h). P0 audit correction:
// MMC3 variant carts: 26 derived classes; the mmc3.cpp registry has 28 entries
// (incl. external Inits 116 / 199); mapper 76 is registered separately
// (kMapper76Register). Since P2-P4 the 41 Init boards in mmc3.cpp run on the
// Rust backend (Mmc3RustCart in src/mapper_mmc3_rust.h); only the external
// 116 / 199 carts still use this legacy GenMMC3Power / MMC3RegReset path.

#ifndef FCEU11_BOARDS_MMC3_BASE_CART_H
#define FCEU11_BOARDS_MMC3_BASE_CART_H

#include "cart_class.h"

namespace fceu11 {

class Mmc3BaseCart : public Mapper {
public:
    explicit Mmc3BaseCart(Bus& bus) noexcept;

    // v1.15 B.1: Calls GenMMC3Power() directly — no legacy function pointer
    // indirection. All 23 non-Mapper4 MMC3 variants use this default.
    // Mmc3Cart (Mapper 4) overrides to call M4Power() instead.
    void on_power() noexcept override;

    // All 24 MMC3 variants share MMC3RegReset, so call it directly.
    void on_reset() noexcept override;

    // v1.8 Masonry Phase E.2 step 5: default body byte-diff for all 24 MMC3
    // variants.  Returns 16 bytes (mapper_number + mirror + WRAM + battery),
    // matching MapperStrategyA.  The PoC Mmc3Cart subclass overrides with
    // its 17-byte register file; the 21 derived variants get this default
    // until per-variant state capture lands.
    std::vector<uint8_t> save_mapper_state() const noexcept override;

    // GameHBIRQHook may have been wired by the per-mapper Init (Kick
    // Master / Shougi hacks).  Null it out on close.  WRAM/CHRRAM
    // release is handled by GenMMC3Close via iNESCart.Close().
    void on_close() noexcept override;
};

} // namespace fceu11

#endif // FCEU11_BOARDS_MMC3_BASE_CART_H