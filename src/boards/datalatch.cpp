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
#include "../mapper0_rust.h"       // v2.0.10 P4: mapper 0 lives in Rust now
#include "../mapper_latch_rust.h"  // v2.1.1 datalatch P2: the Rust backend for 2/3/7/13


//------------------ Map 0 ---------------------------
//
// v2.0.10 mapper0→Rust P4: mapper 0 moved to Rust (src/mapper0_rust.cpp).
// The legacy C++ implementation and the NromCart subclass were deleted; the
// Rust backend's behaviour is pinned by the frozen fingerprint
// tests/fixtures/golden_mapper0_fingerprint.json (captured from the legacy
// implementation on 2026-12-06, before the deletion).
//
// The DEBUG_MAPPER write tracer was part of the legacy implementation and is
// gone with it.
//
// mapper Rust P3: the shared latch mechanism and its ten file-scope statics
// are gone too. Every board in this file is now a `LatchRustInit` trampoline
// and the family lives in `crates/fceux11-mapper`
// (`boards/latch/profiles.rs`). `addrlatch.cpp` keeps its own, unrelated,
// `Latch_Init`.

//------------------ Map 2 ---------------------------

void UNROM_Init(CartInfo *info) {
	// v2.1.1 datalatch P4: the legacy UNROMSync / Latch_Init path is gone.
	// The symbol stays here so the loader tables (ines_bmap.h /
	// unif_bmap.h) need no edit.
	fceu11::LatchRustInit(info, 2);
}

//------------------ Map 3 ---------------------------

void CNROM_Init(CartInfo *info) {
	// v2.1.1 datalatch P4: the legacy CNROMSync / Latch_Init path is gone.
	// The symbol stays here so the loader tables (ines_bmap.h /
	// unif_bmap.h) need no edit.
	fceu11::LatchRustInit(info, 3);
}

//------------------ Map 7 ---------------------------

// AxROM decodes PRG bank/mirroring on $8000-$FFFF only. The previous
// 0x4020-0xFFFF window swallowed $6000 blargg-protocol writes as latch
// updates (bntest saw open-bus $6000 and never completed).
// wram=1 maps $6000-$7FFF as RAM so the blargg $6000 result protocol works
// (header typically has no WRAM; this is emulator-side compatibility RAM).
// P4 moved the board to the Rust path: latch/axrom.rs reproduces this
// (default_wram() == true) -- do not "simplify" it away.
void ANROM_Init(CartInfo *info) {
	// v2.1.1 datalatch P4: the legacy ANROMSync / Latch_Init path is gone.
	// The symbol stays here so the loader tables (ines_bmap.h /
	// unif_bmap.h) need no edit.
	fceu11::LatchRustInit(info, 7);
}

//------------------ Map 8 ---------------------------

void Mapper8_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 8);
}

//------------------ Map 11 ---------------------------

void Mapper11_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 11);
}

void Mapper144_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 144);
}

//------------------ Map 13 ---------------------------

void CPROM_Init(CartInfo *info) {
	// v2.1.1 datalatch P4: the legacy CPROMSync / Latch_Init path is gone.
	// The symbol stays here so the loader tables (ines_bmap.h /
	// unif_bmap.h) need no edit.
	fceu11::LatchRustInit(info, 13);
}

//------------------ Map 29 ---------------------------	//Used by Glider, http://www.retrousb.com/product_info.php?cPath=30&products_id=58

void Mapper29_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 29);
}


//------------------ Map 38 ---------------------------

void Mapper38_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 38);
}

//------------------ Map 66 ---------------------------

void MHROM_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 66);
}

//------------------ Map 70 ---------------------------

void Mapper70_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 70);
}

//------------------ Map 78 ---------------------------
/* Should be two separate emulation functions for this "mapper".  Sigh.  URGE TO KILL RISING. */
void Mapper78_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 78);
}

//------------------ Map 86 ---------------------------

void Mapper86_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 86);
}

//------------------ Map 87 ---------------------------

void Mapper87_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 87);
}

//------------------ Map 89 ---------------------------

void Mapper89_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 89);
}

//------------------ Map 93 ---------------------------

void SUNSOFT_UNROM_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 93);
}

//------------------ Map 94 ---------------------------

void Mapper94_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 94);
}

//------------------ Map 97 ---------------------------

void Mapper97_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 97);
}

//------------------ Map 101 ---------------------------

void Mapper101_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 101);
}

//------------------ Map 107 ---------------------------

void Mapper107_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 107);
}

//------------------ Map 113 ---------------------------

void Mapper113_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 113);
}

//------------------ Map 140 ---------------------------

void Mapper140_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 140);
}

//------------------ Map 152 ---------------------------

void Mapper152_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 152);
}

//------------------ Map 180 ---------------------------

void Mapper180_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 180);
}

//------------------ Map 184 ---------------------------

void Mapper184_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 184);
}

//------------------ Map 203 ---------------------------

void Mapper203_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 203);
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

void Mapper240_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 240);
}

//------------------ Map 241 ---------------------------
// Mapper 7 mostly, but with SRAM or maybe prot circuit
// figure out, which games do need 5xxx area reading

void Mapper241_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 241);
}

//------------------ A65AS ---------------------------

// actually, there is two cart in one... First have extra mirroring
// mode (one screen) and 32K bankswitching, second one have only
// 16 bankswitching mode and normal mirroring... But there is no any
// correlations between modes and they can be used in one mapper code.

void BMCA65AS_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 300);
}

//------------------ BMC-11160 ---------------------------
// Simple BMC discrete mapper by TXC

void BMC11160_Init(CartInfo *info) {
	fceu11::LatchRustInit(info, 301);
}

// ---------------------------------------------------------------------------
// v2.0.10 mapper0→Rust P4: the legacy NromCart subclass is gone. Mapper 0 is
// implemented in Rust (src/mapper0_rust.cpp) and its behaviour is pinned by
// tests/fixtures/golden_mapper0_fingerprint.json.

// v2.0.10 mapper0→Rust P4: NromCart is gone (mapper 0 runs on Rust). The
// include of boards/nrom_cart.h and the NromCart member functions were
// removed with it.

#include "boards/datalatch_carts.h"
#include "boards/irem_txc_bit_carts.h"
#include "boards/registry.h"

namespace fceu11 {

namespace {

// v1.8 Masonry §2: MapperEntryRegister static instance for NROM (mapper 0).
// Replaces the v1.7 `case 0:` branch in create_cart_for_mapper() with a
// registry lookup.  v1.9 Chronicle will reuse the same pattern for the
// remaining 166 board files.
//
// v2.0.10 mapper0→Rust P4: mapper 0 is Rust-only now — the legacy C++ cart
// and the backend switch are gone. `legacy_init` still points at NROM_Init,
// which is the Rust-side entry point in src/mapper0_rust.cpp — the symbol
// every loader table already names.
static MapperEntryRegister kNromRegister{
    MapperEntry{
        /*mapper_number=*/0,
        /*name=*/"NROM",
        /*legacy_init=*/&NROM_Init,
        /*factory=*/[](Bus& bus) -> std::unique_ptr<Mapper> {
            return std::make_unique<RustNromCart>(bus);
        }
    }
};

// v1.8 Masonry Phase D.4: simple P0 latch mappers (UNROM/CNROM/ANROM/CPROM).
// Phase D.11 re-enables the registration (was previously guarded by #if 0
// pending a build break fix; the cart.h forward decl added in Phase D.11
// closes the gap so the registration compiles cleanly).
//
// v2.1.1 datalatch P4: the backend switch is gone.  One Rust class serves all
// four boards (the board identity lives in the Rust context).
static MapperEntryRegister kUnromRegister{
    MapperEntry{2, "UNROM", &UNROM_Init,
        [](Bus& bus) -> std::unique_ptr<Mapper> {
            return std::make_unique<RustLatchCart>(bus);
        }}
};
static MapperEntryRegister kCnromRegister{
    MapperEntry{3, "CNROM", &CNROM_Init,
        [](Bus& bus) -> std::unique_ptr<Mapper> {
            return std::make_unique<RustLatchCart>(bus);
        }}
};
static MapperEntryRegister kAnromRegister{
    MapperEntry{7, "ANROM", &ANROM_Init,
        [](Bus& bus) -> std::unique_ptr<Mapper> {
            return std::make_unique<RustLatchCart>(bus);
        }}
};
static MapperEntryRegister kCpromRegister{
    MapperEntry{13, "CPROM", &CPROM_Init,
        [](Bus& bus) -> std::unique_ptr<Mapper> {
            return std::make_unique<RustLatchCart>(bus);
        }}
};

// mapper Rust P3: ColorDreams (mapper 11) and GNROM (mapper 66). Their former
// cart subclasses are gone — `RustLatchCart` serves every board in the family,
// and the state body comes from the Rust profile (17 bytes here).
static MapperEntryRegister kColordreamsRegister{
    MapperEntry{11, "Color Dreams", &Mapper11_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kGnromRegister{
    MapperEntry{66, "MHROM (GNROM)", &MHROM_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};

// mapper Rust P3: 7 more Latch-family mappers (70, 78, 86, 87, 89, 94, 97),
// all served by `RustLatchCart` and the Rust profile table.
static MapperEntryRegister kMapper70Register{
    MapperEntry{70, "BA KAMEN DISCRETE", &Mapper70_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper78Register{
    MapperEntry{78, "Irem 74HC161/32", &Mapper78_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper86Register{
    MapperEntry{86, "JALECO JF-13", &Mapper86_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper87Register{
    MapperEntry{87, "74*139/74 DISCRETE", &Mapper87_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper89Register{
    MapperEntry{89, "SUNSOFT-3", &Mapper89_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper94Register{
    MapperEntry{94, "HVC-UN1ROM", &Mapper94_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper97Register{
    MapperEntry{97, "IREM TAM-S1", &Mapper97_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};

// v1.8 Masonry Phase E.2 step 9.3: mapper 93 (SUNSOFT-3R) shares
// SUNSOFT_UNROM_Init with mapper 89.  Cart subclass uses MapperStrategyA
// default body (16 bytes).
static MapperEntryRegister kMapper93Register{
    MapperEntry{93, "SUNSOFT-3R", &SUNSOFT_UNROM_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};

}  // namespace

} // namespace fceu11

namespace fceu11 {
namespace {
static MapperEntryRegister kMapper38Register{
    MapperEntry{38, "Bit Corp (Crime Busters)", &Mapper38_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};

// mapper Rust P3 ③: the 13 boards that v2.0.5's A1-a deliberately left
// unregistered. Registering them is what the plan's single-topology rule
// requires — and it is now mandatory, because their Power no longer exists in
// C++: `Mapper8_Init` and friends are pure `LatchRustInit` trampolines, so a
// board without a registry entry would have no working power routine.
//
// The two semantic changes this brings are registered in the plan (§2.8 #4):
// `Close` becomes "the WRAM is released at the next init" (not byte-visible),
// and these 13 numbers leave `kUnregisteredBoardPowerMappers`, which is what
// `mapper_load_test`'s A1-S1/S2 assert against.
static MapperEntryRegister kMapper8Register{
    MapperEntry{8, "Mapper 8", &Mapper8_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper29Register{
    MapperEntry{29, "RET-CUFROM", &Mapper29_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper101Register{
    MapperEntry{101, "Mapper 101", &Mapper101_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper107Register{
    MapperEntry{107, "MAGIC CORP A", &Mapper107_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper113Register{
    MapperEntry{113, "HACKER/SACHEN BOARD", &Mapper113_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper140Register{
    MapperEntry{140, "JALECO JF-11/14", &Mapper140_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper144Register{
    MapperEntry{144, "AGCI 50282", &Mapper144_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper152Register{
    MapperEntry{152, "Mapper 152", &Mapper152_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper180Register{
    MapperEntry{180, "Mapper 180", &Mapper180_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper184Register{
    MapperEntry{184, "Mapper 184", &Mapper184_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper203Register{
    MapperEntry{203, "Mapper 203", &Mapper203_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper240Register{
    MapperEntry{240, "Mapper 240", &Mapper240_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static MapperEntryRegister kMapper241Register{
    MapperEntry{241, "Mapper 241", &Mapper241_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};

// mapper Rust P3 ④: the two UNIF-only boards. They have no iNES mapper number,
// so they are registered under sentinel ids 300/301 — the registry stores them
// (capacity 512) while `find_mapper` deliberately refuses ids >= 256, so an
// iNES cartridge can never reach them. The UNIF loader resolves them through
// `find_mapper_by_init`, exactly like every other board.
//
// Before P3 these two had no cart at all: their `save_mapper_state()` was the
// default empty body. After this they have the 17-byte latch body like the
// rest of the family — a new baseline with no legacy anchor, which is why the
// plan records them separately (Q4/Q5).
static UnifMapperEntryRegister kA65ASRegister{
    MapperEntry{300, "A65AS", &BMCA65AS_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
static UnifMapperEntryRegister kBmc11160Register{
    MapperEntry{301, "11160", &BMC11160_Init,
        [](Bus& bus) { return std::make_unique<RustLatchCart>(bus); }}
};
}  // namespace
}  // namespace fceu11
