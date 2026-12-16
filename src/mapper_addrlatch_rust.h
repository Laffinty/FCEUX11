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
// mapper_addrlatch_rust.h — the addrlatch family on the Rust backend.
//
// Plan: docs/plans/FCEUX11-addrlatch族-Rust全量移植-构建计划-2026-12-14.md
// (§四 P2)
//
// This header's implementation file is the ONLY C++ translation unit that
// calls the `fceux11_mapper_*` ABI for this family.  The board Init
// functions stay in src/boards/addrlatch.cpp (so the loader tables need no
// edit) and call straight into this file.
//
// P2 migrates the A class (58 / 59 / 60 / 61 / 92); the legacy mechanism
// stays for the remaining boards until P3/P4.
//
// Two rules this file exists to enforce:
//   * Rust decides, C++ executes.  Every op in a plan lands on the same Bus
//     entry points the legacy code uses, so the bank-mask math has exactly
//     one implementation.
//   * An unknown op or handler id is a hard error, never a skipped item.

#ifndef FCEUX11_MAPPER_ADDRLATCH_RUST_H
#define FCEUX11_MAPPER_ADDRLATCH_RUST_H

#include <cstdint>
#include <vector>

#include "boards/mapper_strategy_a.h"   // fceu11::MapperStrategyA
#include "cart_class.h"                // fceu11::Bus, fceu11::Mapper

struct CartInfo;

namespace fceu11 {

// Release the live Rust context, if any.
//
// The Rust context owns the WRAM and the shared latch word, and it is
// released at the next init — exactly like legacy, where the file-scope
// `WRAM_owner` was reassigned (and the old block freed) on every load.
void AddrLatchRustReleaseContext() noexcept;

// The Rust-path init for one board: the iNES mapper number (58 / 59 / 60 /
// 61 / 92 today).
void AddrLatchRustInit(CartInfo* info, uint32_t board);

// The reader a handler id maps to, or null for an unknown id.
//
// The permanent fingerprint test uses it to assert that a board installed the
// reader it is supposed to install: the *value* an open-bus reader returns is
// the CPU's data-bus latch and is therefore process-dependent, but the
// handler's identity is not.
readfunc addr_latch_read_handler(uint8_t id) noexcept;

// Rust phase thunks.
void AddrLatchRustPower(void);
void AddrLatchRustReset(void);
void AddrLatchRustClose(void);
void AddrLatchRustStateRestore(int version);

// Cart subclass for the family.
//
// One class serves every board: the board identity lives in the Rust
// context, not in the C++ subclass.  The class derives from MapperStrategyA
// so that on_reset() keeps forwarding to the Init-installed Reset pointer
// (the loader installs the Cart object AFTER the board Init, so the capture
// in MapperStrategyA's constructor sees the Init-installed Power/Reset).
class RustAddrLatchCart : public MapperStrategyA {
public:
    explicit RustAddrLatchCart(Bus& bus) noexcept : MapperStrategyA(bus) {}

    void on_power() noexcept override;   // -> AddrLatchRustPower
    // on_close() is NOT overridden: the legacy carts inherited
    // MapperStrategyA::on_close (release_mapper_resources), and the Rust
    // context is released at the next init, not at close -- same as legacy.

    // 16 bytes: MapperStrategyA's default body, produced by Rust so the
    // family owns its own state shape (the A-class goldens pin it).
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_ADDRLATCH_RUST_H
