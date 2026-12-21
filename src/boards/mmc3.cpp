/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 1998 BERO
 *  Copyright (C) 2003 Xodnizel
 *  Mapper 12 code Copyright (C) 2003 CaH4e3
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

/*  Legacy MMC3 kernel + external registrations (MMC3 P4).
 *  iNES mappers: 4,12,37,44,45,47,49,52,74,76,114,115,118,119,134,165,191,192,
 *  194,195,196,197,198,205,245,249,250,254,361,366,406; UNIF boards: see
 *  unif_bmap.h (16 names). The 41 Init bodies migrated to Rust in P2-P4; this
 *  file keeps only the legacy kernel for the 28 external .cpp callers plus the
 *  116 / 199 registrations.
 */

#include "mapinc_mmc3.h"
#include "../ppu.h"
#include "../unif.h"
#include "mmc3.h"
#include "../ines.h"     // Mapper191_Init / Mapper199_Init declarations
#include "mapper_mmc3_rust.h"   // G12 ② process-cell accessors (bridge wraps the ABI)

#include <cstdarg>
#include <cstdio>
#include <cstdlib>

// ----------------------------------------------------------------------------
// MMC3 instrument probe (Phase 3 Step 3.2, Bucket A — 2026-08-04).
//
// Env-gated, zero-intrusion probe for MMC3 IRQ counter / A12 clocking /
// scanline timing. Activated by setting FCEUX11_MMC3_PROBE=1 in the
// environment (restart required). Silent otherwise (ctest 34/34 unaffected).
// Probe data collected under docs/history/surveys/mmc3/.
//
// Targets the 12 MMC3 blargg FAILs from Step 3.1 baseline:
//   0x02 x 6 — IRQ counter reload / set-on-0 (mmc3_2/5/6 + v2_2/5/6)
//   0x03 x 2 — A12 clocking via PPUADDR (mmc3_1/v2_1)
//   0x04 x 2 — A12 clocking via PPUADDR write (mmc3_3/v2_3)
//   0x09 x 2 — scanline 0 IRQ timing (mmc3_4/v2_4)
// ----------------------------------------------------------------------------
static bool mmc3_probe_on() {
    static const bool on = []() {
        const char* e = std::getenv("FCEUX11_MMC3_PROBE");
        return e && e[0] == '1' && e[1] == '\0';
    }();
    return on;
}

static void mmc3_probe_log(const char* tag, const char* fmt, ...) {
    if (!mmc3_probe_on()) return;
    std::fprintf(stderr, "[MMC3_PROBE %s] ", tag);
    va_list args;
    va_start(args, fmt);
    std::vfprintf(stderr, fmt, args);
    va_end(args);
    std::fputc('\n', stderr);
}

uint8 MMC3_cmd;
uint8 kt_extra;
uint8 *WRAM;
static FceuMallocPtr WRAM_owner;  // v0.3.6: RAII owner; FCEU_gfree on destruction
uint32 WRAMSIZE;
uint8 *CHRRAM;
static FceuMallocPtr CHRRAM_owner;  // v0.3.6: RAII owner; FCEU_gfree on destruction
uint32 CHRRAMSIZE;
FCEUX11_MAPPER_HOT uint8 DRegBuf[8];
FCEUX11_MAPPER_HOT uint8 EXPREGS[8];	/* For bootleg games, mostly. */
uint8 A000B, A001B;
// G12 ②: the legacy static is now an alias of the Rust-owned process cell.
uint8& mmc3opts = *fceu11::Mmc3ProcessCellOpts();

#undef IRQCount
#undef IRQLatch
#undef IRQa
uint8 IRQCount, IRQLatch, IRQa;
uint8 IRQReload;

static SFORMAT MMC3_StateRegs[] =
{
	{ DRegBuf, 8, "REGS" },
	{ &MMC3_cmd, 1, "CMD" },
	{ &A000B, 1, "A000" },
	{ &A001B, 1, "A001" },
	{ &IRQReload, 1, "IRQR" },
	{ &IRQCount, 1, "IRQC" },
	{ &IRQLatch, 1, "IRQL" },
	{ &IRQa, 1, "IRQA" },
	{ 0 }
};

// G12 ②: same address as the Rust-owned process-level isRevB cell.
static int& isRevB = *reinterpret_cast<int*>(
	fceu11::Mmc3ProcessCellIsRevB());

void (*pwrap)(uint32 A, uint8 V);
void (*cwrap)(uint32 A, uint8 V);
void (*mwrap)(uint8 V);

void GenMMC3Power(void);
void FixMMC3PRG(int V);
void FixMMC3CHR(int V);

void GenMMC3_Init(CartInfo *info, int prg, int chr, int wram, int battery);

// ----------------------------------------------------------------------
// ------------------------- Generic MM3 Code ---------------------------
// ----------------------------------------------------------------------

void FixMMC3PRG(int V) {
	if (V & 0x40) {
		pwrap(0xC000, DRegBuf[6]);
		pwrap(0x8000, ~1);
	} else {
		pwrap(0x8000, DRegBuf[6]);
		pwrap(0xC000, ~1);
	}
	pwrap(0xA000, DRegBuf[7]);
	pwrap(0xE000, ~0);
}

void FixMMC3CHR(int V) {
	int cbase = (V & 0x80) << 5;

	cwrap((cbase ^ 0x000), DRegBuf[0] & (~1));
	cwrap((cbase ^ 0x400), DRegBuf[0] | 1);
	cwrap((cbase ^ 0x800), DRegBuf[1] & (~1));
	cwrap((cbase ^ 0xC00), DRegBuf[1] | 1);

	cwrap(cbase ^ 0x1000, DRegBuf[2]);
	cwrap(cbase ^ 0x1400, DRegBuf[3]);
	cwrap(cbase ^ 0x1800, DRegBuf[4]);
	cwrap(cbase ^ 0x1c00, DRegBuf[5]);

	if (mwrap) mwrap(A000B);
}

void MMC3RegReset(void) {
	IRQCount = IRQLatch = IRQa = MMC3_cmd = 0;

	DRegBuf[0] = 0;
	DRegBuf[1] = 2;
	DRegBuf[2] = 4;
	DRegBuf[3] = 5;
	DRegBuf[4] = 6;
	DRegBuf[5] = 7;
	DRegBuf[6] = 0;
	DRegBuf[7] = 1;

// KT-008 boards hack 2-in-1, TODO assign to new ines mapper, most dump of KT-boards on the net are mapper 4, so need database or goodnes fix support
	kt_extra = 0;

	FixMMC3PRG(0);
	FixMMC3CHR(0);
}

DECLFW(MMC3_CMDWrite) {
//	FCEU_printf("bs %04x %02x\n",A,V);
	switch (A & 0xE001) {
	case 0x8000:
		if ((V & 0x40) != (MMC3_cmd & 0x40))
			FixMMC3PRG(V);
		if ((V & 0x80) != (MMC3_cmd & 0x80))
			FixMMC3CHR(V);
		MMC3_cmd = V;
		break;
	case 0x8001:
	{
		int cbase = (MMC3_cmd & 0x80) << 5;
		DRegBuf[MMC3_cmd & 0x7] = V;
		switch (MMC3_cmd & 0x07) {
		case 0:
			cwrap((cbase ^ 0x000), V & (~1));
			cwrap((cbase ^ 0x400), V | 1);
			break;
		case 1:
			cwrap((cbase ^ 0x800), V & (~1));
			cwrap((cbase ^ 0xC00), V | 1);
			break;
		case 2:
			cwrap(cbase ^ 0x1000, V);
			break;
		case 3:
			cwrap(cbase ^ 0x1400, V);
			break;
		case 4:
			cwrap(cbase ^ 0x1800, V);
			break;
		case 5:
			cwrap(cbase ^ 0x1C00, V);
			break;
		case 6:
			if (MMC3_cmd & 0x40)
				pwrap(0xC000, V);
			else
				pwrap(0x8000, V);
			break;
		case 7:
			pwrap(0xA000, V);
			break;
		}
		break;
	}
	case 0xA000:
		if (mwrap) mwrap(V);
		break;
	case 0xA001:
		A001B = V;
		break;
	}
}

DECLFW(MMC3_IRQWrite) {
//	FCEU_printf("%04x:%04x\n",A,V);
	mmc3_probe_log("IRQWRITE", "addr=%04X val=%02X sub=%04X",
		A, V, A & 0xE001);
	switch (A & 0xE001) {
	case 0xC000: IRQLatch = V; break;
	case 0xC001: IRQReload = 1; break;
	case 0xE000: X6502_IRQEnd(FCEU_IQEXT); IRQa = 0; break;
	case 0xE001: IRQa = 1; break;
	}
}

// KT-008 boards hack 2-in-1, TODO assign to new ines mapper, most dump of KT-boards on the net are mapper 4, so need database or goodnes fix support
DECLFW(KT008HackWrite) {
//	FCEU_printf("%04x:%04x\n",A,V);
	switch (A & 3) {
	case 0: {
			if (V == 0x27)			// FF Xn hack! one more mapper in one
				kt_extra = 0;
			else
				kt_extra = V;
			FixMMC3PRG(MMC3_cmd);
			break;
	}
	case 1: break;	// unk
	case 2: break;	// unk
	case 3: break;	// unk
	}
}

static void ClockMMC3Counter(void) {
	int count = IRQCount;
	const uint8 latch_before = IRQLatch;
	const uint8 reload_before = IRQReload;
	const uint8 enabled_before = IRQa;
	const int sl = g_cpu.scanline();
	const int cyc = g_cpu.timestamp() & 0x07;
	mmc3_probe_log("CLOCK_PRE", "sl=%d cyc=%d count=%u latch=%u reload=%u enabled=%u",
		sl, cyc, count, latch_before, reload_before, enabled_before);
	if (!count || IRQReload) {
		IRQCount = IRQLatch;
		IRQReload = 0;
	} else
		IRQCount--;
	if ((count | isRevB) && !IRQCount) {
		if (IRQa) {
			mmc3_probe_log("CLOCK_IRQ",
				"sl=%d cyc=%d count_was=%u reload=%d isRevB=%d latch=%u",
				sl, cyc, count, reload_before, isRevB, latch_before);
			X6502_IRQBegin(FCEU_IQEXT);
		}
	}
	mmc3_probe_log("CLOCK_POST", "sl=%d cyc=%d count_after=%u reload_after=%u",
		sl, cyc, IRQCount, IRQReload);
}

static void MMC3_hb(void) {
	mmc3_probe_log("HB_PRE", "sl=%d cyc=%d IRQCount=%u IRQLatch=%u IRQa=%u",
		g_cpu.scanline(), g_cpu.timestamp() & 0x07, IRQCount, IRQLatch, IRQa);
	ClockMMC3Counter();
}

static void MMC3_hb_KickMasterHack(void) {
	if (g_cpu.scanline_ref() == 238) ClockMMC3Counter();
	ClockMMC3Counter();
}

static void MMC3_hb_PALStarWarsHack(void) {
	if (g_cpu.scanline_ref() == 240) ClockMMC3Counter();
	ClockMMC3Counter();
}

void GenMMC3Restore(int version) {
	FixMMC3PRG(MMC3_cmd);
	FixMMC3CHR(MMC3_cmd);
}

static void GENCWRAP(uint32 A, uint8 V) {
	setchr1(A, V);			// Business Wars NEEDS THIS for 8K CHR-RAM
}

static void GENPWRAP(uint32 A, uint8 V) {
// [NJ102] Mo Dao Jie (C) has 1024Mb MMC3 BOARD, maybe something other will be broken
// also HengGe BBC-2x boards enables this mode as default board mode at boot up
	setprg8(A, (V & 0x7F) | ((kt_extra & 4) << 4));
// KT-008 boards hack 2-in-1, TODO assign to new ines mapper, most dump of KT-boards on the net are mapper 4, so need database or goodnes fix support
}

static void GENMWRAP(uint8 V) {
	A000B = V;
	setmirror((V & 1) ^ 1);
}

static void GENNOMWRAP(uint8 V) {
	A000B = V;
}

static DECLFW(MBWRAMMMC6) {
	WRAM[A & 0x3ff] = V;
}

static DECLFR(MAWRAMMMC6) {
	return(WRAM[A & 0x3ff]);
}

void GenMMC3Power(void) {
	if (UNIFchrrama) setchr8(0);

	SetWriteHandler(0x8000, 0xBFFF, MMC3_CMDWrite);
	SetWriteHandler(0xC000, 0xFFFF, MMC3_IRQWrite);
	SetReadHandler(0x8000, 0xFFFF, CartBR);

// KT-008 boards hack 2-in-1, TODO assign to new ines mapper, most dump of KT-boards on the net are mapper 4, so need database or goodnes fix support
	SetWriteHandler(0x5000,0x5FFF, KT008HackWrite);

	A001B = A000B = 0;
	setmirror(1);
	if (mmc3opts & 1) {
		if (WRAMSIZE == 1024) {
			FCEU_CheatAddRAM(1, 0x7000, WRAM);
			SetReadHandler(0x7000, 0x7FFF, MAWRAMMMC6);
			SetWriteHandler(0x7000, 0x7FFF, MBWRAMMMC6);
		} else {
			FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM);
			SetWriteHandler(0x6000, 0x6000 + ((WRAMSIZE - 1) & 0x1fff), CartBW);
			SetReadHandler(0x6000, 0x6000 + ((WRAMSIZE - 1) & 0x1fff), CartBR);
			setprg8r(0x10, 0x6000, 0);
		}
		if (!(mmc3opts & 2))
			FCEU_MemoryRand(WRAM, WRAMSIZE, true);
	}
	MMC3RegReset();
	if (CHRRAM)
		FCEU_MemoryRand(CHRRAM, CHRRAMSIZE, true);
}

static void GenMMC3Close(void) {
	CHRRAM_owner.reset();  // v0.3.6: RAII owner frees via FCEU_gfree
	WRAM_owner.reset();  // v0.3.6: RAII owner frees via FCEU_gfree
	CHRRAM = WRAM = NULL;
}

void GenMMC3_Init(CartInfo *info, int prg, int chr, int wram, int battery) {
	pwrap = GENPWRAP;
	cwrap = GENCWRAP;
	mwrap = GENMWRAP;

	WRAMSIZE = wram << 10;

	PRGmask8[0] &= (prg >> 13) - 1;
	CHRmask1[0] &= (chr >> 10) - 1;
	CHRmask2[0] &= (chr >> 11) - 1;

	if (wram) {
		mmc3opts |= 1;
		WRAM_owner = FCEU_gmalloc_unique(WRAMSIZE);  // v0.3.6: RAII-wrapped
		WRAM = WRAM_owner.get();
		SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1);
		AddExState(WRAM, WRAMSIZE, 0, "WRAM");
	}

	if (battery) {
		mmc3opts |= 2;
		info->addSaveGameBuf( WRAM, WRAMSIZE );
	}

// KT-008 boards hack 2-in-1, TODO assign to new ines mapper, most dump of KT-boards on the net are mapper 4, so need database or goodnes fix support
	AddExState(&kt_extra, 1, 0, "KTEX");
	AddExState(MMC3_StateRegs, ~0, 0, 0);

	info->Power = GenMMC3Power;
	info->Reset = MMC3RegReset;
	info->Close = GenMMC3Close;

	if (info->CRC32 == 0x5104833e)		// Kick Master
		GameHBIRQHook = MMC3_hb_KickMasterHack;
	else if (info->CRC32 == 0x5a6860f1 || info->CRC32 == 0xae280e20)// Shougi Meikan '92/'93
		GameHBIRQHook = MMC3_hb_KickMasterHack;
	else if (info->CRC32 == 0xfcd772eb)	// PAL Star Wars, similar problem as Kick Master.
		GameHBIRQHook = MMC3_hb_PALStarWarsHack;
	else
		GameHBIRQHook = MMC3_hb;
	GameStateRestore = GenMMC3Restore;
}

// External board h2288.cpp depends on this legacy table (MMC3 P4: kept as a
// shared helper alongside the legacy kernel).
uint8 m114_perm[8] = { 0, 3, 1, 5, 6, 7, 2, 4 };

#include "boards/mmc3_variants_carts.h"
#include "boards/registry.h"
#include "simple_carts.h"

// Mapper 199's power function lives in boards/199.cpp and mapper 116's in
// boards/116.cpp. The loader overwrites info->Power with
// CartInfo_PowerForward, so the v1.8 Cart subclasses call them directly.
extern void M199Power(void);
extern void UNLSL12Power(void);

namespace fceu11 {

void Mapper199Cart::on_power() noexcept {
	M199Power();
}

void Mapper116Cart::on_power() noexcept {
	UNLSL12Power();
}

namespace {

// The two external legacy MMC3-derived boards stay on the legacy kernel
// (MMC3 P4: the 28 external files are the preserved transition island).
static MapperEntryRegister kMapper116Register{
    MapperEntry{116, "MMC1/MMC3/VRC PIRATE", &UNLSL12_Init,
        [](Bus& bus) { return std::make_unique<Mapper116Cart>(bus); }}
};
static MapperEntryRegister kMapper199Register{
    MapperEntry{199, "Waixing DBZ variant", &Mapper199_Init,
        [](Bus& bus) { return std::make_unique<Mapper199Cart>(bus); }}
};

}  // namespace

} // namespace fceu11
