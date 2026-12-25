/* FCE Ultra - NES/Famicom Emulator
*
* Copyright notice for this file:
*	Copyright (C) 2016 Cluster
*	http://clusterrr.com
*	clusterrr@clusterrr.com
*
* This program is free software; you can redistribute it and/or modify
* it under the terms of the GNU General Public License as published by
* the Free Software Foundation; either version 2 of the License, or
* (at your option) any later version.
*
* This program is distributed in the hope that it will be useful,
* but WITHOUT ANY WARRANTY; without even the implied warranty of
* MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.	See the
* GNU General Public License for more details.
*
* You should have received a copy of the GNU General Public License
* along with this program; if not, write to the Free Software
* Foundation, Inc., 51 Franklin Street, Fifth Floor, Boston, MA	02110-1301	USA
*/

/*
MMC3-based multicart mapper with CHR RAM, CHR ROM and PRG RAM

$6000-7FFF:	A~[011xxxxx xxMRSBBB]	Multicart reg
This register can only be written to if PRG-RAM is enabled and writable (see $A001)
and BBB = 000 (power on state)

BBB = CHR+PRG block select bits (A19, A18, A17 for both PRG and CHR)
S = PRG block size & mirroring mode (0=128k with normal MMC3, 1=256k with TxSROM-like single-screen mirroring)
R = CHR mode (0=CHR ROM	 1=CHR RAM)
M = CHR block size (0=256k	 1=128k)
ignored when S is 0 for some reason

Example Game:
--------------------------
7 in 1 multicart (Amarello, TMNT2, Contra, Ninja Cat, Ninja Crusaders, Rainbow Islands 2)
*/

// External plan P3d-1: the board lives in the Rust MMC3 state machine
// (boards/mmc3/mod.rs, Board::UnlBmc810131c); this file keeps only the Init
// symbol the UNIF loader calls (unif_bmap.h is unchanged).

#include "mapper_mmc3_rust.h"

void BMC810131C_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBmc810131c); }
