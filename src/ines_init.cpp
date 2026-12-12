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
// iNES mapper initialization �?extracted from ines.cpp for v1.10 Cryptex Phase A.3.

#include "types.h"
#include "utils/memory.h"
#include "fceu.h"
#include "cart.h"
#include "ines.h"
#include "state.h"
#include "vsuni.h"
#include "core_api.h"
#include "io_api.h"
#include "net_api.h"
#include "diag_api.h"

#include "rust/fceux11_rust.h"
#include "mapper0_rust.h"   // v2.0.10 P2: mapper_init_failed()

#include <cstdlib>
#include <cstring>

extern SFORMAT FCEUVSUNI_STATEINFO[];
extern BMAPPINGLocal bmap[];
extern int CHRRAMSize;
extern uint8 *UNIFchrrama;
extern CartInfo iNESCart;
extern uint8 *VROM;
extern uint32 VROM_size;
extern uint8 *ExtraNTARAM;
extern iNES_HEADER head;

int iNES_Init(int num) {
	BMAPPINGLocal *tmp = bmap;

	// mapper Rust P2 (R23): clear the shared board-init failure flag BEFORE
	// any board init runs, so a load that failed earlier in this session cannot
	// poison this one. Clearing it inside each board init would not do: a later
	// load of a board that never calls a Rust init would still see the stale
	// flag and fail.
	fceu11::clear_mapper_init_failed();

	iNESCart.mapper_number = num;
	CHRRAMSize = -1;

	if (GameInfo->type == GIT_VSUNI)
		AddExState(FCEUVSUNI_STATEINFO, ~0, 0, 0);

	while (tmp->init) {
		if (num == tmp->number) {
			UNIFchrrama = NULL;	// need here for compatibility with UNIF mapper code
			if (!VROM_size) {
				CHRRAMSize = fceux11_rust_cart_compute_chrram_size(
					num, iNESCart.ines2, iNESCart.vram_size,
					iNESCart.battery_vram_size, false);
				if (!iNESCart.ines2)
				{
					iNESCart.vram_size = CHRRAMSize;
				}
				if (CHRRAMSize > 0)
				{
					// v2.0.4 V10 (upstream commit 8510fb8): setchr8() maps a
					// full 8k window from the start of the chip even when the
					// chip is smaller, so anything under 8k has to be padded
					// or PPU $2007 writes walk off the end of the buffer.
					int mCHRRAMSize = (CHRRAMSize < 8192) ? 8192 : CHRRAMSize;
					if ((UNIFchrrama = VROM = (uint8*)FCEU_malloc(mCHRRAMSize)) == NULL) return 2;
					// Real size only: the RAMInitOption pattern on the live
					// CHR bytes must not change (movie stability for >=8k carts).
					FCEU_MemoryRand(VROM, CHRRAMSize);
					// Padding beyond the real size is zeroed deterministically
					// (double insurance; FCEU_malloc already zeroes the block).
					memset(VROM + CHRRAMSize, 0, mCHRRAMSize - CHRRAMSize);
					SetupCartCHRMapping(0, VROM, CHRRAMSize, 1);
					AddExState(VROM, CHRRAMSize, 0, "CHRR");
				}
				else {
					VROM = NULL;
				}
			}
			if (head.ROM_type & 8)
			{
				if (ExtraNTARAM != NULL)
				{
					AddExState(ExtraNTARAM, 2048, 0, "EXNR");
				}
			}
			tmp->init(&iNESCart);
			// v2.0.10 mapper0→Rust P2: a board init that failed (currently only
			// the rust backend can report it) must fail the load, not leave a
			// half-initialised cartridge running.
			if (fceu11::mapper_init_failed()) {
				FCEU_PrintError("iNES mapper #%d failed to initialise.", num);
				return 1;
			}
			return 0;
		}
		tmp++;
	}
	return 1;
}
