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
// mapper_f01_rust.cpp -- mapper family F01 (62 / 71 / 72 / 75 / 79 / 88+154 /
// 108 / 120) on the Rust backend (P3 batch 1).
//
// This file is the one translation unit that calls the mapper C ABI for the
// family.  Everything that decides mapping state lives in
// src/rust/crates/fceux11-mapper/src/boards/f01.rs; this bridge only:
//
//   * forwards the board write windows to fceux11_mapper_write through one
//     distinct C++ thunk per preallocated handler id (113..=120), so handler
//     identity stays observable;
//   * registers the legacy ex-state cells in registration order through the
//     shared register_cells helper;
//   * exposes the Power / Reset / StateRestore phase thunks.
//
// Handler id allocation (global, frozen):
//   113 F01_M62_WRITE   114 F01_M71_WRITE   115 F01_M72_WRITE
//   116 F01_M75_WRITE   117 F01_M79_WRITE   118 F01_M88_WRITE (88 / 154)
//   119 F01_M108_WRITE  120 F01_M120_WRITE
//
// Legacy parity notes:
//   * only mapper 62 installs info->Reset (legacy Mapper62_Init is the only
//     Init in the family that sets info->Reset); every board installs
//     GameStateRestore.
//   * the legacy boards keep file-scope statics that Power sometimes does not
//     reset; the Rust context starts at zero and is released at the next init,
//     like the other bridges.  Close is handled by the existing
//     MapperStrategyA::on_close / release_mapper_resources path.

#include "mapper_f01_rust.h"
#include "mapper_rust_bridge.h"
#include "mapper_rust_exec.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, setprg*/setchr*
#include "rust/fceux11_rust.h"    // fceux11_mapper_*

namespace {

fceu11::mapper_bridge::BridgeState g_state;

void F01M62Write(uint32_t A, uint8_t V);
void F01M71Write(uint32_t A, uint8_t V);
void F01M72Write(uint32_t A, uint8_t V);
void F01M75Write(uint32_t A, uint8_t V);
void F01M79Write(uint32_t A, uint8_t V);
void F01M88Write(uint32_t A, uint8_t V);
void F01M108Write(uint32_t A, uint8_t V);
void F01M120Write(uint32_t A, uint8_t V);

const fceu11::mapper_exec::WriteHandlerEntry kWrites[] = {
	{FCEUX11_MAPPER_HANDLER_F01_M62_WRITE, F01M62Write},
	{FCEUX11_MAPPER_HANDLER_F01_M71_WRITE, F01M71Write},
	{FCEUX11_MAPPER_HANDLER_F01_M72_WRITE, F01M72Write},
	{FCEUX11_MAPPER_HANDLER_F01_M75_WRITE, F01M75Write},
	{FCEUX11_MAPPER_HANDLER_F01_M79_WRITE, F01M79Write},
	{FCEUX11_MAPPER_HANDLER_F01_M88_WRITE, F01M88Write},
	{FCEUX11_MAPPER_HANDLER_F01_M108_WRITE, F01M108Write},
	{FCEUX11_MAPPER_HANDLER_F01_M120_WRITE, F01M120Write},
};

fceu11::mapper_exec::Env make_env() noexcept {
	return fceu11::mapper_bridge::make_env(
		g_state, "mapper f01 rust", nullptr, 0, kWrites,
		sizeof(kWrites) / sizeof(kWrites[0]));
}

void forward_write(uint32_t A, uint8_t V) {
	if (!g_state.ctx) {
		FCEU_PrintError("mapper f01 rust: write without a context");
		fceu11::mapper_exec::set_init_failed();
		return;
	}
	Plan plan;
	std::memset(&plan, 0, sizeof(plan));
	if (fceux11_mapper_write(g_state.ctx, A, V, 0, &plan) != 0) {
		FCEU_PrintError("mapper f01 rust: write failed");
		fceu11::mapper_exec::set_init_failed();
		return;
	}
	fceu11::mapper_exec::apply_plan(plan, make_env());
}

void F01M62Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M71Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M72Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M75Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M79Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M88Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M108Write(uint32_t A, uint8_t V) { forward_write(A, V); }
void F01M120Write(uint32_t A, uint8_t V) { forward_write(A, V); }

}  // namespace

void fceu11::F01RustPower(void) {
	mapper_bridge::apply_power(g_state, "mapper f01 rust", make_env());
}

void fceu11::F01RustReset(void) {
	mapper_bridge::apply_reset(g_state, "mapper f01 rust", make_env());
}

void fceu11::F01RustStateRestore(int version) {
	(void)version;
	mapper_bridge::apply_resync(g_state, "mapper f01 rust", make_env());
}

void fceu11::F01RustInit(CartInfo* info, uint32_t board) {
	// Release the previous context (the Rust context is created fresh per
	// load, mirroring the legacy statics being re-initialised).
	mapper_bridge::release(g_state);

	const MapperSpec spec = mapper_bridge::make_spec(board, info);

	MapperInit init;
	std::memset(&init, 0, sizeof(init));
	if (!mapper_bridge::create_context(g_state, spec, "mapper f01 rust",
	                                   &init)) {
		return;
	}

	// Legacy ex-state cells in registration order (BANK/MODE, PREG/MIRR, ...).
	mapper_bridge::register_cells(init);

	if (info) {
		info->Power = F01RustPower;
		// Legacy Mapper62_Init is the only Init in the family that sets
		// info->Reset; the other boards inherit the loader default.
		if (board == 62) {
			info->Reset = F01RustReset;
		}
	}
	GameStateRestore = F01RustStateRestore;
}
