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

#include "mapinc_bus.h"
#include "../unif.h"
#include "../ppu.h"
#include "../cheat.h"
#include "../ines.h"
#include "simple_carts.h"          // v1.8 Phase E.2 step 9.1: ColorDreamsCart, GnromCart
#include "nrom_cart.h"
#include "../mapper0_rust.h"       // v2.0.10 P2: backend dispatch + NromInitLegacy

FCEUX11_MAPPER_HOT static uint8 latche=0, latcheinit=0, bus_conflict=0;
FCEUX11_MAPPER_HOT static uint16 addrreg0=0, addrreg1=0;
static uint8 *WRAM = NULL;
static FceuMallocPtr WRAM_owner;  // v0.3.6: RAII owner; FCEU_gfree on destruction
static uint32 WRAMSIZE=0;
static void (*WSync)(void) = nullptr;
static uint8 submapper;

static DECLFW(LatchWrite) {
//	FCEU_printf("bs %04x %02x\n",A,V);
	if (bus_conflict)
		latche = V & CartBR(A);
	else
		latche = V;
	WSync();
}

static void LatchPower(void) {
	latche = latcheinit;
	WSync();
	if (WRAM) {
		SetReadHandler(0x6000, 0xFFFF, CartBR);
		SetWriteHandler(0x6000, 0x7FFF, CartBW);
		FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM);
	} else {
		SetReadHandler(0x8000, 0xFFFF, CartBR);
	}
	SetWriteHandler(addrreg0, addrreg1, LatchWrite);
}

static void LatchClose(void) {
	WRAM_owner.reset();  // v0.3.6: RAII owner frees via FCEU_gfree
	WRAM = nullptr;
}

static void StateRestore(int version) {
	WSync();
}

static void Latch_Init(CartInfo *info, void (*proc)(void), uint8 init, uint16 adr0, uint16 adr1, uint8 wram, uint8 busc) {
	bus_conflict = busc;
	latcheinit = init;
	addrreg0 = adr0;
	addrreg1 = adr1;
	WSync = proc;
	info->Power = LatchPower;
	info->Close = LatchClose;
	GameStateRestore = StateRestore;
	submapper = info->submapper;
	if(info->ines2)
		if(info->battery_wram_size + info->wram_size > 0)
			wram = 1;
	if (wram)
	{
		if(info->ines2)
		{
			//I would like to do it in this way, but FCEUX is woefully inadequate
			//for instance if WRAMSIZE is large, the cheat pointers may get overwritten. and it's just a giant mess.
			//WRAMSIZE = info->battery_wram_size + info->wram_size;
			//WRAM = (uint8*)FCEU_gmalloc(WRAMSIZE);
			//if(!info->wram_size && !info->battery_wram_size) {}
			//else if(info->wram_size && !info->battery_wram_size)
			//	SetupCartPRGMapping(0x10, WRAM, info->wram_size, 1);
			//else if(!info->wram_size && info->battery_wram_size)
			//{
			//	SetupCartPRGMapping(0x10, WRAM, info->battery_wram_size, 1);
			//	info->addSaveGameBuf( WRAM, info->battery_wram_size );
			//} else {
			//	//well, this is annoying
			//	SetupCartPRGMapping(0x10, WRAM, info->wram_size, 1);
			//	SetupCartPRGMapping(0x11, WRAM, info->battery_wram_size, 1); //? ? ? there probably isnt even a way to select this
			//	info->addSaveGameBuf( WRAM + info->wram_size, info->battery_wram_size );
			//}
			
			//this is more likely the only practical scenario
			WRAMSIZE = 8192;
			WRAM_owner = FCEU_gmalloc_unique(WRAMSIZE);  // v0.3.6: RAII-wrapped
			WRAM = WRAM_owner.get();
			SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1);
			SetReadHandler(0x6000, 0x7FFF, CartBR);
			SetWriteHandler(0x6000, 0x7FFF, CartBW);
			setprg8r(0x10, 0x6000, 0);
			if(info->battery_wram_size)
			{
				info->addSaveGameBuf( WRAM, 8192 );
			}
		}
		else
		{
			WRAMSIZE = 8192;
			WRAM_owner = FCEU_gmalloc_unique(WRAMSIZE);  // v0.3.6: RAII-wrapped
			WRAM = WRAM_owner.get();
			SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1);
			if (info->battery) {
				info->addSaveGameBuf( WRAM, WRAMSIZE );
			}
			AddExState(WRAM, WRAMSIZE, 0, "WRAM");
		}
		
	}
	AddExState(&latche, 1, 0, "LATC");
}

//------------------ Map 0 ---------------------------

#ifdef DEBUG_MAPPER
static DECLFW(NROMWrite) {
	FCEU_printf("bs %04x %02x\n", A, V);
	CartBW(A, V);
}
#endif

#if FCEUX11_MAPPER0_LEGACY
// v2.0.10 mapper0→Rust P2: the original bodies, renamed. They stay in this
// file because they use its WRAM / WRAM_owner / WRAMSIZE statics, which the
// UNROM / CNROM / ANROM / CPROM family below also uses. P4 deletes this block
// together with NromCart; the shared statics stay.
void NromPowerLegacy(void) {
	setprg8r(0x10, 0x6000, 0);	// Famili BASIC (v3.0) need it (uses only 4KB), FP-BASIC uses 8KB
	setprg16(0x8000, ~1);
	setprg16(0xC000, ~0);
	setchr8(0);

	SetReadHandler(0x6000, 0x7FFF, CartBR);
	SetWriteHandler(0x6000, 0x7FFF, CartBW);
	SetReadHandler(0x8000, 0xFFFF, CartBR);

	FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM);

#ifdef DEBUG_MAPPER
	SetWriteHandler(0x4020, 0xFFFF, NROMWrite);
	#endif
}

void NromInitLegacy(CartInfo *info) {
	info->Power = NromPowerLegacy;
	info->Close = LatchClose;

	WRAMSIZE = 8192;
	WRAM_owner = FCEU_gmalloc_unique(WRAMSIZE);  // v0.3.6: RAII-wrapped
	WRAM = WRAM_owner.get();
	SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1);
	if (info->battery) {
		info->addSaveGameBuf( WRAM, WRAMSIZE );
	}
	AddExState(WRAM, WRAMSIZE, 0, "WRAM");
}
#endif  // FCEUX11_MAPPER0_LEGACY

//------------------ Map 2 ---------------------------

static void UNROMSync(void) {
//	static uint32 mirror_in_use = 0;
//	if (PRGsize[0] <= 128 * 1024) {
//		setprg16(0x8000, latche & 0x7);
//		if (latche & 8) mirror_in_use = 1;
//		if (mirror_in_use)
//			setmirror(((latche >> 3) & 1) ^ 1);	// Higway Star Hacked mapper, disabled till new mapper defined
//	} else
	setprg16(0x8000, latche);
	setprg16(0xc000, ~0);
	setchr8(0);
}

void UNROM_Init(CartInfo *info) {
	Latch_Init(info, UNROMSync, 0, 0x8000, 0xFFFF, 0, info->ines2 && info->submapper == 2);
}

//------------------ Map 3 ---------------------------

static void CNROMSync(void) {
	setchr8(latche);
	setprg32(0x8000, 0);
	setprg8r(0x10, 0x6000, 0);	// Hayauchy IGO uses 2Kb or RAM
}

void CNROM_Init(CartInfo *info) {
	Latch_Init(info, CNROMSync, 0, 0x8000, 0xFFFF, 1, info->ines2 && info->submapper == 2);
}

//------------------ Map 7 ---------------------------

static void ANROMSync() {
	setprg32(0x8000, latche & 0xF);
	setmirror(MI_0 + ((latche >> 4) & 1));
	setchr8(0);
}

// AxROM decodes PRG bank/mirroring on $8000-$FFFF only. The previous
// 0x4020-0xFFFF window swallowed $6000 blargg-protocol writes as latch
// updates (bntest saw open-bus $6000 and never completed).
// wram=1 maps $6000-$7FFF as RAM so the blargg $6000 result protocol works
// (header typically has no WRAM; this is emulator-side compatibility RAM).
void ANROM_Init(CartInfo *info) {
	Latch_Init(info, ANROMSync, 0, 0x8000, 0xFFFF, 1, 0);
}

//------------------ Map 8 ---------------------------

static void M8Sync() {
	setprg16(0x8000, latche >> 3);
	setprg16(0xc000, 1);
	setchr8(latche & 3);
}

void Mapper8_Init(CartInfo *info) {
	Latch_Init(info, M8Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 11 ---------------------------

static void M11Sync(void) {
	setprg32(0x8000, latche & 0xF);
	setchr8(latche >> 4);
}

void Mapper11_Init(CartInfo *info) {
	Latch_Init(info, M11Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

void Mapper144_Init(CartInfo *info) {
	Latch_Init(info, M11Sync, 0, 0x8001, 0xFFFF, 0, 0);
}

//------------------ Map 13 ---------------------------

static void CPROMSync(void) {
	setchr4(0x0000, 0);
	setchr4(0x1000, latche & 3);
	setprg32(0x8000, 0);
}

void CPROM_Init(CartInfo *info) {
	Latch_Init(info, CPROMSync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 29 ---------------------------	//Used by Glider, http://www.retrousb.com/product_info.php?cPath=30&products_id=58

static void M29Sync() {
	setprg16(0x8000, (latche & 0x1C) >> 2);
	setprg16(0xc000, ~0);
	setchr8r(0, latche & 3);
	setprg8r(0x10, 0x6000, 0);
}

void Mapper29_Init(CartInfo *info) {
	Latch_Init(info, M29Sync, 0, 0x8000, 0xFFFF, 1, 0);
}


//------------------ Map 38 ---------------------------

static void M38Sync(void) {
	setprg32(0x8000, latche & 3);
	setchr8(latche >> 2);
}

void Mapper38_Init(CartInfo *info) {
	Latch_Init(info, M38Sync, 0, 0x7000, 0x7FFF, 0, 0);
}

//------------------ Map 66 ---------------------------

static void MHROMSync(void) {
	setprg32(0x8000, latche >> 4);
	setchr8(latche & 0xF);
}

void MHROM_Init(CartInfo *info) {
	Latch_Init(info, MHROMSync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 70 ---------------------------

static void M70Sync() {
	setprg16(0x8000, latche >> 4);
	setprg16(0xc000, ~0);
	setchr8(latche & 0xf);
}

void Mapper70_Init(CartInfo *info) {
	Latch_Init(info, M70Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 78 ---------------------------
/* Should be two separate emulation functions for this "mapper".  Sigh.  URGE TO KILL RISING. */
static void M78Sync() {
	setprg16(0x8000, (latche & 7));
	setprg16(0xc000, ~0);
	setchr8(latche >> 4);
	if (submapper == 3) {
		setmirror((latche >> 3) & 1);	
	} else {
		setmirror(MI_0 + ((latche >> 3) & 1));
	}
}

void Mapper78_Init(CartInfo *info) {
	Latch_Init(info, M78Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 86 ---------------------------

static void M86Sync(void) {
	setprg32(0x8000, (latche >> 4) & 3);
	setchr8((latche & 3) | ((latche >> 4) & 4));
}

void Mapper86_Init(CartInfo *info) {
	Latch_Init(info, M86Sync, ~0, 0x6000, 0x6FFF, 0, 0);
}

//------------------ Map 87 ---------------------------

static void M87Sync(void) {
	setprg32(0x8000, 0);
	setchr8(((latche >> 1) & 1) | ((latche << 1) & 2));
}

void Mapper87_Init(CartInfo *info) {
	Latch_Init(info, M87Sync, ~0, 0x6000, 0xFFFF, 0, 0);
}

//------------------ Map 89 ---------------------------

static void M89Sync(void) {
	setprg16(0x8000, (latche >> 4) & 7);
	setprg16(0xc000, ~0);
	setchr8((latche & 7) | ((latche >> 4) & 8));
	setmirror(MI_0 + ((latche >> 3) & 1));
}

void Mapper89_Init(CartInfo *info) {
	Latch_Init(info, M89Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 93 ---------------------------

static void SSUNROMSync(void) {
	setprg16(0x8000, latche >> 4);
	setprg16(0xc000, ~0);
	setchr8(0);
}

void SUNSOFT_UNROM_Init(CartInfo *info) {
	Latch_Init(info, SSUNROMSync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 94 ---------------------------

static void M94Sync(void) {
	setprg16(0x8000, latche >> 2);
	setprg16(0xc000, ~0);
	setchr8(0);
}

void Mapper94_Init(CartInfo *info) {
	Latch_Init(info, M94Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 97 ---------------------------

static void M97Sync(void) {
	setchr8(0);
	setprg16(0x8000, ~0);
	setprg16(0xc000, latche & 15);
	switch (latche >> 6) {
	case 0: break;
	case 1: setmirror(MI_H); break;
	case 2: setmirror(MI_V); break;
	case 3: break;
	}
	setchr8(((latche >> 1) & 1) | ((latche << 1) & 2));
}

void Mapper97_Init(CartInfo *info) {
	Latch_Init(info, M97Sync, ~0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 101 ---------------------------

static void M101Sync(void) {
	setprg32(0x8000, 0);
	setchr8(latche);
}

void Mapper101_Init(CartInfo *info) {
	Latch_Init(info, M101Sync, ~0, 0x6000, 0x7FFF, 0, 0);
}

//------------------ Map 107 ---------------------------

static void M107Sync(void) {
	setprg32(0x8000, (latche >> 1) & 3);
	setchr8(latche & 7);
}

void Mapper107_Init(CartInfo *info) {
	Latch_Init(info, M107Sync, ~0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 113 ---------------------------

static void M113Sync(void) {
	setprg32(0x8000, (latche >> 3) & 7);
	setchr8(((latche >> 3) & 8) | (latche & 7));
//	setmirror(latche>>7); // only for HES 6in1
}

void Mapper113_Init(CartInfo *info) {
	Latch_Init(info, M113Sync, 0, 0x4100, 0x7FFF, 0, 0);
}

//------------------ Map 140 ---------------------------

void Mapper140_Init(CartInfo *info) {
	Latch_Init(info, MHROMSync, 0, 0x6000, 0x7FFF, 0, 0);
}

//------------------ Map 152 ---------------------------

static void M152Sync() {
	setprg16(0x8000, (latche >> 4) & 7);
	setprg16(0xc000, ~0);
	setchr8(latche & 0xf);
	setmirror(MI_0 + ((latche >> 7) & 1));	/* Saint Seiya...hmm. */
}

void Mapper152_Init(CartInfo *info) {
	Latch_Init(info, M152Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 180 ---------------------------

static void M180Sync(void) {
	setprg16(0x8000, 0);
	setprg16(0xc000, latche);
	setchr8(0);
}

void Mapper180_Init(CartInfo *info) {
	Latch_Init(info, M180Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 184 ---------------------------

static void M184Sync(void) {
	setchr4(0x0000, latche);
	setchr4(0x1000, latche >> 4);
	setprg32(0x8000, 0);
}

void Mapper184_Init(CartInfo *info) {
	Latch_Init(info, M184Sync, 0, 0x6000, 0x7FFF, 0, 0);
}

//------------------ Map 203 ---------------------------

static void M203Sync(void) {
	setprg16(0x8000, (latche >> 2) & 3);
	setprg16(0xC000, (latche >> 2) & 3);
	setchr8(latche & 3);
}

void Mapper203_Init(CartInfo *info) {
	Latch_Init(info, M203Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ Map 218 ---------------------------

static void Mapper218_Power()
{
	//doesn't really matter
	SetReadHandler(0x6000, 0xFFFF, &CartBROB);
}

void Mapper218_Init(CartInfo *info)
{
	info->Power = &Mapper218_Power;

	//fixed PRG mapping
	setprg32(0x8000, 0);

	//this mapper is supposed to interpret the iNES header bits specially
	static const uint8 mirrorings[] = {MI_V,MI_H,MI_0,MI_1};
	SetupCartMirroring(mirrorings[info->mirrorAs2Bits],1,nullptr);

	//cryptic logic to effect the CHR RAM mappings by mapping 1k blocks to NTARAM according to how the pins are wired
	//this could be done by bit logic, but this is self-documenting
	static const uint8 mapping[] = {
		0,1,0,1,0,1,0,1, //mirrorAs2Bits==0
		0,0,1,1,0,0,1,1, //mirrorAs2Bits==1
		0,0,0,0,1,1,1,1, //mirrorAs2Bits==2
		0,0,0,0,0,0,0,0  //mirrorAs2Bits==3
	};
	//Mapper 218 wires CHR-RAM's 1K pages into NTARAM: each entry is an OFFSET
	//base pointer (*0x400 = 1K page stride, - i*0x400 = in-page compensation),
	//so the PPU's unmasked 12-bit CHR index lands inside NTARAM[0x800].  The old
	//form used the page number as a byte offset and ran past the array
	//(upstream issue #851 segfault).  Fix is upstream commit 6738471, verbatim.
	for(int i=0;i<8;i++)
		VPageR[i] = &NTARAM[mapping[info->mirrorAs2Bits*8+i] * 0x400] - i * 0x400;

	PPUCHRRAM = 0xFF;
}

//------------------ Map 240 ---------------------------

static void M240Sync(void) {
	setprg8r(0x10, 0x6000, 0);
	setprg32(0x8000, latche >> 4);
	setchr8(latche & 0xF);
}

void Mapper240_Init(CartInfo *info) {
	Latch_Init(info, M240Sync, 0, 0x4020, 0x5FFF, 1, 0);
}

//------------------ Map 241 ---------------------------
// Mapper 7 mostly, but with SRAM or maybe prot circuit
// figure out, which games do need 5xxx area reading

static void M241Sync(void) {
	setchr8(0);
	setprg8r(0x10, 0x6000, 0);
	if (latche & 0x80)
		setprg32(0x8000, latche | 8);	// no 241 actually, but why not afterall?
	else
		setprg32(0x8000, latche);
}

void Mapper241_Init(CartInfo *info) {
	Latch_Init(info, M241Sync, 0, 0x8000, 0xFFFF, 1, 0);
}

//------------------ A65AS ---------------------------

// actually, there is two cart in one... First have extra mirroring
// mode (one screen) and 32K bankswitching, second one have only
// 16 bankswitching mode and normal mirroring... But there is no any
// correlations between modes and they can be used in one mapper code.

static void BMCA65ASSync(void) {
	if (latche & 0x40)
		setprg32(0x8000, (latche >> 1) & 0x0F);
	else {
		setprg16(0x8000, ((latche & 0x30) >> 1) | (latche & 7));
		setprg16(0xC000, ((latche & 0x30) >> 1) | 7);
	}
	setchr8(0);
	if (latche & 0x80)
		setmirror(MI_0 + (((latche >> 5) & 1)));
	else
		setmirror(((latche >> 3) & 1) ^ 1);
}

void BMCA65AS_Init(CartInfo *info) {
	Latch_Init(info, BMCA65ASSync, 0, 0x8000, 0xFFFF, 0, 0);
}

//------------------ BMC-11160 ---------------------------
// Simple BMC discrete mapper by TXC

static void BMC11160Sync(void) {
	uint32 bank = (latche >> 4) & 7;
	setprg32(0x8000, bank);
	setchr8((bank << 2) | (latche & 3));
	setmirror((latche >> 7) & 1);
}

void BMC11160_Init(CartInfo *info) {
	Latch_Init(info, BMC11160Sync, 0, 0x8000, 0xFFFF, 0, 0);
}

// ---------------------------------------------------------------------------
// v1.7 Phase E: NromCart subclass.
//
// NROM's legacy init is split between NROM_Init (sets info->Power =
// NROMPower, info->Close = LatchClose, allocates the 8KiB WRAM, registers
// SFORMAT) and NROMPower (does the actual setprg*/setchr*/SetReadHandler
// setup). Both are invoked from iNES_Init -> iNESLoad BEFORE the v1.7 cart
// factory runs. The cart subclass's on_power() therefore does NOT call
// NROM_Init again (it was already called once during iNES_Init, and a
// second call would duplicate the SFORMAT entry and free the original
// WRAM pointer). Instead, on_power() calls info->Power() to fire NROMPower
// after the v1.7 cart factory has redirected info->Power to
// CartInfo_PowerForward.
//
// The flow for an NROM iNES ROM in v1.7:
//   1. iNESInit -> NROM_Init (registers SFORMAT, sets info->Power =
//      NROMPower, info->Close = LatchClose).
//   2. v1.7 factory block: cart_obj = NromCart; info->Power =
//      CartInfo_PowerForward; info->Close = CartInfo_CloseForward.
//   3. PowerNES -> iNESCart.Power() -> CartInfo_PowerForward ->
//      cart_obj->on_power() = NromCart::on_power() -> info->Power() ->
//      NROMPower (set during step 1).
// ---------------------------------------------------------------------------

#include "boards/nrom_cart.h"
#include "boards/datalatch_carts.h"
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"

namespace fceu11 {

#if FCEUX11_MAPPER0_LEGACY
void NromCart::on_power() noexcept {
	// v1.15 B.1: Direct call to the legacy power body — no function pointer
	// indirection. NROM_Init was already called during iNES_Init (registers
	// SFORMAT, allocates WRAM, sets up PRG/CHR mapping). on_power() only
	// needs to fire the bank-switching + read/write handler setup.
	// v2.0.10 P2: the body is now NromPowerLegacy(); the rust backend has its
	// own RustNromCart and never reaches this class.
	NromPowerLegacy();
}
#endif  // FCEUX11_MAPPER0_LEGACY

// v1.8 Masonry §6.1: NromCart::save_mapper_state() — NROM has no
// mapper-internal registers (PRG is fixed, CHR is fixed, mirror is set
// during Power).  Capture the mirror mode + WRAM size + battery flag from
// the base Cart class so the byte-diff detects accidental mirroring/ROM-
// metadata regressions.
std::vector<uint8_t> NromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(16);
	pack_u32(out, mapper_number());                  // 0
	pack_u32(out, static_cast<uint32_t>(mirror_raw()));
	pack_u32(out, static_cast<uint32_t>(wram_size()));
	pack_u32(out, static_cast<uint32_t>(battery_wram_size()));
	return out;  // 16 bytes
}

// v1.8 Masonry Phase E.2 step 2a: UNROM/CNROM/ANROM/CPROM all read the
// shared file-scope `latche` byte.  Capture: mapper_number + mirror +
// WRAM (4 metadata bytes from CartStrategyA) + latche (1 byte) + padding
// to keep body size aligned.  Total 21 bytes.  Replaces the
// MapperStrategyA default for these four mappers.
std::vector<uint8_t> UnromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(21);
	out.push_back(0x02);                              // mapper 2
	uint8 mirror = 0;
	switch (mirror_raw()) {
		uint8 raw = static_cast<uint8_t>(mirror_raw());
		mirror = (raw == 0) ? 0x00 : (raw == 1) ? 0x01 : 0xFF;
	}
	out.push_back(mirror);
	out.push_back(static_cast<uint8_t>(wram_size() & 0xFF));
	out.push_back(static_cast<uint8_t>(battery_wram_size() & 0xFF));
	// 4 bytes of header so far -- pad to 8 for 8-byte alignment of state.
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	// 12 bytes used.  bank + aux registers...
	out.push_back(latche);                            // 12: bank
	for (int i = 0; i < 8; ++i) out.push_back(0x00);   // 13..20: future IRQs/reserved
	return out;  // 21 bytes
}

std::vector<uint8_t> CnromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(21);
	out.push_back(0x03);                              // mapper 3
	out.push_back(0x00);                              // mirror: NROM-style (CNROM is fixed)
	out.push_back(0x00);                              // WRAM size
	out.push_back(0x00);                              // battery WRAM size
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	out.push_back(latche);                            // CHR bank
	for (int i = 0; i < 8; ++i) out.push_back(0x00);
	return out;  // 21 bytes
}

std::vector<uint8_t> AnromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(21);
	out.push_back(0x07);                              // mapper 7
	out.push_back(0xFF);                              // mirror: ANROM does its own
	out.push_back(0x00);
	out.push_back(0x00);
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	out.push_back(latche);                            // PRG bank + mirror high bit
	for (int i = 0; i < 8; ++i) out.push_back(0x00);
	return out;  // 21 bytes
}

std::vector<uint8_t> CpromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(21);
	out.push_back(0x0D);                              // mapper 13
	out.push_back(0x00);
	out.push_back(0x00);
	out.push_back(0x00);
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	out.push_back(latche);                            // CHR bank register
	for (int i = 0; i < 8; ++i) out.push_back(0x00);
	return out;  // 21 bytes
}

// v1.8 Masonry Phase E.2 step 9.1: ColorDreams (mapper 11) and GNROM
// (mapper 66) share datalatch.cpp's Latch infrastructure.  Their
// save_mapper_state bodies mirror the UNROM/CNROM/ANROM/CPROM pattern from
// step 2a (MapperStrategyA 16-byte default + 1-byte latche = 17 bytes).
// The Cart subclass declarations live in src/boards/simple_carts.h.
std::vector<uint8_t> ColorDreamsCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(17);
	out.push_back(0x0B);                              // mapper 11
	out.push_back(0x00);
	out.push_back(0x00);
	out.push_back(0x00);
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	out.push_back(latche);                            // CHR bank low / PRG bank high
	for (int i = 0; i < 8; ++i) out.push_back(0x00);
	return out;  // 17 bytes
}

std::vector<uint8_t> GnromCart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out;
	out.reserve(17);
	out.push_back(0x42);                              // mapper 66
	out.push_back(0x00);
	out.push_back(0x00);
	out.push_back(0x00);
	for (int i = 0; i < 4; ++i) out.push_back(0x00);
	out.push_back(latche);                            // PRG bank + CHR bank nibbles
	for (int i = 0; i < 8; ++i) out.push_back(0x00);
	return out;  // 17 bytes
}

// v1.8 Masonry Phase E.2 step 9.2: 7 more Latch-family mappers (70, 78,
// 86, 87, 89, 94, 97) in datalatch.cpp.  All share the same 17-byte body
// layout: 4-byte mapper/mirror/wram/battery + 4 padding + 1-byte latche
// + 8-byte reserved future state.  Same pattern as ColorDreams/Gnrom
// above.
std::vector<uint8_t> Mapper70Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(70); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper78Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(78); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper86Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(86); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper87Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(87); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper89Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(89); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper94Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(94); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

std::vector<uint8_t> Mapper97Cart::save_mapper_state() const noexcept {
	std::vector<uint8_t> out; out.reserve(17);
	out.push_back(97); out.push_back(0); out.push_back(0); out.push_back(0);
	for (int i = 0; i < 4; ++i) out.push_back(0);
	out.push_back(latche);
	for (int i = 0; i < 8; ++i) out.push_back(0);
	return out;
}

namespace {

// v1.8 Masonry §2: MapperEntryRegister static instance for NROM (mapper 0).
// Replaces the v1.7 `case 0:` branch in create_cart_for_mapper() with a
// registry lookup.  v1.9 Chronicle will reuse the same pattern for the
// remaining 166 board files.
//
// v2.0.10 mapper0→Rust P2: the factory now picks by the load-time backend
// snapshot. `legacy_init` still points at NROM_Init, which is the trampoline
// in src/mapper0_rust.cpp — the symbol every loader table already names.
static MapperEntryRegister kNromRegister{
    MapperEntry{
        /*mapper_number=*/0,
        /*name=*/"NROM",
        /*legacy_init=*/&NROM_Init,
        /*factory=*/[](Bus& bus) -> std::unique_ptr<Mapper> {
            if (mapper_backend() == static_cast<int>(MapperBackend::Rust)) {
                return std::make_unique<RustNromCart>(bus);
            }
#if FCEUX11_MAPPER0_LEGACY
            return std::make_unique<NromCart>(bus);
#else
            return nullptr;
#endif
        }
    }
};

// v1.8 Masonry Phase D.4: simple P0 latch mappers (UNROM/CNROM/ANROM/CPROM).
// Phase D.11 re-enables the registration (was previously guarded by #if 0
// pending a build break fix; the cart.h forward decl added in Phase D.11
// closes the gap so the registration compiles cleanly).
static MapperEntryRegister kUnromRegister{
    MapperEntry{2, "UNROM", &UNROM_Init,
        [](Bus& bus) { return std::make_unique<UnromCart>(bus); }}
};
static MapperEntryRegister kCnromRegister{
    MapperEntry{3, "CNROM", &CNROM_Init,
        [](Bus& bus) { return std::make_unique<CnromCart>(bus); }}
};
static MapperEntryRegister kAnromRegister{
    MapperEntry{7, "ANROM", &ANROM_Init,
        [](Bus& bus) { return std::make_unique<AnromCart>(bus); }}
};
static MapperEntryRegister kCpromRegister{
    MapperEntry{13, "CPROM", &CPROM_Init,
        [](Bus& bus) { return std::make_unique<CpromCart>(bus); }}
};

// v1.8 Masonry Phase E.2 step 9.1: ColorDreams (mapper 11) and GNROM
// (mapper 66) complete the P0 batch step 1 missed.  Both live in
// src/boards/datalatch.cpp's Latch_* family; their Cart subclasses share
// the 16-byte MapperStrategyA default + 1-byte latche body layout.
static MapperEntryRegister kColordreamsRegister{
    MapperEntry{11, "Color Dreams", &Mapper11_Init,
        [](Bus& bus) { return std::make_unique<ColorDreamsCart>(bus); }}
};
static MapperEntryRegister kGnromRegister{
    MapperEntry{66, "MHROM (GNROM)", &MHROM_Init,
        [](Bus& bus) { return std::make_unique<GnromCart>(bus); }}
};

// v1.8 Masonry Phase E.2 step 9.2: 7 more Latch-family P1 mappers (70, 78,
// 86, 87, 89, 94, 97).  All in src/boards/datalatch.cpp's Latch_* family;
// Cart subclasses inherit MapperStrategyA and capture the shared latche byte.
static MapperEntryRegister kMapper70Register{
    MapperEntry{70, "BA KAMEN DISCRETE", &Mapper70_Init,
        [](Bus& bus) { return std::make_unique<Mapper70Cart>(bus); }}
};
static MapperEntryRegister kMapper78Register{
    MapperEntry{78, "Irem 74HC161/32", &Mapper78_Init,
        [](Bus& bus) { return std::make_unique<Mapper78Cart>(bus); }}
};
static MapperEntryRegister kMapper86Register{
    MapperEntry{86, "JALECO JF-13", &Mapper86_Init,
        [](Bus& bus) { return std::make_unique<Mapper86Cart>(bus); }}
};
static MapperEntryRegister kMapper87Register{
    MapperEntry{87, "74*139/74 DISCRETE", &Mapper87_Init,
        [](Bus& bus) { return std::make_unique<Mapper87Cart>(bus); }}
};
static MapperEntryRegister kMapper89Register{
    MapperEntry{89, "SUNSOFT-3", &Mapper89_Init,
        [](Bus& bus) { return std::make_unique<Mapper89Cart>(bus); }}
};
static MapperEntryRegister kMapper94Register{
    MapperEntry{94, "HVC-UN1ROM", &Mapper94_Init,
        [](Bus& bus) { return std::make_unique<Mapper94Cart>(bus); }}
};
static MapperEntryRegister kMapper97Register{
    MapperEntry{97, "IREM TAM-S1", &Mapper97_Init,
        [](Bus& bus) { return std::make_unique<Mapper97Cart>(bus); }}
};

// v1.8 Masonry Phase E.2 step 9.3: mapper 93 (SUNSOFT-3R) shares
// SUNSOFT_UNROM_Init with mapper 89.  Cart subclass uses MapperStrategyA
// default body (16 bytes).
static MapperEntryRegister kMapper93Register{
    MapperEntry{93, "SUNSOFT-3R", &SUNSOFT_UNROM_Init,
        [](Bus& bus) { return std::make_unique<Mapper93Cart>(bus); }}
};

}  // namespace

} // namespace fceu11

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper38Register{
    MapperEntry{38, "Bit Corp (Crime Busters)", &Mapper38_Init,
        [](Bus& bus) { return std::make_unique<Mapper38Cart>(bus); }}
};
}  // namespace
}  // namespace fceu11
