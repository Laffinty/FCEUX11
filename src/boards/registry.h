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
// registry.h - v1.8 Masonry §2 (Roadmap §8.4) MapperEntry static registry.
//
// Phase C: replaces v1.7's `create_cart_for_mapper` switch in cart_class.cpp
// with a per-board-file `kXxxRegister` static instance that calls
// MapperEntryRegister's constructor. The constructor stores the MapperEntry
// in a Meyers-singleton array indexed by mapper number.
//
// Lookup:
//   const MapperEntry* find_mapper(uint32_t number) noexcept;
//   const MapperEntry* find_mapper_by_name(const char* name) noexcept;
//
// Each board file (.cpp) that wants a Cart subclass dispatches via:
//
//   namespace {
//   static ::fceu11::MapperEntryRegister kNromRegister{
//       ::fceu11::MapperEntry{
//           /*mapper_number=*/0,
//           /*name=*/"NROM",
//           /*legacy_init=*/&NROM_Init,
//           /*factory=*/[](::fceu11::Bus& bus) {
//               return std::make_unique<NromCart>(bus);
//           }
//       }
//   };
//   }
//
// The factory lambda captures anything it needs (e.g. VRC6 captures the
// mapper number 24 or 26 so Vrc6Cart can dispatch to Mapper24_Init or
// Mapper26_Init inside its on_power()).

#ifndef FCEU11_BOARDS_REGISTRY_H
#define FCEU11_BOARDS_REGISTRY_H

#include <cstdint>
#include <cstddef>
#include <functional>
#include <memory>

#include "../cart_class.h"   // fceu11::Mapper, fceu11::Bus (forward decls)

// CartInfo lives in the global namespace (declared in src/cart.h); forward-
// declare it here so the MapperEntry struct can reference the same type the
// legacy Init functions use (e.g. NROM_Init, Mapper1_Init).
struct CartInfo;

namespace fceu11 {

struct MapperEntry {
    uint32_t mapper_number;                                   // iNES mapper id
    const char* name;                                         // static str literal
    void (*legacy_init)(CartInfo*);                           // v1.0 init (compat)
    std::function<std::unique_ptr<Mapper>(Bus&)> factory;     // v1.8+ factory
};

// Look up by mapper number.  Returns nullptr if no entry registered for `number`
// or if `number >= 256`.  Always safe to call from any TU at any time.
const MapperEntry* find_mapper(uint32_t number) noexcept;

// Look up by name (UNIF loader uses this).  Linear scan over the 256-entry
// registry; UNIF board count is small so the cost is negligible.
const MapperEntry* find_mapper_by_name(const char* name) noexcept;

// Look up by the Init function the board table calls (UNIF 装载器专项 P3).
// The UNIF table has a name and an Init but no mapper number, and the registry
// is keyed by number; the Init pointer is what both sides share exactly
// (`unif_bmap.h`'s `{"UNROM", UNROM_Init}` and the registry's
// `legacy_init = &UNROM_Init` are the same symbol), so this needs no
// hand-written name-to-number table and cannot drift from either side.
// Lowest mapper number wins when several entries register the same Init.
// Returns nullptr when no registered entry uses that Init — that is how an
// unregistered board stays on the legacy function-pointer path.
const MapperEntry* find_mapper_by_init(void (*init)(CartInfo*)) noexcept;

// Constructor helper for a board the UNIF loader can resolve but that has **no
// iNES mapper number** (`A65AS`, `11160`). It appends to a separate list that
// `find_mapper_by_init` scans, so `find_mapper()` keeps answering exactly the
// numbers that are registered by number — a sentinel id would otherwise look
// like a real NES 2.0 mapper.
struct UnifMapperEntryRegister {
    explicit UnifMapperEntryRegister(MapperEntry entry) noexcept;
};

// Constructor helper: each board file declares a static instance of this
// type.  The constructor appends the entry to the Meyers-singleton registry.
// Defined in registry.cpp.
//
// v1.8 Masonry Phase E.1 followup: the constructor reads + writes a
// volatile global counter (k_registration_count in registry.cpp) and
// the find_mapper lookup reads it.  This forces the linker to retain
// every MapperEntryRegister static instance that is constructed at
// static-init time, even if no other TU explicitly references the
// instance (e.g. kMapper406Register, whose Init function is referenced
// via bmap[] but whose static instance was previously DCE-stripped by
// MSVC's /OPT:REF).  Without the sentinel, find_mapper(406) returns
// null because the static instance's constructor never runs.
struct MapperEntryRegister {
    explicit MapperEntryRegister(const MapperEntry& entry) noexcept;
};

}  // namespace fceu11

#endif  // FCEU11_BOARDS_REGISTRY_H