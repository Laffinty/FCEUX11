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
// UNIF load helper �?extracted from unif.cpp for v1.10 Cryptex Phase B.1.
// Contains the core UNIFLoad logic using Rust FFI, board initialization,
// and cleanup helpers �?all moved from unif.cpp to keep the bridge < 100 lines.

#include "types.h"
#include "utils/safe_string.h"
#include "fceu.h"
#include "cart.h"
#include "unif.h"
#include "ines.h"
#include "utils/memory.h"
#include "state.h"
#include "file.h"
#include "core_api.h"
#include "io_api.h"
#include "net_api.h"
#include "diag_api.h"
#include "rust/fceux11_rust.h"
#include "mapper0_rust.h"   // v2.0.10 P2: mapper_init_failed()

#include <cstdio>
#include <cstdlib>
#include <cstring>

// Type definitions (mirrored in unif.cpp for the bridge layer)
typedef struct {
	const char *name;
	void (*init)(CartInfo *);
} BMAPPING;

// Board flags (mirrored from Rust unif.rs for C++ bridge use)
// v1.13 Purify H: #define → constexpr
inline constexpr uint8_t BMCFLAG_FORCE4 = 0x01;

#include "unif_bmap.h"

// ── Local globals ───────────────────────────────────────────────────────────
static int mirrortodo;
static uint8 *boardname;
static uint8 *sboardname;
// UNIF 装载器专项 P3 / D2: the Init the board table picked, so the caller can
// resolve the right registry cart (the table has no mapper number). Reset by
// ResetUNIF, so a load that never reached a board cannot resolve a stale one.
static void (*sboardinit)(CartInfo *);
static uint32 CHRRAMSize;
static uint8 *malloced[32];
static uint32 mallocedsizes[32];
static uint8 exntar[2048];

// ── Externs from unif.cpp ───────────────────────────────────────────────────
extern uint8 *UNIFchrrama;
extern uint8 *ROM;
extern uint8 *VROM;
extern CartInfo UNIFCart;

// ── Cleanup & lifecycle ─────────────────────────────────────────────────────

// v1.13 Purify F2b: FCEU_malloc was used to allocate UNIFchrrama/boardname/malloced[]
// (lines 83, 138, see boards/); use matching FCEU_free() deallocator.
void FreeUNIF(void) {
	if (UNIFchrrama) { FCEU_free(UNIFchrrama); UNIFchrrama = 0; }
	if (boardname) { FCEU_free(boardname); boardname = 0; }
	// UNIF 装载器专项 P3 / N1: `sboardname` points INTO `boardname` (possibly
	// past a stripped "NES-"/"UNL-"/… prefix), so leaving it set after the
	// free made the next load's `strcmp` read freed memory.
	sboardname = 0;
	sboardinit = nullptr;
	for (int x = 0; x < 32; x++)
		if (malloced[x]) { FCEU_free(malloced[x]); malloced[x] = 0; }
}

void ResetUNIF(void) {
	for (int x = 0; x < 32; x++) malloced[x] = 0;
	boardname = 0; mirrortodo = 0;
	sboardname = 0;   // N1: same dangling-pointer fix on the reset path
	sboardinit = nullptr;
	UNIFCart.clear(); UNIFchrrama = 0;
}

// The Init the board table picked for this load, or null when no board init
// ran. The UNIF loader has a name and an Init but no mapper number, so this is
// what `unif.cpp` resolves the registry cart through (D2).
void (*UNIFBoardInit(void))(CartInfo *) {
	return sboardinit;
}

// P1-5a: the board name the C++ table matched on (null before a board matched
// or after a failed load).  `unif.cpp` looks the name up in the Rust UNIF
// table to read its board code -- Rust owns name -> {flags, board code}.
const char* UNIFBoardName(void) {
	return reinterpret_cast<const char*>(sboardname);
}

void MooMirroring(void) {
	if (mirrortodo < 0x4) SetupCartMirroring(mirrortodo, 1, 0);
	else if (mirrortodo == 0x4) {
		FCEU_MemoryRand(exntar, sizeof(exntar), true);
		SetupCartMirroring(4, 1, exntar);
		AddExState(exntar, 2048, 0, "EXNR");
	} else SetupCartMirroring(0, 0, 0);
}

int InitializeBoard(void) {
	if (!sboardname) return 0;
	// mapper Rust P2 (R23): same contract as iNES_Init — clear the shared
	// board-init failure flag before any board init runs, so an earlier failed
	// load cannot poison this one.
	fceu11::clear_mapper_init_failed();
	int x = 0;
	while (bmap[x].name) {
		if (!strcmp((char*)sboardname, (char*)bmap[x].name)) {
			int flags = fceux11_rust_unif_board_flags((const char*)sboardname);
			if (flags < 0) return 1;
			// UNIF 装载器专项 P3 / N2: CHR-RAM used to be allocated
			// unconditionally at chip 0, because its guard read `malloced[16]`
			// — an array nothing in the tree ever writes. With R21 fixed, a
			// `CHR0` chunk is mapped at chip 0 too, so the CHR-RAM allocation
			// clobbered real CHR-ROM. The condition is now the one legacy
			// meant: allocate only when the cartridge has no CHR-ROM.
			if (!fceu11::g_bus.chr_ptr()[0]) {
				// v2.0.4 V10 note: the CHR-RAM <8k heap overflow was fixed at
				// the iNES allocation site (ines_init.cpp pads to 8k). This
				// UNIF site has no padding of its own and relies on the Rust
				// bridge fceux11_rust_unif_chrram_size (unif.rs
				// chrram_size_kb) never returning less than 8 KB -- currently
				// guaranteed. If that guarantee ever changes, this site needs
				// the same 8k pad + SetupCartCHRMapping clamping already
				// restored in bus.cpp. No behavior change here (v2.0.4 V10).
				CHRRAMSize = fceux11_rust_unif_chrram_size(flags);
				if ((UNIFchrrama = (uint8*)FCEU_malloc(CHRRAMSize))) {
					SetupCartCHRMapping(0, UNIFchrrama, CHRRAMSize, 1);
					AddExState(UNIFchrrama, CHRRAMSize, 0, "CHRR");
				} else return 2;
			}
			if (flags & BMCFLAG_FORCE4) mirrortodo = 4;
			MooMirroring();
			sboardinit = bmap[x].init;   // D2: lets unif.cpp resolve the cart
			bmap[x].init(&UNIFCart);
			// v2.0.10 mapper0→Rust P2: same contract as ines_init.cpp — a board
			// init that reported failure must fail the load.
			if (fceu11::mapper_init_failed()) {
				FCEU_PrintError("UNIF board \"%s\" failed to initialise.",
				                reinterpret_cast<const char*>(sboardname));
				return 1;
			}
			return 0;
		}
		x++;
	}
	return 1;
}

// ── Core UNIF load ──────────────────────────────────────────────────────────

int UNIFLoadCore(const char *name, FCEUFILE *fp, CartInfo& UNIFCart) {
	EMUFILE_MEMORY* ms = fp->EnsureMemorystream();
	const uint8_t* file_data = reinterpret_cast<const uint8_t*>(ms->buf());
	size_t file_size = ms->size();

	// "This is not a UNIF file" must stay LOADER_INVALID_FORMAT: the loader
	// chain (fceu.cpp) advances to the next format on that code, and a file
	// that merely starts with "UNIF" must not be reported as an unknown ROM.
	//
	// Everything past that point is "a UNIF file we could not read" — a hard
	// failure, which is what legacy reported:
	//   FreeUNIF(); ResetUNIF();
	//   FCEU_PrintError("Error reading UNIF ROM image.");
	//   return LOADER_HANDLED_ERROR;
	// The parser's `false` covers both cases, so the split is made here.
	// (UNIF 装载器专项 P2 / D1.)
	if (file_size < 32 || memcmp(file_data, "UNIF", 4) != 0)
		return LOADER_INVALID_FORMAT;

	FceuUnifCartResult cart;
	if (!fceux11_rust_unif_load(file_data, file_size, &cart)) {
		FreeUNIF();
		ResetUNIF();
		FCEU_PrintError("Error reading UNIF ROM image.");
		return LOADER_HANDLED_ERROR;
	}

	ResetCartMapping();
	ResetExState(0, 0);
	ResetUNIF();

	for (int i = 0; i < 32; i++) {
		if (cart.prg[i].data && cart.prg[i].size > 0) {
			uint32 t = fceux11_rust_uppow2(cart.prg[i].size);
			if (t < 2048) t = 2048;
			uint8* buf = (uint8*)FCEU_malloc(t);
			if (!buf) return LOADER_HANDLED_ERROR;
			memset(buf + cart.prg[i].size, 0xFF, t - cart.prg[i].size);
			memcpy(buf, cart.prg[i].data, cart.prg[i].size);
			SetupCartPRGMapping(i, buf, t, 0);
		}
	}

	for (int i = 0; i < 32; i++) {
		if (cart.chr[i].data && cart.chr[i].size > 0) {
			uint32 t = fceux11_rust_uppow2(cart.chr[i].size);
			if (t < 8192) t = 8192;
			uint8* buf = (uint8*)FCEU_malloc(t);
			if (!buf) return LOADER_HANDLED_ERROR;
			memset(buf + cart.chr[i].size, 0xFF, t - cart.chr[i].size);
			memcpy(buf, cart.chr[i].data, cart.chr[i].size);
			SetupCartCHRMapping(i, buf, t, 0);
		}
	}

	if (cart.board_name && cart.board_name_len > 0) {
		boardname = (uint8*)FCEU_malloc(cart.board_name_len + 1);
		if (boardname) {
			memcpy(boardname, cart.board_name, cart.board_name_len);
			boardname[cart.board_name_len] = 0;
			sboardname = boardname;
			if (!memcmp(boardname, "NES-", 4) || !memcmp(boardname, "UNL-", 4) ||
				!memcmp(boardname, "HVC-", 4) || !memcmp(boardname, "BTL-", 4) ||
				!memcmp(boardname, "BMC-", 4))
				sboardname += 4;
		}
	}

	mirrortodo = cart.mirroring;
	MooMirroring();

	UNIFCart.battery = cart.battery ? 1 : 0;

	if (cart.tv_system == 0) {
		GameInfo->vidsys = GIV_NTSC;
		fceu11::SetVidSystem(0);
	} else if (cart.tv_system == 1) {
		GameInfo->vidsys = GIV_PAL;
		fceu11::SetVidSystem(1);
	}

	memcpy(UNIFCart.MD5, cart.md5, 16);
	memcpy(&GameInfo->MD5, cart.md5, 16);

	FCEU_printf(" ROM MD5:  0x");
	for (int x = 0; x < 16; x++)
		FCEU_printf("%02x", UNIFCart.MD5[x]);
	FCEU_printf("\n");

	int result = InitializeBoard();
	if (result != 0) {
		if (result == 1) FCEU_PrintError("UNIF mapper is not supported at all.");
		if (result == 2) FCEU_PrintError("Unable to allocate CHR-RAM.");
		FreeUNIF();
		ResetUNIF();
		fceu11::assign_cart(nullptr);
		return LOADER_HANDLED_ERROR;
	}

	return LOADER_OK;
}
