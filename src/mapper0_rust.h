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
// mapper0_rust.h — mapper 0 (NROM) Rust backend: load-time dispatch, the
// plan executor, and the Cart subclass that drives it.
//
// Plan: docs/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md (§3 P2)
//
// Two implementations are live at once while this flag is on:
//   * legacy  — NromInitLegacy / NromPowerLegacy, the original bodies, still in
//               src/boards/datalatch.cpp because they use that file's WRAM /
//               WRAM_owner / WRAMSIZE statics (which UNROM/CNROM/... also use).
//   * rust    — fceux11_mapper0_* over the C ABI, in src/mapper0_rust.cpp.
// `fceu11::mapper_backend()` picks one at load time. P4 deletes the legacy
// half and this flag.

#ifndef FCEUX11_MAPPER0_RUST_H
#define FCEUX11_MAPPER0_RUST_H

#include <cstdint>
#include <vector>

#include "cart_class.h"   // fceu11::Mapper / Bus

struct CartInfo;

// Default ON through P2/P3 (both implementations coexist). P4 removes the
// legacy bodies and this switch with them.
#ifndef FCEUX11_MAPPER0_LEGACY
#define FCEUX11_MAPPER0_LEGACY 1
#endif

// ---------------------------------------------------------------------------
// Board-facing symbols (global namespace, unchanged names so ines_bmap.h /
// unif_bmap.h / registry.h need no edit).
// ---------------------------------------------------------------------------

// The trampoline every loader still calls. Dispatches to legacy or rust by the
// load-time backend snapshot.
void NROM_Init(CartInfo* info);

#if FCEUX11_MAPPER0_LEGACY
// Original C++ bodies, renamed. Defined in src/boards/datalatch.cpp.
void NromInitLegacy(CartInfo* info);
void NromPowerLegacy(void);
#endif

// Rust phase thunks. `Mapper0RustClose` deliberately releases nothing: see the
// lifetime note in mapper0_rust.cpp.
void Mapper0RustPower(void);
void Mapper0RustClose(void);

namespace fceu11 {

// Which implementation mapper 0 uses. Resolved once and then stable, so init
// and the cart factory can never disagree.
enum class MapperBackend : int { Cxx = 0, Rust = 1 };

// The load-time snapshot. Defaults to Cxx; `FCEUX11_MAPPER_BACKEND=1` in the
// environment overrides whatever the driver configured (tests rely on that).
int  mapper_backend() noexcept;
// Set from `SDL.MapperBackend`. The environment still wins.
void set_mapper_backend(int backend) noexcept;

// Set when a rust-side init failed. The loaders turn this into a load failure
// instead of silently running a half-initialised cartridge.
bool mapper_init_failed() noexcept;
void clear_mapper_init_failed() noexcept;

// Number of ops the executor applied on the last power, and how many it
// refused. Diagnostics for the phase test; not part of any hot path.
int  mapper_last_plan_len() noexcept;
int  mapper_last_plan_errors() noexcept;

// Cart subclass for the rust backend. Owns no C++ WRAM: the buffer lives in
// the Rust context and is registered with the engine during init.
class RustNromCart : public Mapper {
public:
    explicit RustNromCart(Bus& bus) noexcept { attach_bus(bus); }

    void on_power() noexcept override;      // -> Mapper0RustPower
    void on_reset() noexcept override {}    // NROM has no reset logic
    void on_close() noexcept override;      // parity: releases nothing (see .cpp)

    // 16 bytes, byte-for-byte with NromCart::save_mapper_state.
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER0_RUST_H
