/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2002 Xodnizel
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
// v1.10 Cryptex: UNIF format bridge layer (< 100 lines).
// Core logic lives in unif_load.cpp (Rust FFI parsing + ROM setup + board init)
// and unif_bmap.h (BMAPPING bmap[] table).

#include "types.h"
#include "utils/safe_string.h"
#include "fceu.h"
#include "cart.h"
#include "apu.h"
#include "unif.h"
#include "ines.h"
#include "file.h"
#include "boards/registry.h"   // fceu11::find_mapper_by_init (UNIF 专项 P3)
#include "rust/fceux11_rust.h"  // fceux11_rust_unif_lookup_board (P1-5a board code)

#include <cstring>

// Global variables
CartInfo UNIFCart;
uint8 *UNIFchrrama = 0;

// Forward declarations for functions in unif_load.cpp
extern void FreeUNIF(void);
extern int UNIFLoadCore(const char *name, FCEUFILE *fp, CartInfo& UNIFCart);
extern void (*UNIFBoardInit(void))(CartInfo *);
extern const char* UNIFBoardName(void);

static void UNIFGI(GI h) {
	switch (h) {
	case GI_RESETSAVE: FCEU_ClearGameSave(&UNIFCart); break;
	case GI_RESETM2: if (UNIFCart.Reset) UNIFCart.Reset(); break;
	case GI_POWER:
		if (UNIFCart.Power) UNIFCart.Power();
		if (UNIFchrrama) memset(UNIFchrrama, 0, 8192);
		break;
	case GI_SAVESRAM:
		// v2.0.8 C1 (P1): periodic flush -- save only, no Close teardown.
		FCEU_SaveGameSave(&UNIFCart);
		break;
	case GI_CLOSE:
		FCEU_SaveGameSave(&UNIFCart);
		if (UNIFCart.Close) UNIFCart.Close();
		FreeUNIF();
		break;
	}
}

int UNIFLoad(const char *name, FCEUFILE *fp) {
	FCEU_fseek(fp, 0, SEEK_SET);

	int result = UNIFLoadCore(name, fp, UNIFCart);
	if (result != LOADER_OK) return result;

	FCEU_LoadGameSave(&UNIFCart);
	FCEU_strlcpy(LoadedRomFName, sizeof(LoadedRomFName), name);
	GameInterface = UNIFGI;
	currCartInfo = &UNIFCart;

	// UNIF 装载器专项 P3 / D2: this used to build a **mapper-0** cart
	// unconditionally, which replaced the board's own Power/Reset/Close with
	// forwarders that then ran mapper 0's power routine against a context that
	// was never created ("power without a context"), so the board's own Power
	// never ran at all (R22).
	//
	// It is now shaped like the iNES loader (src/ines.cpp:97-107): build the
	// cart for the board that was actually initialised, and when the registry
	// has no entry for it, leave the board's own pointers in place.
	//
	// The UNIF board table carries a name and an Init but no mapper number, so
	// the entry is resolved through the Init pointer both sides share.
	uint32_t mapper_no = 0;
	std::unique_ptr<fceu11::Cart> cart;
	// P1-5a: Rust owns the UNIF board name -> board code map.  A Rust-backed
	// board answers its board code (an iNES number or a UNIF-only sentinel);
	// a board still on the legacy implementation answers -1 and the registry
	// entry's number stands.  `mapper_unif_table_test` locks the two equal for
	// every migrated name, so this changes no loaded cartridge's mapper_no.
	int32_t rust_board_code = -1;
	if (const char* board_name = UNIFBoardName()) {
		if (const UnifBoardInfo* info =
		        fceux11_rust_unif_lookup_board(board_name)) {
			rust_board_code = info->board_code;
		}
	}
	if (const fceu11::MapperEntry* entry =
	        fceu11::find_mapper_by_init(UNIFBoardInit())) {
		mapper_no = (rust_board_code >= 0)
		                ? static_cast<uint32_t>(rust_board_code)
		                : entry->mapper_number;
		// Use the entry's factory rather than create_cart_for_mapper(): the two
		// UNIF-only boards are registered under sentinel ids (300/301), which
		// `find_mapper` deliberately refuses, so a lookup by number would miss
		// them and they would silently get no cart.
		if (entry->factory) {
			cart = entry->factory(fceu11::g_bus);
		}
	}
	// No entry (an unregistered board, or a file with no MAPR chunk) must NOT
	// fall back to mapper 0 — that is exactly the R22 defect.
	if (cart) {
		fceu11::assign_cart(std::move(cart));
		UNIFCart.cart_obj = fceu11::g_cart;
		UNIFCart.Power = CartInfo_PowerForward;
		UNIFCart.Reset = CartInfo_ResetForward;
		UNIFCart.Close = CartInfo_CloseForward;
	} else {
		fceu11::assign_cart(nullptr);
		UNIFCart.cart_obj = fceu11::g_cart;
	}

	if (currCartInfo && currCartInfo->cart_obj)
		currCartInfo->cart_obj->install_expansion_audio(fceu11::g_apu);

	if (fceu11::g_cart) {
		fceu11::g_cart->set_md5(UNIFCart.MD5);
		fceu11::g_cart->set_crc32(UNIFCart.CRC32);
		fceu11::g_cart->set_mirror(UNIFCart.mirror);
		fceu11::g_cart->set_mirror_as_2bits(UNIFCart.mirrorAs2Bits);
		fceu11::g_cart->set_battery(UNIFCart.battery != 0);
		fceu11::g_cart->set_mapper_number(mapper_no);
	}

	return LOADER_OK;
}
