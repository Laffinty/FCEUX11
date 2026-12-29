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
// mapper_p3c_rust.h -- P3 batch 2 worker C family bridges (origF19 / origF20 /
// origF21 / origF43 / origF44 / origF45 / origF46 / origF49) on the Rust
// backend.
//
// One header / one translation unit (mapper_p3c_rust.cpp) covers the eight
// worker C families; each family keeps its own BridgeState and handler table
// inside the .cpp.  This header only declares the entry points the legacy
// board trampolines call and the phase thunks installed on CartInfo.

#ifndef FCEUX11_MAPPER_P3C_RUST_H
#define FCEUX11_MAPPER_P3C_RUST_H

#include <cstdint>

struct CartInfo;

namespace fceu11 {

/// origF19: iNES 181 / 185 (src/boards/185.cpp) and UNIF 13in1JY110
/// (src/boards/bmc13in1jy110.cpp, board code 609).
void F19RustInit(CartInfo* info, uint32_t board);
void F19RustPower(void);
void F19RustClose(void);
void F19RustStateRestore(int version);

/// origF20: iNES 77 (src/boards/77.cpp) and UNIF Ghostbusters63in1
/// (src/boards/ghostbusters63in1.cpp, board code 610).
void F20RustInit(CartInfo* info, uint32_t board);
void F20RustPower(void);
void F20RustReset(void);
void F20RustClose(void);
void F20RustStateRestore(int version);

/// origF21: iNES 103 (src/boards/103.cpp) and UNIF KS7030
/// (src/boards/ks7030.cpp, board code 611).
void F21RustInit(CartInfo* info, uint32_t board);
void F21RustPower(void);
void F21RustClose(void);
void F21RustStateRestore(int version);

/// origF43: UNIF RT-01 (src/boards/rt-01.cpp, board code 612).
void F43RustInit(CartInfo* info, uint32_t board);
void F43RustPower(void);

/// origF44: UNIF DREAMTECH01 (src/boards/dream.cpp, board code 613).
void F44RustInit(CartInfo* info, uint32_t board);
void F44RustPower(void);
void F44RustStateRestore(int version);

/// origF45: UNIF NovelDiamond9999999in1 (src/boards/novel.cpp, board code 614).
void F45RustInit(CartInfo* info, uint32_t board);
void F45RustPower(void);
void F45RustStateRestore(int version);

/// origF46: UNIF MARIO1-MALEE2 (src/boards/malee.cpp, board code 615).
void F46RustInit(CartInfo* info, uint32_t board);
void F46RustPower(void);

/// origF49: UNIF SB-2000 (src/boards/sb-2000.cpp, board code 616).
void F49RustInit(CartInfo* info, uint32_t board);
void F49RustPower(void);
void F49RustReset(void);
void F49RustClose(void);
void F49RustStateRestore(int version);

}  // namespace fceu11

#endif  // FCEUX11_MAPPER_P3C_RUST_H
