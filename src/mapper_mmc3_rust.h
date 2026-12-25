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
// mapper_mmc3_rust.h — MMC3 family on the Rust backend (all 41 Init boards).
//
// Plan: docs/plans/FCEUX11-mmc3族-Rust迁移与框架扩容-构建计划-2026-12-17.md
// (§四 P2/P3/P4). P2 migrated boards 4 / 165 / 134; P3/P4 migrated the
// remaining 37 Init boards (incl. 196 / 197 / 361 / 366 and 11 UNIF-only
// sentinel ids 306..=316). boards/mmc3.cpp keeps only the legacy kernel for
// the 28 external .cpp callers plus the two external registrations 116/199.
//
// Everything that decides mapping state lives in Rust
// (src/rust/crates/fceux11-mapper/src/boards/mmc3/). This bridge only does
// engine wiring: the Init trampolines, the write-handler forwarders, the
// event forwarding hooks, the WRAM/CHRR engine registration and the ex-state
// cells. ABI calls all go through src/mapper_rust_bridge.{h,cpp}.

#ifndef FCEUX11_MAPPER_MMC3_RUST_H
#define FCEUX11_MAPPER_MMC3_RUST_H

#include <cstdint>
#include <vector>

#include "cart_class.h"   // fceu11::Bus, fceu11::Mapper

struct CartInfo;

namespace fceu11 {

// Shared entry point for every migrated MMC3 board.
void Mmc3RustInit(CartInfo* info, uint32_t board);

// Test hook: one byte of the Rust-owned EXPR cell (the legacy global no
// longer receives a migrated board's seeds).
uint8 Mmc3RustExprByte(int i);

// Board codes of the external MMC3-derived boards migrated by the
// external plan's P1 (2026-12-23).  603-5052 keeps its iNES number
// (238) and a9746 keeps its own (219); KOF97 has no iNES mapper number
// (UNIF board name only) and takes the next free sentinel after the
// family's 306..=316 block.  The Rust side owns the same numbers
// (boards/mmc3/mod.rs: BOARD_KOF97).
constexpr uint32_t kMmc3Board6035052 = 238;
constexpr uint32_t kMmc3BoardA9746 = 219;
constexpr uint32_t kMmc3BoardKof97 = 317;
// External plan P2b: SA-9602B and SHERO are UNIF-only, so they take the
// next free sentinels.
constexpr uint32_t kMmc3BoardSa9602b = 318;
constexpr uint32_t kMmc3BoardSheroes = 319;
// External plan P3 (group 3): 8-IN-1 and 830118C are UNIF-only.
constexpr uint32_t kMmc3Board8in1 = 320;
constexpr uint32_t kMmc3Board830118C = 321;
// External plan P3b2: four UNIF-only boards.
constexpr uint32_t kMmc3Board411120c = 322;
constexpr uint32_t kMmc3Board1024ca1 = 323;
constexpr uint32_t kMmc3BoardSuper24 = 324;
constexpr uint32_t kMmc3Board8237 = 325;
constexpr uint32_t kMmc3Board8237A = 326;
// External plan P3c: hp10xx (UNIF HPxx) is UNIF-only.
constexpr uint32_t kMmc3BoardHpxx = 327;
// External plan P3c-2: FK23C keeps its iNES number (176); FK23CA and
// T-227-1 are UNIF-only and take the next free sentinels.
constexpr uint32_t kMmc3BoardFk23c = 176;
constexpr uint32_t kMmc3BoardT2271 = 328;
constexpr uint32_t kMmc3BoardFk23ca = 329;
// External plan P3d-1: both boards are UNIF-only sentinels.
constexpr uint32_t kMmc3BoardBmc810131c = 330;
constexpr uint32_t kMmc3BoardBmw8544 = 331;
// External plan P3d-2a: bs4xxxr (UNIF-only).
constexpr uint32_t kMmc3BoardBs400r = 332;
constexpr uint32_t kMmc3BoardBs4040r = 333;
// External plan P3d-2b: COOLBOY/MINDKIDS are UNIF-only sentinels; AA6023
// keeps its iNES number (268).
constexpr uint32_t kMmc3BoardCoolboy = 334;
constexpr uint32_t kMmc3BoardMindkids = 335;
constexpr uint32_t kMmc3BoardAA6023 = 268;

// Process-level cell accessors for the legacy G12 ② aliases in boards/mmc3.cpp.
// These thin bridges are the only place the ABI's fceux11_mapper_process_cell is
// called for this family (G2: ABI calls stay in the bridge).
uint8_t* Mmc3ProcessCellOpts() noexcept;
uint8_t* Mmc3ProcessCellIsRevB() noexcept;

// Phase thunks (installed on CartInfo; the loader replaces them with the
// Cart forwarders, whose virtual calls land in Mmc3RustCart).
void Mmc3RustPower(void);
void Mmc3RustReset(void);
void Mmc3RustClose(void);
void Mmc3RustStateRestore(int version);

// One Cart class serves every migrated MMC3 board: the board identity lives
// in the Rust context, not in the C++ subclass.
class Mmc3RustCart : public Mapper {
public:
    explicit Mmc3RustCart(Bus& bus) noexcept : Mapper(bus) {}

    void on_power() noexcept override;
    void on_reset() noexcept override;
    void on_close() noexcept override;
    std::vector<uint8_t> save_mapper_state() const noexcept override;
};

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_MMC3_RUST_H
