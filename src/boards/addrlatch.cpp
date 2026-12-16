/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2006 CaH4e3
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

// addrlatch.cpp — the addrlatch family (23 boards) on the Rust backend.
//
// Plan: docs/plans/FCEUX11-addrlatch族-Rust全量移植-构建计划-2026-12-14.md
//
// The family used to be one file-scope mechanism: a `uint16 latche`, one
// `Latch_Init` shared by all 23 boards, one `LatchPower`, one `LatchWrite`
// and 21 per-board `*Sync` bodies.  P2 moved the A class (58 / 59 / 60 / 61 /
// 92) to Rust and P3 moved the B class (14 iNES boards) and the C class (4
// UNIF-only boards), so the whole mechanism is gone: this file is now 23
// trampolines and 23 registrations.
//
// What the Rust side owns (src/rust/crates/fceux11-mapper/src/boards/
// addrlatch/):
//   * the **16-bit** latch word — the write handler stores the CPU *address*
//     of the write, not its value;
//   * the per-board sync bodies (hand-copied from the legacy code),
//   * the dipswitch byte (mapper 60 and UNIF 43272),
//   * the WRAM (mappers 227 and 242) and the battery flag,
//   * the state body (MapperStrategyA's 16-byte default).
//
// What stays on this side: the engine registration — the WRAM mapping, the
// battery buffer, the "WRAM" / "LATC" / "DIPSW" savestate chunks and the
// read/write handler tables — because those are engine APIs Rust cannot
// call.  The bridge is src/mapper_addrlatch_rust.cpp.
//
// The C class (UNIF-only) has no iNES mapper number, so the registry gives
// them the sentinel ids 302-305 (300/301 already belong to A65AS/11160):
// the registry stores them while `find_mapper` refuses ids >= 256, so an
// iNES cartridge can never reach them.  The UNIF loader resolves them
// through `find_mapper_by_init`, exactly like every other board.

#include "mapinc_bus.h"
#include "simple_carts.h"              // v1.8 Phase E.2 step 9.3
#include "mapper_addrlatch_rust.h"     // P2/P3: the Rust backend bridge
#include "ines.h"                     // the iNES board Init declarations
#include "unif.h"                     // the UNIF board Init declarations

namespace fceu11 {
namespace {

// ---- the A class (5 boards, registered by iNES mapper number) ------------
static MapperEntryRegister kMapper58Register{
    MapperEntry{58, "BMCGK192", &BMCGK192_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper59Register{
    MapperEntry{59, "Mapper 59", &Mapper59_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper60Register{
    MapperEntry{60, "BMCD1038", &BMCD1038_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper61Register{
    MapperEntry{61, "20-in-1 KAISER Rev. A", &Mapper61_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper92Register{
    MapperEntry{92, "JALECO JF-19", &Mapper92_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};

// ---- the B class (14 boards, registered by iNES mapper number) -----------
//
// These 14 boards were **not registered at all** before P3: their Init
// functions existed, but the loader refused them, so they had no cart, no
// state body and no golden.  P3 registers them for the first time, which
// is why the A1 list in mapper_load_test.cpp shrinks from 62 to 48.
static MapperEntryRegister kMapper174Register{
    MapperEntry{174, "NTDec 5-in-1", &Mapper174_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper200Register{
    MapperEntry{200, "Mapper 200", &Mapper200_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper201Register{
    MapperEntry{201, "Mapper 201", &Mapper201_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper202Register{
    MapperEntry{202, "Mapper 202", &Mapper202_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper204Register{
    MapperEntry{204, "Mapper 204", &Mapper204_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper212Register{
    MapperEntry{212, "Mapper 212", &Mapper212_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper213Register{
    MapperEntry{213, "Mapper 213", &Mapper213_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper214Register{
    MapperEntry{214, "Mapper 214", &Mapper214_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper217Register{
    MapperEntry{217, "Mapper 217", &Mapper217_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper227Register{
    MapperEntry{227, "Mapper 227", &Mapper227_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper229Register{
    MapperEntry{229, "Mapper 229", &Mapper229_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper231Register{
    MapperEntry{231, "Mapper 231", &Mapper231_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper242Register{
    MapperEntry{242, "Mapper 242", &Mapper242_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static MapperEntryRegister kMapper261Register{
    MapperEntry{261, "810544-CA-1", &BMC810544CA1_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};

// ---- the C class (4 UNIF-only boards, registered under sentinel ids) -----
static UnifMapperEntryRegister kBmc190in1Register{
    MapperEntry{302, "190in1", &BMC190in1_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static UnifMapperEntryRegister kUnl43272Register{
    MapperEntry{303, "43272", &UNL43272_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static UnifMapperEntryRegister kBmcG146Register{
    MapperEntry{304, "G-146", &BMCG146_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};
static UnifMapperEntryRegister kBmcNtd03Register{
    MapperEntry{305, "NTD-03", &BMCNTD03_Init,
        [](Bus& bus) { return std::make_unique<RustAddrLatchCart>(bus); }}
};

}  // namespace
}  // namespace fceu11

// ---------------------------------------------------------------------------
// The board Init functions the loaders call
// ---------------------------------------------------------------------------

// ---- the A class ---------------------------------------------------------
void BMCGK192_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 58); }
void Mapper59_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 59); }
void BMCD1038_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 60); }
void Mapper61_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 61); }
void Mapper92_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 92); }

// ---- the B class ---------------------------------------------------------
void Mapper174_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 174); }
void Mapper200_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 200); }
void Mapper201_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 201); }
void Mapper202_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 202); }
void Mapper204_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 204); }
void Mapper212_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 212); }
void Mapper213_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 213); }
void Mapper214_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 214); }
void Mapper217_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 217); }
void Mapper227_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 227); }
void Mapper229_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 229); }
void Mapper231_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 231); }
void Mapper242_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 242); }
void BMC810544CA1_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 261); }

// ---- the C class (UNIF-only; the Rust board code is the sentinel) -------
void BMC190in1_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 302); }
void UNL43272_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 303); }
void BMCG146_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 304); }
void BMCNTD03_Init(CartInfo *info) { fceu11::AddrLatchRustInit(info, 305); }
