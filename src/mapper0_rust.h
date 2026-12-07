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
// mapper0_rust.h — mapper 0 (NROM) on the Rust backend.
//
// Plan: docs/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md (§3 P4)
//
// P4 removed the legacy C++ implementation and the backend switch: mapper 0
// has exactly one implementation now, this one. The parity oracle that used
// to be "the other implementation running side by side" is the frozen
// fingerprint in tests/fixtures/golden_mapper0_fingerprint.json, captured
// from the legacy code before it was deleted.

#ifndef FCEUX11_MAPPER0_RUST_H
#define FCEUX11_MAPPER0_RUST_H

#include <cstdint>
#include <vector>

#include "cart_class.h"   // fceu11::Mapper / Bus

struct CartInfo;

// ---------------------------------------------------------------------------
// Board-facing symbols (global namespace, unchanged names so ines_bmap.h /
// unif_bmap.h / registry.h need no edit).
// ---------------------------------------------------------------------------

// The entry point every loader still calls. It performs the whole NROM init:
// allocate the WRAM, apply the RAM-init pattern, register the PRG mapping,
// the save-game buffer and the "WRAM" state chunk.
void NROM_Init(CartInfo* info);

// Rust phase thunks. `Mapper0RustClose` deliberately releases nothing: see the
// lifetime note in mapper0_rust.cpp.
void Mapper0RustPower(void);
void Mapper0RustClose(void);

namespace fceu11 {

// Set when a rust-side init failed. The loaders turn this into a load failure
// instead of silently running a half-initialised cartridge.
bool mapper_init_failed() noexcept;
void clear_mapper_init_failed() noexcept;

// Number of ops the executor applied on the last power, and how many it
// refused. Diagnostics for the phase test; not part of any hot path.
int  mapper_last_plan_len() noexcept;
int  mapper_last_plan_errors() noexcept;

// Cart subclass for mapper 0. Owns no C++ WRAM: the buffer lives in the Rust
// context and is registered with the engine during init.
class RustNromCart : public Mapper {
public:
    explicit RustNromCart(Bus& bus) noexcept { attach_bus(bus); }

    void on_power() noexcept override;      // -> Mapper0RustPower
    void on_reset() noexcept override {}    // NROM has no reset logic
    void on_close() noexcept override;      // parity: releases nothing (see .cpp)

    // 16 bytes, byte-for-byte with the legacy NromCart::save_mapper_state.
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER0_RUST_H
