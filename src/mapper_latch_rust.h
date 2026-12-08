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
 * Foundation, Inc., 675 Mass Ave, Cambridge, MA 02110-1301  USA
 */
// mapper_latch_rust.h — the datalatch family (mappers 2 / 3 / 7 / 13) on the
// Rust backend.
//
// Plan: docs/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md (§四 P2)
//
// This header's implementation file is the ONLY C++ translation unit that
// calls the `fceux11_mapper_latch_*` ABI.  The four legacy Init functions stay
// in src/boards/datalatch.cpp (so the loader tables need no edit) and dispatch
// here through latch_rust_backend_enabled().
//
// The backend switch is temporary scaffolding: it is introduced in P2 and
// deleted together with the legacy implementation in P4.  The end state has
// no switch at all, exactly like mapper 0.
//
// Two rules this file exists to enforce:
//   * Rust decides, C++ executes.  Every bus effect arrives as a plan op; the
//     mask math (prg_mask16, chr_mask4, ...) stays in one place, on the C++
//     side.
//   * An unknown op or handler id is a hard error, never a skipped item.

#ifndef FCEUX11_MAPPER_LATCH_RUST_H
#define FCEUX11_MAPPER_LATCH_RUST_H

#include <cstdint>
#include <vector>

#include "boards/mapper_strategy_a.h"   // fceu11::MapperStrategyA
#include "cart_class.h"                // fceu11::Bus, fceu11::Mapper

struct CartInfo;

namespace fceu11 {

// True when the Rust backend is selected for the datalatch family.
//
// The switch is read from the environment: FCEUX11_MAPPER_BACKEND=rust (or =1).
// It is deliberately NOT a config option: the switch only has to survive two
// phases, and an environment variable can be injected straight into ctest for
// the P3 dual-backend A/B run.
bool latch_rust_backend_enabled() noexcept;

// Release the live Rust latch context, if any.
//
// The legacy path frees the previous WRAM at every latch load (the file-scope
// `WRAM_owner` is reassigned, and reassigning a unique owner frees the old
// block).  The Rust context holds a WRAM too, so it is released at the same
// points, otherwise switching backends would leak it.
void LatchRustReleaseContext() noexcept;

// Release the legacy file-scope WRAM owner.
//
// Defined in src/boards/datalatch.cpp (that file owns the static).  The Rust
// path owns its own WRAM, so the legacy one has to be released explicitly
// when the Rust backend takes over: legacy releases it by reassigning
// WRAM_owner on every latch load.
void LatchReleaseLegacyWram() noexcept;

// The Rust-path init for one board: 2 = UNROM, 3 = CNROM, 7 = ANROM,
// 13 = CPROM.
void LatchRustInit(CartInfo* info, uint32_t board);

// Rust phase thunks.
void LatchRustPower(void);
void LatchRustClose(void);
void LatchRustStateRestore(int version);

// Cart subclass for the whole family.
//
// One class serves all four mappers: the board identity lives in the Rust
// context, not in the C++ subclass.  The class derives from MapperStrategyA so
// that on_reset() keeps forwarding to the same legacy Reset pointer the
// legacy cart subclasses forward to (the loader installs the Cart object AFTER
// the board Init, so the capture in MapperStrategyA's constructor sees the
// Init-installed Power/Reset).
class RustLatchCart : public MapperStrategyA {
public:
    explicit RustLatchCart(Bus& bus) noexcept : MapperStrategyA(bus) {}

    void on_power() noexcept override;   // -> LatchRustPower
    // on_close() is NOT overridden: the legacy cart subclasses inherit
    // MapperStrategyA::on_close (release_mapper_resources), and the Rust
    // context is released at the next init, not at close -- same as legacy.

    // 17 bytes, byte-for-byte with the legacy cart subclasses
    // (UnromCart / CnromCart / AnromCart / CpromCart).
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_LATCH_RUST_H
