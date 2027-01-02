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
// mapper_rust_exec.cpp — the single plan executor (see the header for why).
//
// The op table this file implements is `plan.rs`'s: 27 kinds, numbered 1..27,
// frozen.  Kinds 9 and 10 used to be refused ("c/d or a memory pointer are
// not representable"); P1-4 packs the four mirror pages into `a` and names a
// memory buffer by source id + offset, so both are applied now, together with
// the two new chip-buffer setup kinds (22 / 23) and the cell-aware CheatRam
// (13).  P3 batch 1 adds the chip-selectable PRG16 / PRG32 mappings
// (24 / 25) for mapper 53's multi-chip board.  A family that needs a new
// capability adds an op kind there and a case here — never a private fork
// of this switch.

#include "mapper_rust_exec.h"

#include <cstdlib>   // std::getenv, for the test probe

#include "boards/mapinc_bus.h"   // setprg*/setchr*/setmirror, CartBR/CartBW, FCEU_CheatAddRAM
#include "ppu_class.h"             // NTARAM (memory source 255, op 10)
#include "x6502.h"                // X6502_IRQBegin / X6502_IRQEnd (op kinds 20 / 21)

namespace fceu11 {
namespace mapper_exec {

namespace {

// The op numbering is frozen in `plan.rs` and reaches C++ through the
// generated header. These assertions turn a numbering drift into a build
// failure instead of a silently mis-applied op, which is the whole reason the
// executor no longer spells the kinds as literals.
static_assert(FCEUX11_MAPPER_OP_SETPRG8 == 1, "op kind 1 must stay SETPRG8");
static_assert(FCEUX11_MAPPER_OP_SETPRG8R == 2, "op kind 2 must stay SETPRG8R");
static_assert(FCEUX11_MAPPER_OP_SETPRG16 == 3, "op kind 3 must stay SETPRG16");
static_assert(FCEUX11_MAPPER_OP_SETPRG32 == 4, "op kind 4 must stay SETPRG32");
static_assert(FCEUX11_MAPPER_OP_SETCHR1 == 5, "op kind 5 must stay SETCHR1");
static_assert(FCEUX11_MAPPER_OP_SETCHR4 == 6, "op kind 6 must stay SETCHR4");
static_assert(FCEUX11_MAPPER_OP_SETCHR8 == 7, "op kind 7 must stay SETCHR8");
static_assert(FCEUX11_MAPPER_OP_SETMIRROR == 8, "op kind 8 must stay SETMIRROR");
static_assert(FCEUX11_MAPPER_OP_SETMIRRORW == 9, "op kind 9 must stay SETMIRRORW");
static_assert(FCEUX11_MAPPER_OP_SETNTAMEM == 10, "op kind 10 must stay SETNTAMEM");
static_assert(FCEUX11_MAPPER_OP_INSTALL_READ == 11, "op kind 11 must stay INSTALL_READ");
static_assert(FCEUX11_MAPPER_OP_INSTALL_WRITE == 12, "op kind 12 must stay INSTALL_WRITE");
static_assert(FCEUX11_MAPPER_OP_CHEAT_RAM == 13, "op kind 13 must stay CHEAT_RAM");
static_assert(FCEUX11_MAPPER_OP_SETCHR8R == 14, "op kind 14 must stay SETCHR8R");
static_assert(FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE == 15,
              "op kind 15 must stay SET_CHR_MAPPING_WRITABLE");
// MMC3 framework expansion P1-a: four mapping kinds and the two IRQ-line
// ops. The numbering is additive (no existing kind is renumbered).
static_assert(FCEUX11_MAPPER_OP_SETCHR1R == 16, "op kind 16 must stay SETCHR1R");
static_assert(FCEUX11_MAPPER_OP_SETCHR2 == 17, "op kind 17 must stay SETCHR2");
static_assert(FCEUX11_MAPPER_OP_SETCHR4R == 18, "op kind 18 must stay SETCHR4R");
static_assert(FCEUX11_MAPPER_OP_SETPRG4R == 19, "op kind 19 must stay SETPRG4R");
static_assert(FCEUX11_MAPPER_OP_IRQ_BEGIN == 20, "op kind 20 must stay IRQ_BEGIN");
static_assert(FCEUX11_MAPPER_OP_IRQ_END == 21, "op kind 21 must stay IRQ_END");
// P1-4: the two chip-buffer setup kinds and the memory-source ids shared by
// ops 10 / 13 / 22 / 23.  Additive: no existing kind is renumbered.
static_assert(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING == 22,
              "op kind 22 must stay SETUP_PRG_MAPPING");
static_assert(FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING == 23,
              "op kind 23 must stay SETUP_CHR_MAPPING");
// P3 batch 1: chip-selectable PRG16 / PRG32 mapping (F05 supervision).
// Additive: no existing kind moves.
static_assert(FCEUX11_MAPPER_OP_SETPRG16R == 24,
              "op kind 24 must stay SETPRG16R");
static_assert(FCEUX11_MAPPER_OP_SETPRG32R == 25,
              "op kind 25 must stay SETPRG32R");
// P3 batch 2 prep: chip-selectable 2 KiB CHR mapping (mapper 77).
static_assert(FCEUX11_MAPPER_OP_SETCHR2R == 26,
              "op kind 26 must stay SETCHR2R");
// P3 batch 2: chip-selectable 2 KiB PRG mapping (origF04).
static_assert(FCEUX11_MAPPER_OP_SETPRG2R == 27,
              "op kind 27 must stay SETPRG2R");
static_assert(FCEUX11_MAPPER_MEM_WRAM == 0, "memory source 0 must stay WRAM");
static_assert(FCEUX11_MAPPER_MEM_CELL_BASE == 1,
              "memory source ids 1..=24 must stay the state cells");
static_assert(FCEUX11_MAPPER_MEM_CHR0 == 254,
              "memory source 254 must stay CHR chip 0");
static_assert(FCEUX11_MAPPER_MEM_NTARAM == 255,
              "memory source 255 must stay NTARAM");
static_assert(FCEUX11_MAPPER_HANDLER_ANULL == 22, "handler id 22 must stay ANull");
static_assert(FCEUX11_MAPPER_MAX_PLAN_OPS == 32,
              "P1-a Q3=a: MAX_PLAN_OPS must be 32 (16 -> 32)");
static_assert(FCEUX11_MAPPER_HANDLER_CART_BR == 0, "handler id 0 must stay CartBR");
static_assert(FCEUX11_MAPPER_HANDLER_CART_BW == 0, "handler id 0 must stay CartBW");
static_assert(FCEUX11_MAPPER_HANDLER_LATCH_WRITE == 1,
              "handler id 1 must stay the latch write handler");
// addrlatch P1-c (D3): the new handler ids are ABI too. They live in the 16+
// segment; the executor itself stays table-driven (Env.reads / Env.writes),
// and these assertions make a numbering drift a build failure.
static_assert(FCEUX11_MAPPER_HANDLER_CART_BROB == 16,
              "handler id 16 must stay CartBROB");
static_assert(FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ == 17,
              "handler id 17 must stay the BMCD1038 read handler");
static_assert(FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ == 18,
              "handler id 18 must stay the UNL43272 read handler");
static_assert(FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ == 19,
              "handler id 19 must stay the mapper 59 read handler");
static_assert(FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ == 20,
              "handler id 20 must stay the mapper 212 read handler");
static_assert(FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE == 21,
              "handler id 21 must stay the addrlatch write handler");

// MMC3 P2/P3: frozen handler ids 23..=54 (P2 23-26, P3 27-54).
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE == 23, "FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE must stay 23");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE == 24, "FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE must stay 24");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE == 25, "FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE must stay 25");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE == 26, "FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE must stay 26");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE == 27, "FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE must stay 27");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE == 28, "FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE must stay 28");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE == 29, "FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE must stay 29");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE == 30, "FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE must stay 30");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE == 31, "FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE must stay 31");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE == 32, "FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE must stay 32");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE == 33, "FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE must stay 33");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE == 34, "FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE must stay 34");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE == 35, "FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE must stay 35");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE == 36, "FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE must stay 36");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE == 37, "FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE must stay 37");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO == 38, "FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO must stay 38");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE == 39, "FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE must stay 39");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE == 40, "FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE must stay 40");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0 == 41, "FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0 must stay 41");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1 == 42, "FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1 must stay 42");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE == 43, "FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE must stay 43");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE == 44, "FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE must stay 44");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE == 45, "FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE must stay 45");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE == 46, "FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE must stay 46");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE == 47, "FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE must stay 47");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE == 48, "FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE must stay 48");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_MMC6_WRITE == 49, "FCEUX11_MAPPER_HANDLER_MMC3_MMC6_WRITE must stay 49");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M12_READ == 50, "FCEUX11_MAPPER_HANDLER_MMC3_M12_READ must stay 50");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M45_READ == 51, "FCEUX11_MAPPER_HANDLER_MMC3_M45_READ must stay 51");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M115_READ == 52, "FCEUX11_MAPPER_HANDLER_MMC3_M115_READ must stay 52");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M254_WRAM_READ == 53, "FCEUX11_MAPPER_HANDLER_MMC3_M254_WRAM_READ must stay 53");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_MMC6_READ == 54, "FCEUX11_MAPPER_HANDLER_MMC3_MMC6_READ must stay 54");
// External MMC3-derived boards (external plan P1): frozen handler ids 55..=59.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE == 55, "FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE must stay 55");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_6035052_READ == 56, "FCEUX11_MAPPER_HANDLER_MMC3_6035052_READ must stay 56");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE == 57, "FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE must stay 57");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE == 58, "FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE must stay 58");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE == 59, "FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE must stay 59");
// External MMC3-derived boards (external plan P2): frozen handler ids 60..=65.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE == 60, "FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE must stay 60");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_READ == 61, "FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_READ must stay 61");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE == 62, "FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE must stay 62");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE == 63, "FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE must stay 63");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE == 64, "FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE must stay 64");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE == 65, "FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE must stay 65");
// External MMC3-derived boards (external plan P2b): frozen handler ids 66..=71.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE == 66, "FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE must stay 66");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE == 67, "FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE must stay 67");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE == 68, "FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE must stay 68");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE == 69, "FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE must stay 69");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_SHERO_READ == 70, "FCEUX11_MAPPER_HANDLER_MMC3_SHERO_READ must stay 70");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE == 71, "FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE must stay 71");
// External MMC3-derived boards (external plan P3): frozen handler ids 72..=73.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE == 72, "FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE must stay 72");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE == 73, "FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE must stay 73");
// External MMC3-derived boards (external plan P3b): frozen handler ids 74..=79.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE == 74, "FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE must stay 74");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE == 75, "FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE must stay 75");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE == 76, "FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE must stay 76");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE == 77, "FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE must stay 77");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE == 78, "FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE must stay 78");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE == 79, "FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE must stay 79");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M121_READ == 80, "FCEUX11_MAPPER_HANDLER_MMC3_M121_READ must stay 80");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_M187_READ == 81, "FCEUX11_MAPPER_HANDLER_MMC3_M187_READ must stay 81");
// External MMC3-derived boards (external plan P3b2): frozen handler ids 82..=86.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE == 82, "FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE must stay 82");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE == 83, "FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE must stay 83");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE == 84, "FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE must stay 84");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE == 85, "FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE must stay 85");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE == 86, "FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE must stay 86");
// External MMC3-derived boards (external plan P3c): frozen handler ids 87..=89.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE == 87, "FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE must stay 87");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE == 88, "FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE must stay 88");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_HPXX_READ == 89, "FCEUX11_MAPPER_HANDLER_MMC3_HPXX_READ must stay 89");
// External MMC3-derived boards (external plan P3c-2): frozen handler ids 90..=93.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE == 90, "FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE must stay 90");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_T2271_READ == 91, "FCEUX11_MAPPER_HANDLER_MMC3_T2271_READ must stay 91");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE == 92, "FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE must stay 92");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE == 93, "FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE must stay 93");
// External MMC3-derived boards (external plan P3d-1): frozen handler ids 94..=96.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE == 94, "FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE must stay 94");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE == 95, "FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE must stay 95");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ == 96, "FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ must stay 96");
// External MMC3-derived boards (external plan P3d-2a): frozen handler ids 97..=98.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE == 97, "FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE must stay 97");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE == 98, "FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE must stay 98");
// External MMC3-derived boards (external plan P3d-2b): frozen handler ids 99..=101.
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE == 99, "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE must stay 99");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE == 100, "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE must stay 100");
static_assert(FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE == 101, "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE must stay 101");
// mapper 90 (P2-1): frozen additive handler ids 102..=111 (110 reserved).
static_assert(FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE == 102, "FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE must stay 102");
static_assert(FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE == 103, "FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE must stay 103");
static_assert(FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE == 104, "FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE must stay 104");
static_assert(FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE == 105, "FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE must stay 105");
static_assert(FCEUX11_MAPPER_HANDLER_M90_NT_WRITE == 106, "FCEUX11_MAPPER_HANDLER_M90_NT_WRITE must stay 106");
static_assert(FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE == 107, "FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE must stay 107");
static_assert(FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE == 108, "FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE must stay 108");
static_assert(FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE == 109, "FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE must stay 109");
static_assert(FCEUX11_MAPPER_HANDLER_M90_RESERVED == 110, "FCEUX11_MAPPER_HANDLER_M90_RESERVED must stay 110");
static_assert(FCEUX11_MAPPER_HANDLER_M90_TEK_READ == 111, "FCEUX11_MAPPER_HANDLER_M90_TEK_READ must stay 111");
// P2-2 vrc6 pilot: frozen handler id 112 (the 102..=111 block is the mapper
// 90 family's reservation).  Additive: no existing id moves.
static_assert(FCEUX11_MAPPER_HANDLER_VRC6_WRITE == 112, "FCEUX11_MAPPER_HANDLER_VRC6_WRITE must stay 112");
// P3 batch 1 family F01: frozen additive handler ids 113..=120.
static_assert(FCEUX11_MAPPER_HANDLER_F01_M62_WRITE == 113, "FCEUX11_MAPPER_HANDLER_F01_M62_WRITE must stay 113");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M71_WRITE == 114, "FCEUX11_MAPPER_HANDLER_F01_M71_WRITE must stay 114");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M72_WRITE == 115, "FCEUX11_MAPPER_HANDLER_F01_M72_WRITE must stay 115");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M75_WRITE == 116, "FCEUX11_MAPPER_HANDLER_F01_M75_WRITE must stay 116");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M79_WRITE == 117, "FCEUX11_MAPPER_HANDLER_F01_M79_WRITE must stay 117");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M88_WRITE == 118, "FCEUX11_MAPPER_HANDLER_F01_M88_WRITE must stay 118");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M108_WRITE == 119, "FCEUX11_MAPPER_HANDLER_F01_M108_WRITE must stay 119");
static_assert(FCEUX11_MAPPER_HANDLER_F01_M120_WRITE == 120, "FCEUX11_MAPPER_HANDLER_F01_M120_WRITE must stay 120");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A == 121, "FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A must stay 121");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B == 122, "FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B must stay 122");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M36_WRITE == 123, "FCEUX11_MAPPER_HANDLER_F05_M36_WRITE must stay 123");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M36_READ == 124, "FCEUX11_MAPPER_HANDLER_F05_M36_READ must stay 124");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0 == 125, "FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0 must stay 125");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1 == 126, "FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1 must stay 126");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0 == 127, "FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0 must stay 127");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1 == 128, "FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1 must stay 128");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE == 129, "FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE must stay 129");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK == 130, "FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK must stay 130");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO == 131, "FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO must stay 131");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI == 132, "FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI must stay 132");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M57_READ == 133, "FCEUX11_MAPPER_HANDLER_F05_M57_READ must stay 133");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M57_WRITE == 134, "FCEUX11_MAPPER_HANDLER_F05_M57_WRITE must stay 134");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M170_WRITE == 135, "FCEUX11_MAPPER_HANDLER_F05_M170_WRITE must stay 135");
static_assert(FCEUX11_MAPPER_HANDLER_F05_M170_READ == 136, "FCEUX11_MAPPER_HANDLER_F05_M170_READ must stay 136");
// P3 batch 1 F15: frozen additive handler ids 137..=142.
static_assert(FCEUX11_MAPPER_HANDLER_F15_M33_WRITE == 137, "FCEUX11_MAPPER_HANDLER_F15_M33_WRITE must stay 137");
static_assert(FCEUX11_MAPPER_HANDLER_F15_M48_WRITE == 138, "FCEUX11_MAPPER_HANDLER_F15_M48_WRITE must stay 138");
static_assert(FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0 == 139, "FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0 must stay 139");
static_assert(FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1 == 140, "FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1 must stay 140");
static_assert(FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE == 141, "FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE must stay 141");
static_assert(FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE == 142, "FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE must stay 142");
// P3 batch 1 F47 (mapper 168): frozen additive handler ids 143..=144.
static_assert(FCEUX11_MAPPER_HANDLER_F47_M168_WRITE == 143, "FCEUX11_MAPPER_HANDLER_F47_M168_WRITE must stay 143");
static_assert(FCEUX11_MAPPER_HANDLER_F47_M168_DUMMY == 144, "FCEUX11_MAPPER_HANDLER_F47_M168_DUMMY must stay 144");
// P3 batch 1 F48: mapper 188 handlers (145 write / 146 ExtDev read).
static_assert(FCEUX11_MAPPER_HANDLER_F48_M188_WRITE == 145, "FCEUX11_MAPPER_HANDLER_F48_M188_WRITE must stay 145");
static_assert(FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ == 146, "FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ must stay 146");
// P3 batch 2 pilot F40 (mapper 222): pre-allocated handler id 225.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F40_WRITE == 225, "FCEUX11_MAPPER_HANDLER_P3_F40_WRITE must stay 225");
// P3 batch 2 pilot F41 (mapper 471): pre-allocated handler id 226.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F41_WRITE == 226, "FCEUX11_MAPPER_HANDLER_P3_F41_WRITE must stay 226");
// P3 batch 2 worker B, origF11 (F09): pre-allocated handler ids 186..=199.
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP == 186, "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP must stay 186");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG == 187, "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG must stay 187");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO == 188, "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO must stay 188");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI == 189, "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI must stay 189");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO == 190, "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO must stay 190");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000 == 191, "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000 must stay 191");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI == 192, "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI must stay 192");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000 == 193, "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000 must stay 193");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO == 194, "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO must stay 194");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE == 195, "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE must stay 195");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO == 196, "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO must stay 196");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM == 197, "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM must stay 197");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM == 198, "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM must stay 198");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE == 199, "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE must stay 199");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE == 200, "FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE must stay 200");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE == 201, "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE must stay 201");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ == 202, "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ must stay 202");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE == 203, "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE must stay 203");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ == 204, "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ must stay 204");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE == 205, "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE must stay 205");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ == 206, "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ must stay 206");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE == 207, "FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE must stay 207");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE == 208, "FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE must stay 208");
static_assert(FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE == 209, "FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE must stay 209");

// P3 batch 2 worker A origF02: frozen additive handler ids 147..=154.
static_assert(FCEUX11_MAPPER_HANDLER_F02_M151_WRITE == 147, "FCEUX11_MAPPER_HANDLER_F02_M151_WRITE must stay 147");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M166_WRITE == 148, "FCEUX11_MAPPER_HANDLER_F02_M166_WRITE must stay 148");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M206_WRITE == 149, "FCEUX11_MAPPER_HANDLER_F02_M206_WRITE must stay 149");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M226_WRITE == 150, "FCEUX11_MAPPER_HANDLER_F02_M226_WRITE must stay 150");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M230_WRITE == 151, "FCEUX11_MAPPER_HANDLER_F02_M230_WRITE must stay 151");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M244_WRITE == 152, "FCEUX11_MAPPER_HANDLER_F02_M244_WRITE must stay 152");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M354_WRITE == 153, "FCEUX11_MAPPER_HANDLER_F02_M354_WRITE must stay 153");
static_assert(FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE == 154, "FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE must stay 154");

// P3 batch 2 worker A origF06: frozen additive handler ids 169..=183.
static_assert(FCEUX11_MAPPER_HANDLER_F06_M175_READ == 169, "FCEUX11_MAPPER_HANDLER_F06_M175_READ must stay 169");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1 == 170, "FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1 must stay 170");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2 == 171, "FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2 must stay 171");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M193_WRITE == 172, "FCEUX11_MAPPER_HANDLER_F06_M193_WRITE must stay 172");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD == 173, "FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD must stay 173");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK == 174, "FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK must stay 174");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK == 175, "FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK must stay 175");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG == 176, "FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG must stay 176");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK == 177, "FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK must stay 177");
static_assert(FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG == 178, "FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG must stay 178");
static_assert(FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR == 179, "FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR must stay 179");
static_assert(FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE == 180, "FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE must stay 180");
static_assert(FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO == 181, "FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO must stay 181");
static_assert(FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI == 182, "FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI must stay 182");
static_assert(FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE == 183, "FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE must stay 183");

// P3 batch 2 worker A origF07: frozen additive handler ids 184..=185.
static_assert(FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE == 184, "FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE must stay 184");
static_assert(FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE == 185, "FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE must stay 185");
// P3 batch 2 worker D F03 (origF03): pre-allocated handler ids 155..=163.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE == 155, "FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE must stay 155");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE == 156, "FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE must stay 156");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE == 157, "FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE must stay 157");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE == 158, "FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE must stay 158");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE == 159, "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE must stay 159");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ == 160, "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ must stay 160");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE == 161, "FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE must stay 161");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE == 162, "FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE must stay 162");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE == 163, "FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE must stay 163");
// P3 batch 2 worker D F04 (origF04): pre-allocated handler ids 164..=168.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE == 164, "FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE must stay 164");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE == 165, "FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE must stay 165");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE == 166, "FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE must stay 166");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE == 167, "FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE must stay 167");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE == 168, "FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE must stay 168");
// P3 batch 2 worker C F19 (181/185 + UNIF 13in1JY110): pre-allocated id 210.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F19_WRITE == 210, "FCEUX11_MAPPER_HANDLER_P3_F19_WRITE must stay 210");
// P3 batch 2 worker C F20 (iNES 77 + UNIF Ghostbusters63in1): ids 211 / 212 / 213.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE == 211, "FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE must stay 211");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE == 212, "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE must stay 212");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ == 213, "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ must stay 213");
// P3 batch 2 worker C F21 (iNES 103 + UNIF KS7030): ids 214..=224.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0 == 214, "P3_F21_M103_RAM_WRITE0 must stay 214");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1 == 215, "P3_F21_M103_RAM_WRITE1 must stay 215");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0 == 216, "P3_F21_M103_WRITE0 must stay 216");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1 == 217, "P3_F21_M103_WRITE1 must stay 217");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2 == 218, "P3_F21_M103_WRITE2 must stay 218");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0 == 219, "P3_F21_KS7030_RAM_WRITE0 must stay 219");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1 == 220, "P3_F21_KS7030_RAM_WRITE1 must stay 220");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0 == 221, "P3_F21_KS7030_WRITE0 must stay 221");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1 == 222, "P3_F21_KS7030_WRITE1 must stay 222");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0 == 223, "P3_F21_KS7030_RAM_READ0 must stay 223");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1 == 224, "P3_F21_KS7030_RAM_READ1 must stay 224");
// P3 batch 2 worker C F43 (UNIF RT-01): pre-allocated handler id 227.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F43_READ == 227, "FCEUX11_MAPPER_HANDLER_P3_F43_READ must stay 227");
// P3 batch 2 worker C F44 (UNIF DREAMTECH01): pre-allocated handler id 228.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F44_WRITE == 228, "FCEUX11_MAPPER_HANDLER_P3_F44_WRITE must stay 228");
// P3 batch 2 worker C F45 (UNIF NovelDiamond9999999in1): pre-allocated handler id 229.
static_assert(FCEUX11_MAPPER_HANDLER_P3_F45_WRITE == 229, "FCEUX11_MAPPER_HANDLER_P3_F45_WRITE must stay 229");
// P3 batch 2 worker C F49 (UNIF SB-2000): pre-allocated handler ids 230 (read) / 231 (write).
static_assert(FCEUX11_MAPPER_HANDLER_P3_F49_READ == 230, "FCEUX11_MAPPER_HANDLER_P3_F49_READ must stay 230");
static_assert(FCEUX11_MAPPER_HANDLER_P3_F49_WRITE == 231, "FCEUX11_MAPPER_HANDLER_P3_F49_WRITE must stay 231");

// `Plan::ops` is generated with a literal length (the per-crate header loses
// the `#define`), so this is what ties it to MAX_PLAN_OPS on the C++ side.
constexpr size_t kPlanOpsInHeader =
    (sizeof(Plan) - sizeof(uint32_t)) / sizeof(PlanOp);
static_assert(kPlanOpsInHeader == FCEUX11_MAPPER_MAX_PLAN_OPS,
              "the generated Plan does not hold FCEUX11_MAPPER_MAX_PLAN_OPS ops");
static_assert(sizeof(Plan) == 4 + FCEUX11_MAPPER_MAX_PLAN_OPS * sizeof(PlanOp),
              "Plan is fixed-size and stack-held: 4 + MAX_PLAN_OPS * 12");
static_assert(sizeof(Plan) == 388, "rev-5 Plan size must be 388 bytes");

// The one init-failure flag every Rust board path reports through. See the
// header for why it is cleared at loader entry rather than per board init.
bool g_init_failed = false;

// Boards the test probe can fire for, indexed by mapper number.
constexpr uint32_t kMaxProbedBoards = 256;
bool g_probe_fired[kMaxProbedBoards] = {};

// The engine's own handlers, which every family shares under id 0.
readfunc engine_read_handler() noexcept { return CartBR; }
writefunc engine_write_handler() noexcept { return CartBW; }

// Look a handler id up in a family's table.  Null when the family does not
// know it, which the caller turns into a hard error.
readfunc find_read(const Env& env, uint8_t id) noexcept {
    for (size_t i = 0; i < env.n_reads; ++i) {
        if (env.reads[i].id == id) return env.reads[i].fn;
    }
    return nullptr;
}

writefunc find_write(const Env& env, uint8_t id) noexcept {
    for (size_t i = 0; i < env.n_writes; ++i) {
        if (env.writes[i].id == id) return env.writes[i].fn;
    }
    return nullptr;
}

// ---------------------------------------------------------------------------
// S-31: a memory region is the base pointer PLUS its length.
//
// `resolve_mem` used to hand back the base pointer alone, so the ops that
// take a buffer (10 SetNtaMem, 13 CheatRam, 22 SetupPrgMapping,
// 23 SetupChrMapping) addressed it without ever asking how long it was:
//   * 10 pointed the PPU at `base + op.a` -- a whole 1 KiB nametable page --
//     with no check that the page lies inside the region;
//   * 13 handed `FCEU_CheatAddRAM` an offset that was never checked against
//     the region's length;
//   * 22 / 23 handed the engine a size of up to 2 GiB and let it map that
//     many bytes out of a region that is usually a few KiB.
//
// Where each region's length comes from:
//
//   source 0 (WRAM)     the board's WRAM buffer.  `Env` is a frozen ABI
//                        surface and carries only the pointer, so the exact
//                        length is recovered from the cell table when the
//                        board registered its WRAM as a state cell (the
//                        h-family boards do -- see `wram_region_bytes`),
//                        and the documented upper bound `kMapperWramBytes`
//                        is used otherwise.
//   sources 1..24       the state cell's own length (`MapperCell::len`).
//   source 254 (CHR 0)  `g_bus.chr_size()[0]`: the engine keeps the chip's
//                        byte count next to its pointer, and every loader
//                        sets it to the buffer's real length
//                        (src/ines_load.cpp:316, src/unif_load.cpp:147).
//   source 255 (NTARAM) 0x800 -- `extern uint8_t (&NTARAM)[0x800]`
//                        (src/ppu_class.h:386).
// ---------------------------------------------------------------------------

// The engine's cartridge WRAM window is $6000-$7FFF, i.e. 8 KiB.  Every Rust
// board that hands the executor a WRAM buffer of its own allocates exactly
// that much (nrom / latch / addrlatch `WRAM_SIZE = 8192`, f19
// `DUMMY_CHR_LEN = 8192`); the boards that register their WRAM as a state
// cell carry their real length there (h02 SSSNROM 16384, h03 EDU2000
// 32768) and are measured exactly by `wram_region_bytes` below.  This is
// the upper bound used when the board did NOT register its WRAM as a cell:
// it is the largest WRAM any current board hands over, so no legal op is
// refused by it.
constexpr uint32_t kMapperWramBytes = 0x8000u;

// The PPU's name-table RAM: `extern uint8_t (&NTARAM)[0x800]` (ppu_class.h).
constexpr uint32_t kMapperNtaramBytes = 0x800u;

// One nametable page is 1 KiB -- what op 10 points the PPU at.
constexpr uint32_t kMapperNametableBytes = 0x400u;

// `FCEU_CheatAddRAM(pages, addr, p)` registers `pages` slots of the cheat
// translation array, and that array is indexed by `cpu_address >> 10`
// (src/cheat.cpp:84), so one slot covers 1 KiB and `pages` slots make
// `pages * 0x400` bytes of the buffer reachable.
constexpr uint32_t kMapperCheatSlotBytes = 0x400u;

// The exact length of the WRAM buffer the executor was handed, when the board
// registered it as a state cell: the h-family boards allocate their WRAM
// through `StateCells::add` and report the very same pointer as their WRAM
// (h03: `let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_EDU2000)?;` and
// `wram_ptr()` returns it), so the cell table knows its length.  `Env` itself
// cannot carry it -- it is a frozen ABI surface.
uint32_t wram_region_bytes(const Env& env) noexcept {
    if (env.cells && env.wram) {
        for (uint32_t i = 0; i < env.cell_count; ++i) {
            const MapperCell& cell = env.cells[i];
            if (cell.ptr == env.wram && cell.len != 0) return cell.len;
        }
    }
    return kMapperWramBytes;
}

// P1-4: resolve a memory-source id to a buffer pointer AND the number of
// bytes that buffer holds.  Null means the id is unknown, names a cell the
// context does not own, or names an engine buffer while `allow_engine` is
// false -- the caller turns that into a hard error.
//
//   0        the context WRAM
//   1..=24   state cell `id - 1` (only ids the cell table actually covers)
//   254      CHR chip 0's current buffer      (op 10 only)
//   255      the engine's NTARAM              (op 10 only)
uint8_t* resolve_mem(const Env& env, uint8_t source, bool allow_engine,
                     uint32_t* out_len) noexcept {
    if (out_len) *out_len = 0;
    if (source == FCEUX11_MAPPER_MEM_WRAM) {
        if (!env.wram) return nullptr;
        if (out_len) *out_len = wram_region_bytes(env);
        return env.wram;
    }
    if (source >= FCEUX11_MAPPER_MEM_CELL_BASE &&
        source < FCEUX11_MAPPER_MEM_CHR0) {
        const uint32_t idx =
            static_cast<uint32_t>(source - FCEUX11_MAPPER_MEM_CELL_BASE);
        if (!env.cells || idx >= env.cell_count) return nullptr;
        const MapperCell& cell = env.cells[idx];
        if (!cell.ptr || cell.len == 0) return nullptr;
        if (out_len) *out_len = cell.len;
        return cell.ptr;
    }
    if (allow_engine) {
        if (source == FCEUX11_MAPPER_MEM_CHR0) {
            uint8_t* p = fceu11::g_bus.chr_ptr()[0];
            if (!p) return nullptr;
            if (out_len) *out_len = fceu11::g_bus.chr_size()[0];
            return p;
        }
        if (source == FCEUX11_MAPPER_MEM_NTARAM) {
            if (out_len) *out_len = kMapperNtaramBytes;
            return &NTARAM[0];
        }
    }
    return nullptr;
}

}  // namespace

bool init_failed() noexcept { return g_init_failed; }
void clear_init_failed() noexcept { g_init_failed = false; }
void set_init_failed() noexcept { g_init_failed = true; }

bool test_inject_init_failure(uint32_t board) noexcept {
    const char* env = std::getenv("FCEUX11_TEST_MAPPER_INIT_FAIL");
    if (!env || env[0] == '\0' || env[0] == '0') return false;
    if (board >= kMaxProbedBoards) return false;
    if (g_probe_fired[board]) return false;
    g_probe_fired[board] = true;
    return true;
}

void register_dipswitch_state(uint8_t* dipswitch) noexcept {
    if (!dipswitch) return;
    // Legacy registers the byte as AddExState(&dipswitch, 1, 0, "DIPSW").
    // The tag is part of the savestate layout, so it is spelled out here
    // instead of being derived from a Rust-side constant: the savestate
    // chunk names are the engine's contract, not the mapper ABI's.
    AddExState(dipswitch, 1, 0, "DIPSW");
}

bool apply_op(const PlanOp& op, const Env& env) noexcept {
    switch (op.kind) {
        case FCEUX11_MAPPER_OP_SETPRG8:
            setprg8(op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETPRG8R:  // aux = chip
            setprg8r(op.aux, op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETPRG16:
            setprg16(op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETPRG32:
            setprg32(op.a, op.b);
            return true;
        // P3 batch 1: chip-selectable PRG16 / PRG32 mappings (mapper 53's
        // multi-chip board).  aux = chip, a = CPU address, b = bank.
        case FCEUX11_MAPPER_OP_SETPRG16R:
            setprg16r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETPRG32R:
            setprg32r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETCHR1:
            setchr1(op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETCHR4:
            setchr4(op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETCHR8:
            setchr8(op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETMIRROR:
            setmirror(op.a);
            return true;
        // P1-4: setmirrorw(a, b, c, d) -- one page index per byte of op.a.
        case FCEUX11_MAPPER_OP_SETMIRRORW:
            setmirrorw(op.a & 0xFFu, (op.a >> 8) & 0xFFu,
                       (op.a >> 16) & 0xFFu, (op.a >> 24) & 0xFFu);
            return true;
        // P1-4: setntamem(source + offset, ram, page).  aux = memory source,
        // a = offset, b = page | ram << 8.  An unknown source, an out-of-range
        // cell, a page outside 0..=3 or a ram flag other than 0 / 1 is refused
        // -- never clamped, because a clamped nametable page is a wrong
        // picture with no error.
        case FCEUX11_MAPPER_OP_SETNTAMEM: {
            const uint32_t page = op.b & 0xFFu;
            const uint32_t ram = (op.b >> 8) & 0xFFu;
            if ((op.b >> 16) != 0 || page > 3u || ram > 1u) {
                FCEU_PrintError("%s: SETNTAMEM bad page/ram field %u", env.tag,
                                static_cast<unsigned>(op.b));
                return false;
            }
            uint32_t region_len = 0;
            uint8_t* base = resolve_mem(env, op.aux, true, &region_len);
            if (!base) {
                FCEU_PrintError("%s: SETNTAMEM unknown or empty memory source %u",
                                env.tag, static_cast<unsigned>(op.aux));
                return false;
            }
            // S-31: the PPU reads a whole 1 KiB nametable page out of
            // `base + op.a`, so the page must lie inside the region.
            if (op.a > region_len ||
                region_len - op.a < kMapperNametableBytes) {
                FCEU_PrintError(
                    "%s: SETNTAMEM offset %u + %u exceeds the %u-byte memory "
                    "source %u",
                    env.tag, static_cast<unsigned>(op.a),
                    kMapperNametableBytes, region_len,
                    static_cast<unsigned>(op.aux));
                return false;
            }
            setntamem(base + op.a, static_cast<int>(ram), page);
            return true;
        }
        case FCEUX11_MAPPER_OP_INSTALL_READ: {
            // Handler id 22 is the engine's open-bus reader (legacy
            // `SetReadHandler(range, nullptr)` resolves to `ANull`). It is an
            // engine handler like id 0 — no family table entry is needed.
            if (op.aux == FCEUX11_MAPPER_HANDLER_ANULL) {
                SetReadHandler(static_cast<int32>(op.a), static_cast<int32>(op.b),
                               nullptr);
                return true;
            }
            const readfunc fn = (op.aux == FCEUX11_MAPPER_HANDLER_CART_BR)
                                    ? engine_read_handler()
                                    : find_read(env, op.aux);
            if (!fn) {
                FCEU_PrintError("%s: unknown read handler id %u", env.tag,
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetReadHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), fn);
            return true;
        }
        case FCEUX11_MAPPER_OP_INSTALL_WRITE: {
            const writefunc fn = (op.aux == FCEUX11_MAPPER_HANDLER_CART_BW)
                                     ? engine_write_handler()
                                     : find_write(env, op.aux);
            if (!fn) {
                FCEU_PrintError("%s: unknown write handler id %u", env.tag,
                                static_cast<unsigned>(op.aux));
                return false;
            }
            SetWriteHandler(static_cast<int32>(op.a), static_cast<int32>(op.b), fn);
            return true;
        }
        // P1-4: aux = memory source (0 = WRAM, 1+k = cell k), a = pages |
        // offset << 8, b = addr.  aux == 0 / offset == 0 is the pre-P1-4
        // encoding, so existing boards emit the same bytes.
        case FCEUX11_MAPPER_OP_CHEAT_RAM: {
            uint32_t region_len = 0;
            uint8_t* base = resolve_mem(env, op.aux, false, &region_len);
            if (!base) {
                FCEU_PrintError("%s: CHEAT_RAM unknown or empty memory source %u",
                                env.tag, static_cast<unsigned>(op.aux));
                return false;
            }
            const uint32_t pages = op.a & 0xFFu;
            const uint32_t offset = op.a >> 8;
            // S-31: `pages` slots of 1 KiB each make `pages * 0x400` bytes of
            // the buffer reachable through the cheat translation array, so
            // the whole span must lie inside the region.
            const uint32_t span = pages * kMapperCheatSlotBytes;
            if (offset > region_len || region_len - offset < span) {
                FCEU_PrintError(
                    "%s: CHEAT_RAM offset %u + %u exceeds the %u-byte memory "
                    "source %u",
                    env.tag, static_cast<unsigned>(offset), span, region_len,
                    static_cast<unsigned>(op.aux));
                return false;
            }
            FCEU_CheatAddRAM(static_cast<int>(pages), op.b, base + offset);
            return true;
        }
        // P3-0 前置 A: the 8 KiB CHR window of a named chip. There is no
        // address argument — the window is fixed at $0000-$1FFF.
        case FCEUX11_MAPPER_OP_SETCHR8R:  // aux = chip, b = bank
            setchr8r(op.aux, op.b);
            return true;
        // addrlatch P1-e (D5): re-apply the CHR mapping of one chip with the
        // buffer it already has, flipping the write-protection flag. Legacy
        // mapper 227 calls SetupCartCHRMapping(0, chr_ptr[0], 0x2000, writable)
        // on every sync, so the chip's current buffer is the input.
        case FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE:  // aux = chip, a = size, b = writable
            SetupCartCHRMapping(static_cast<int>(op.aux),
                                fceu11::g_bus.chr_ptr()[op.aux],
                                op.a,
                                static_cast<int>(op.b));
            return true;
        // ---- MMC3 framework expansion P1-a: mapping kinds 16..=19 --------
        case FCEUX11_MAPPER_OP_SETCHR1R:  // aux = chip, a = addr, b = bank
            setchr1r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETCHR2:  // a = addr, b = bank
            setchr2(op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETCHR4R:  // aux = chip, a = addr, b = bank
            setchr4r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        // P3 batch 2 prep: chip-selectable 2 KiB CHR mapping (mapper 77).
        case FCEUX11_MAPPER_OP_SETCHR2R:  // aux = chip, a = addr, b = bank
            setchr2r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        // P3 batch 2: chip-selectable 2 KiB PRG mapping (origF04).
        case FCEUX11_MAPPER_OP_SETPRG2R:  // aux = chip, a = addr, b = bank
            setprg2r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        case FCEUX11_MAPPER_OP_SETPRG4R:  // aux = chip, a = addr, b = bank
            setprg4r(static_cast<int>(op.aux), op.a, op.b);
            return true;
        // ---- P1-d: IRQ lines are requested by Rust, applied here ----------
        case FCEUX11_MAPPER_OP_IRQ_BEGIN:  // aux = IRQ source mask
            X6502_IRQBegin(static_cast<int>(op.aux));
            return true;
        case FCEUX11_MAPPER_OP_IRQ_END:  // aux = IRQ source mask
            X6502_IRQEnd(static_cast<int>(op.aux));
            return true;
        // ---- P1-4: chip buffers over Rust-owned memory (kinds 22 / 23) ----
        // aux = chip, a = memory source (wram or a cell), b = size | ram << 31.
        // The engine buffers (254 / 255) are refused: pointing a PRG / CHR
        // chip at a buffer an op does not own is not a mapping a board can
        // mean.
        case FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING: {
            if (op.a > 0xFFu) {
                FCEU_PrintError("%s: SETUP_PRG_MAPPING bad source %u", env.tag,
                                static_cast<unsigned>(op.a));
                return false;
            }
            uint32_t region_len = 0;
            uint8_t* p = resolve_mem(env, static_cast<uint8_t>(op.a), false,
                                     &region_len);
            if (!p) {
                FCEU_PrintError("%s: SETUP_PRG_MAPPING unknown or empty memory source %u",
                                env.tag, static_cast<unsigned>(op.a));
                return false;
            }
            // S-31: the engine maps `size` bytes of this region, so a size
            // past the region's end is an out-of-bounds read.
            const uint32_t size = op.b & 0x7FFFFFFFu;
            if (size > region_len) {
                FCEU_PrintError(
                    "%s: SETUP_PRG_MAPPING size %u exceeds the %u-byte memory "
                    "source %u",
                    env.tag, size, region_len, static_cast<unsigned>(op.a));
                return false;
            }
            SetupCartPRGMapping(op.aux, p, size,
                                static_cast<int>((op.b >> 31) & 1u));
            return true;
        }
        case FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING: {
            if (op.a > 0xFFu) {
                FCEU_PrintError("%s: SETUP_CHR_MAPPING bad source %u", env.tag,
                                static_cast<unsigned>(op.a));
                return false;
            }
            uint32_t region_len = 0;
            uint8_t* p = resolve_mem(env, static_cast<uint8_t>(op.a), false,
                                     &region_len);
            if (!p) {
                FCEU_PrintError("%s: SETUP_CHR_MAPPING unknown or empty memory source %u",
                                env.tag, static_cast<unsigned>(op.a));
                return false;
            }
            // S-31: the engine maps `size` bytes of this region, so a size
            // past the region's end is an out-of-bounds read.
            const uint32_t size = op.b & 0x7FFFFFFFu;
            if (size > region_len) {
                FCEU_PrintError(
                    "%s: SETUP_CHR_MAPPING size %u exceeds the %u-byte memory "
                    "source %u",
                    env.tag, size, region_len, static_cast<unsigned>(op.a));
                return false;
            }
            SetupCartCHRMapping(op.aux, p, size,
                                static_cast<int>((op.b >> 31) & 1u));
            return true;
        }
        default:
            FCEU_PrintError("%s: unknown plan op kind %u", env.tag,
                            static_cast<unsigned>(op.kind));
            return false;
    }
}

void apply_plan(const Plan& plan, const Env& env) noexcept {
    if (env.last_plan_len) *env.last_plan_len = 0;
    if (env.last_plan_errors) *env.last_plan_errors = 0;

    // `len` is bounded by the Rust side: `Plan::push` refuses to overflow
    // rather than truncating, so it can never exceed the slots of `ops`
    // (FCEUX11_MAPPER_MAX_PLAN_OPS, 32 since rev 5).
    const uint32_t n = plan.len;
    for (uint32_t i = 0; i < n; ++i) {
        if (!apply_op(plan.ops[i], env)) {
            if (env.last_plan_errors) ++*env.last_plan_errors;
            set_init_failed();
            return;
        }
        if (env.last_plan_len) ++*env.last_plan_len;
    }
}

}  // namespace mapper_exec
}  // namespace fceu11
