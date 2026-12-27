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
// mapper_vrc6_rust.h — the vrc6 family on the Rust backend (P2-2 pilot).
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md
// (P2-2; P2-0 D1 ruling: additive rev-7 audio clock entry + HQ domain
// correction + post-write audio flush).
//
// Only mapper 24 is migrated this round.  Mapper 26 shares the legacy file
// src/boards/vrc6.cpp with 24 (is26 address scramble, WRAM chip, save-buffer)
// and stays on the legacy path untouched; Vrc6Cart / Mapper26_Init keep
// serving it.
//
// This bridge is the ONLY C++ translation unit that calls the
// `fceux11_mapper_*` ABI for mapper 24.  Mapper24_Init in src/boards/vrc6.cpp
// is a trampoline into Vrc6RustInit so the loader tables need no edit.

#ifndef FCEUX11_MAPPER_VRC6_RUST_H
#define FCEUX11_MAPPER_VRC6_RUST_H

#include <cstdint>
#include <vector>

#include "cart_class.h"     // fceu11::Bus, fceu11::Mapper

struct CartInfo;

namespace fceu11 {

// The Rust-path init for mapper 24: creates the context, registers the 11
// ex-state cells (PSG1, PSG2, PRG, CHR, MIRR, IRQA, IRQD, IRQL, IRQC, CYCC,
// IRQM), installs the CPU tick hook, the Rust expansion-audio adapter and the
// state-restore hook.
void Vrc6RustInit(CartInfo* info, uint32_t board);

// Power / state-restore thunks (installed by Vrc6RustInit).
void Vrc6RustPower(void);
void Vrc6RustStateRestore(int version);

// Cart subclass for mapper 24.  Deliberately NOT MapperStrategyA: legacy
// Vrc6Cart was a plain Mapper whose on_power called VRC6Power() directly and
// whose state body is the 28-byte Vrc6Cart::save_mapper_state layout (not the
// 16-byte MapperStrategyA default).
class Vrc6RustCart : public Mapper {
public:
    explicit Vrc6RustCart(Bus& bus) noexcept {
        attach_bus(bus);
        mapper_number_ = 24;
    }

    void on_power() noexcept override;    // -> Vrc6RustPower
    void on_reset() noexcept override {}  // VRC6 has no reset logic.
    void on_close() noexcept override;    // drops the VRC6 IRQ hook.

    // Installs the Rust expansion-audio adapter into the APU's EXPSOUND.
    void install_expansion_audio(class Apu& apu) noexcept override;

    // 28 bytes: the legacy Vrc6Cart::save_mapper_state body, produced by the
    // Rust board (tests/fixtures/golden_mapper/vrc6.bin).
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_VRC6_RUST_H
