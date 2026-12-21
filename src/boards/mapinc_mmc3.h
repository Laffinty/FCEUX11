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
// mapinc_mmc3.h - v1.8 Masonry §4 split
// Phase B: pulls in mapinc_bus.h plus mmc3.h (MMC3_cmd, IRQCount, etc.).
// Used by the 26 MMC3 board files plus mmc3.cpp (27 translation units); family total 75 Init (41 in mmc3.cpp + 34 in external board files).
#ifndef FCEU11_MAPINC_MMC3_H
#define FCEU11_MAPINC_MMC3_H

#include "mapinc_bus.h"
#include "mmc3.h"

#endif