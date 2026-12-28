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
// mapper_f01_probe.h -- the mapper family F01 behavioural fingerprint probe.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P3
// batch 1, family F01: boards 62 / 71 / 72 / 75 / 79 / 88+154 / 108 / 120).
// The existing per-board anchors (tests/fixtures/golden_mapper/mapper*.bin)
// only capture the 16-byte StrategyA cart metadata, and mapper 154 has no
// byte-diff case at all.  This probe drives every F01 board through its public
// Init symbol the way the loader does and records a compact text snapshot per
// step.
//
// Every board is driven in its own fresh process (the test harness spawns one
// child per scenario): the legacy boards keep file-scope statics, mapper 88 /
// 154 share them, and Init/Power do not clear every register.  The parent
// aggregates the children into one fixture, so the same golden stays valid
// whether the boards are legacy C++ or the Rust backend.
//
// What one snapshot records:
//   p=  the 20 CPU 2 KiB pages $6000-$FFFF as the 8 KiB bank-fill byte;
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF as two page-id bytes each;
//   m=  the 4 nametable pages (0/1/x) and PPUNTARAM;
//   i=  the FCEU_IQEXT line level;
//   r=  bytes read through installed read handlers at $6000/$7000/$8000/
//       $A000/$C000/$E000 ("--" when the default handler is in place);
//   k=  (state steps) the board's savestate chunks in registration order as
//       tag:hexpayload.
// The hooks step also records which engine slots Init / Power installed and
// which write / read windows are non-default (function identity vs address
// 0 is compared, never the raw pointer value).

#ifndef FCEUX11_MAPPER_F01_PROBE_H
#define FCEUX11_MAPPER_F01_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper*_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_f01_probe {

struct ChunkSpec {
	const char* tag;
	uint32_t    len;
};

struct Step {
	std::string label;
	std::string snapshot;
};

/// The ex-state chunks of one board, in legacy AddExState registration order.
inline const std::vector<ChunkSpec>& state_chunks(uint32_t board) {
	static const std::vector<ChunkSpec> k62  = {{"BANK", 1}, {"MODE", 2}};
	static const std::vector<ChunkSpec> k71  = {{"PREG", 1}, {"MIRR", 1}};
	static const std::vector<ChunkSpec> k72  = {{"PREG", 1}, {"CREG", 1}};
	static const std::vector<ChunkSpec> k75  = {{"MODE", 1}, {"CREG", 2}, {"PREG", 3}};
	static const std::vector<ChunkSpec> k79  = {{"CREG", 1}, {"PREG", 1}};
	static const std::vector<ChunkSpec> k88  = {{"CMD", 1}, {"MIRR", 1}, {"REGS", 8}};
	static const std::vector<ChunkSpec> k108 = {{"REG", 1}};
	static const std::vector<ChunkSpec> k120 = {{"REG", 1}};
	switch (board) {
	case 62: return k62;
	case 71: return k71;
	case 72: return k72;
	case 75: return k75;
	case 79: return k79;
	case 88:
	case 154: return k88;
	case 108: return k108;
	case 120: return k120;
	default: return k108;
	}
}

inline std::string hex_byte(uint8_t v) {
	static const char kDigits[] = "0123456789abcdef";
	std::string out(2, '0');
	out[0] = kDigits[(v >> 4) & 0x0F];
	out[1] = kDigits[v & 0x0F];
	return out;
}

class Driver {
public:
	static constexpr size_t kPrgSize = 2 * 1024 * 1024;  // 256 x 8 KiB banks
	static constexpr size_t kChrSize = 512 * 1024;        // 512 x 1 KiB pages

	Driver() : prg_(kPrgSize, 0), chr_(kChrSize, 0) {
		for (size_t b = 0; b < kPrgSize / 0x2000; ++b) {
			std::memset(prg_.data() + b * 0x2000, static_cast<int>(b & 0xFF), 0x2000);
		}
		for (size_t p = 0; p < kChrSize / 0x0400; ++p) {
			uint8_t* q = chr_.data() + p * 0x0400;
			std::memset(q, 0xE7, 0x0400);
			q[0] = static_cast<uint8_t>(p & 0xFF);
			q[1] = static_cast<uint8_t>((p >> 8) & 0xFF);
		}
		prg_base_ = prg_.data();
		chr_base_ = chr_.data();
	}

	/// Prepare the bus and run the board Init, exactly like the loader does.
	void setup_and_init(uint32_t board, int mirror) {
		board_ = board;
		// The global hook slots are cleared before Init so a stale hook from
		// an earlier board can never leak into this probe.
		GameHBIRQHook = nullptr;
		GameHBIRQHook2 = nullptr;
		PPU_hook = nullptr;
		GameStateRestore = nullptr;
		ResetCartMapping();
		SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
		SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
		CartInfo info;
		std::memset(&info, 0, sizeof(info));
		info.mapper_number = board;
		info.mirror = mirror;
		info.battery = 0;
		switch (board) {
		case 62: Mapper62_Init(&info); break;
		case 71: Mapper71_Init(&info); break;
		case 72: Mapper72_Init(&info); break;
		case 75: Mapper75_Init(&info); break;
		case 79: Mapper79_Init(&info); break;
		case 88: Mapper88_Init(&info); break;
		case 154: Mapper154_Init(&info); break;
		case 108: Mapper108_Init(&info); break;
		case 120: Mapper120_Init(&info); break;
		default: break;
		}
		info_ = info;
		has_info_ = true;
	}

	bool has_power() const { return has_info_ && info_.Power != nullptr; }
	bool has_reset() const { return has_info_ && info_.Reset != nullptr; }
	bool has_restore() const { return GameStateRestore != nullptr; }

	void power() {
		if (has_power()) info_.Power();
	}

	void reset() {
		if (has_reset()) info_.Reset();
	}

	void write(uint32_t addr, uint8_t value) {
		writefunc w = GetWriteHandler(static_cast<int32>(addr));
		if (w) w(addr, value);
	}

	uint8_t read(uint32_t addr) {
		readfunc r = GetReadHandler(static_cast<int32>(addr));
		return r ? r(addr) : 0xEE;
	}

	bool installed_write(uint32_t addr) const {
		return GetWriteHandler(static_cast<int32>(addr)) !=
		       GetWriteHandler(0);
	}

	bool installed_read(uint32_t addr) const {
		return GetReadHandler(static_cast<int32>(addr)) !=
		       GetReadHandler(0);
	}

	void state_restore() {
		if (GameStateRestore) GameStateRestore(0);
	}

	/// Force every mapping away from the board's current state so the restore
	/// hook has something visible to undo.
	void corrupt() {
		fceu11::g_bus.setprg32(0x8000, 0x20);
		fceu11::g_bus.setprg8(0x6000, 0x30);
		fceu11::g_bus.setprg8(0xC000, 0x31);
		fceu11::g_bus.setprg8(0xE000, 0x32);
		fceu11::g_bus.setchr8(0x10);
		fceu11::g_bus.setmirror(2);
	}

	int irq_level() const {
		return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
	}

	std::string init_flags() const {
		std::string out = "power=";
		out += has_power() ? '1' : '0';
		out += ";reset=";
		out += has_reset() ? '1' : '0';
		out += ";restore=";
		out += has_restore() ? '1' : '0';
		return out;
	}

	/// Non-default write / read windows at representative boundary addresses.
	std::string window_summary() const {
		static const uint32_t kW[] = {
			0x4000, 0x4100, 0x41FF, 0x5FFF, 0x6000, 0x7FFF, 0x8000, 0x8FFF,
			0x9000, 0x9FFF, 0xA000, 0xB000, 0xC000, 0xE000, 0xEFFF, 0xF000, 0xFFFF
		};
		static const uint32_t kR[] = {
			0x4100, 0x6000, 0x7000, 0x7FFF, 0x8000, 0xFFFF
		};
		std::string out = "w=";
		for (uint32_t a : kW) out += installed_write(a) ? '1' : '0';
		out += ";r=";
		for (uint32_t a : kR) out += installed_read(a) ? '1' : '0';
		return out;
	}

	std::vector<uint8_t> save_state() const {
		EMUFILE_MEMORY mem;
		if (!FCEUSS_SaveMS(&mem, 0)) return {};
		const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
		return std::vector<uint8_t>(p, p + mem.size());
	}

	std::string chunk_summary() const {
		const std::vector<uint8_t> st = save_state();
		if (st.empty()) return "NOSTATE";
		std::string out;
		size_t pos = 0;
		for (const ChunkSpec& spec : state_chunks(board_)) {
			bool found = false;
			for (size_t i = pos; i + 8 <= st.size(); ++i) {
				if (std::memcmp(&st[i], spec.tag, 4) != 0) continue;
				const uint32_t size = static_cast<uint32_t>(st[i + 4]) |
				                      (static_cast<uint32_t>(st[i + 5]) << 8) |
				                      (static_cast<uint32_t>(st[i + 6]) << 16) |
				                      (static_cast<uint32_t>(st[i + 7]) << 24);
				if (size != spec.len) continue;
				if (i + 8 + size > st.size()) continue;
				if (!out.empty()) out += ',';
				out += spec.tag;
				out += ':';
				for (uint32_t j = 0; j < size; ++j) {
					out += hex_byte(st[i + 8 + j]);
				}
				pos = i + 8 + size;
				found = true;
				break;
			}
			if (!found) {
				if (!out.empty()) out += ',';
				out += spec.tag;
				out += ":MISS";
			}
		}
		return out;
	}

	std::string snapshot(bool with_chunks = false) const {
		std::string out;
		out.reserve(160);
		out += "p=";
		for (int i = 12; i < 32; ++i) {
			if (i > 12) out += ',';
			append_cpu_page(out, fceu11::g_bus.page()[i],
			                static_cast<uint32_t>(i) << 11);
		}
		out += ";c=";
		for (int i = 0; i < 8; ++i) {
			if (i > 0) out += ',';
			append_chr_page(out, fceu11::g_bus.vpage()[i],
			                static_cast<uint32_t>(i) << 10);
		}
		out += ";m=";
		for (int i = 0; i < 4; ++i) {
			const uint8_t* vp = ::vnapage[i];
			if (vp == ::NTARAM) out += '0';
			else if (vp == ::NTARAM + 0x400) out += '1';
			else out += 'x';
		}
		out += hex_byte(::PPUNTARAM);
		out += ";i=";
		out += (irq_level() ? '1' : '0');
		out += ";r=";
		static const uint32_t kReads[] = {
			0x6000, 0x7000, 0x8000, 0xA000, 0xC000, 0xE000
		};
		for (int i = 0; i < 6; ++i) {
			if (i > 0) out += ',';
			if (!installed_read(kReads[i])) {
				out += "--";
			} else {
				readfunc fn = GetReadHandler(static_cast<int32>(kReads[i]));
				out += hex_byte(fn ? fn(kReads[i]) : 0xEE);
			}
		}
		if (with_chunks) {
			out += ";k=";
			out += chunk_summary();
		}
		return out;
	}

private:
	void append_cpu_page(std::string& out, const uint8_t* page, uint32_t addr) const {
		const uint8_t* p = page ? page + addr : nullptr;
		if (!p || p < prg_base_ || p >= prg_base_ + kPrgSize) {
			out += "----";
			return;
		}
		out += hex_byte(*p);
	}

	void append_chr_page(std::string& out, const uint8_t* page, uint32_t addr) const {
		const uint8_t* p = page ? page + addr : nullptr;
		if (!p || p < chr_base_ || p + 1 >= chr_base_ + kChrSize) {
			out += "----";
			return;
		}
		out += hex_byte(p[0]);
		out += hex_byte(p[1]);
	}

	const uint8_t* prg_base_ = nullptr;
	const uint8_t* chr_base_ = nullptr;
	CartInfo info_{};
	bool has_info_ = false;
	uint32_t board_ = 0;
	std::vector<uint8_t> prg_;
	std::vector<uint8_t> chr_;
};

/// The fixed write sequence over one board's behaviour surface.
inline std::vector<Step> drive(uint32_t board, int mirror) {
	std::vector<Step> steps;
	Driver d;
	d.setup_and_init(board, mirror);
	steps.push_back({"hooks_init", d.init_flags() + ";" + d.window_summary()});
	d.power();
	steps.push_back({"hooks_power", d.window_summary()});
	auto snap = [&](const std::string& label, bool chunks = false) {
		steps.push_back({label, d.snapshot(chunks)});
	};
	auto w = [&](uint32_t a, uint8_t v) { d.write(a, v); };
	auto restore = [&](const std::string& prefix) {
		d.corrupt();
		snap(prefix + "_corrupt");
		d.state_restore();
		snap(prefix + "_after");
	};

	snap("power");
	snap("state_power", true);

	switch (board) {
	case 62: {
		w(0x7FFF, 0xAA);
		snap("w_7fff_outside");
		w(0x8000, 0x00);
		snap("w_8000_zero");
		w(0x801F, 0x03);
		snap("w_801f_chr");
		w(0x8020, 0x02);
		snap("w_8020_prg16");
		w(0x8040, 0x01);
		snap("w_8040_prg32_b6");
		w(0x8060, 0x03);
		snap("w_8060_prg16_b6");
		w(0x8280, 0x01);
		snap("w_8280_mirror_hi");
		w(0x8260, 0x02);
		snap("w_8260_prg16_b5_hi");
		w(0x82A0, 0x02);
		snap("w_82a0_prg16_b5_mirror");
		w(0xFFFF, 0x03);
		snap("w_ffff_max");
		w(0x8000, 0x01);
		snap("w_8000_bank1");
		snap("state_writes", true);
		restore("restore");
		d.reset();
		snap("reset1");
		w(0x82A0, 0x02);
		snap("after_reset_write");
		d.reset();
		snap("reset2");
		snap("state_after_reset", true);
		break;
	}
	case 71: {
		restore("restore_hardmirr");
		w(0x9000, 0x10);
		snap("w_9000_mir1");
		w(0x9000, 0x00);
		snap("w_9000_mir0");
		w(0x9001, 0x10);
		snap("w_9001_mir1");
		w(0x9FFF, 0x20);
		snap("w_9fff_mir0");
		w(0x8FFF, 0x07);
		snap("w_8fff_bank");
		w(0xA000, 0x55);
		snap("w_a000_bank");
		w(0x8000, 0xFF);
		snap("w_8000_bank_ff");
		w(0xFFFF, 0x03);
		snap("w_ffff_bank");
		w(0x9000, 0x10);
		snap("w_9000_mir3");
		w(0x7FFF, 0xAA);
		snap("w_7fff_outside");
		snap("state_writes", true);
		restore("restore_mirr");
		break;
	}
	case 72: {
		w(0x8000, 0x00);
		snap("w_8000_00");
		w(0x9000, 0x85);
		snap("w_preg_only");
		w(0xA000, 0x4C);
		snap("w_creg_only");
		w(0xB000, 0xCF);
		snap("w_both");
		w(0xFFFF, 0x80);
		snap("w_ffff_preg0");
		w(0x8000, 0x40);
		snap("w_8000_creg0");
		w(0x6000, 0xFF);
		snap("w_6000_outside");
		w(0x7FFF, 0xCF);
		snap("w_7fff_outside");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	case 75: {
		w(0x8000, 0x05);
		snap("w_8000_preg0");
		w(0x9000, 0x02);
		snap("w_9000_mode2");
		w(0x9001, 0x04);
		snap("w_9001_mode4");
		w(0x9FFF, 0x05);
		snap("w_9fff_mode5");
		w(0x9000, 0x00);
		snap("w_9000_mode0");
		w(0xA000, 0x0A);
		snap("w_a000_preg1");
		w(0xC000, 0x15);
		snap("w_c000_preg2");
		w(0xE000, 0xFF);
		snap("w_e000_creg0");
		w(0xF000, 0x03);
		snap("w_f000_creg1");
		w(0xB000, 0x77);
		snap("w_b000_noop");
		w(0xD000, 0x77);
		snap("w_d000_noop");
		w(0x8FFF, 0x07);
		snap("w_8fff_preg0");
		w(0xEFFF, 0x0A);
		snap("w_efff_creg0");
		w(0xFFFF, 0x0C);
		snap("w_ffff_creg1");
		w(0x9000, 0x06);
		snap("w_9000_mode6");
		w(0xE000, 0x03);
		snap("w_e000_creg0_03");
		w(0xF000, 0x09);
		snap("w_f000_creg1_09");
		w(0x7FFF, 0xAA);
		snap("w_7fff_outside");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	case 79: {
		w(0x4100, 0xFF);
		snap("w_4100_ff");
		w(0x4101, 0x00);
		snap("w_4101_00");
		w(0x5000, 0x08);
		snap("w_5000_08");
		w(0x5FFF, 0x02);
		snap("w_5fff_02");
		w(0x4100, 0x00);
		snap("w_4100_00");
		w(0x4100, 0x10);
		snap("w_4100_10");
		w(0x4100, 0x08);
		snap("w_4100_08");
		w(0x6000, 0xFF);
		snap("w_6000_outside");
		w(0x4000, 0xFF);
		snap("w_4000_outside");
		w(0x8000, 0x05);
		snap("w_8000_05");
		w(0xFFFF, 0x0E);
		snap("w_ffff_0e");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	case 88:
	case 154: {
		w(0x8000, 0x05);
		snap("w_8000_cmd5");
		w(0x8001, 0x0B);
		snap("w_8001_reg5");
		const uint8_t rv[8] = {0x0E, 0x12, 0x04, 0x05, 0x06, 0x07, 0x11, 0x22};
		for (uint32_t i = 0; i < 8; ++i) {
			w(0x8000, static_cast<uint8_t>(i));
			w(0x8001, rv[i]);
			snap("reg" + std::to_string(i));
		}
		w(0x8000, 0x0F);
		snap("cmd_mask0f");
		w(0x8000, 0x40);
		snap("mirror1");
		w(0x8000, 0x80);
		snap("mirror2");
		w(0x8000, 0xC0);
		snap("mirror3");
		w(0x8002, 0xC0);
		snap("w_8002_alias");
		w(0x8003, 0x2A);
		snap("w_8003_alias");
		w(0x9FFE, 0x07);
		snap("w_9ffe_cmd");
		w(0xFFFF, 0x33);
		snap("w_ffff_reg");
		w(0x8000, 0xC0);
		snap("mirror3_pre_restore");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	case 108: {
		w(0x8000, 0x05);
		snap("w_8000_05");
		w(0x8FFF, 0x0A);
		snap("w_8fff_0a");
		w(0x9000, 0x77);
		snap("w_9000_outside");
		w(0xEFFF, 0x77);
		snap("w_efff_outside");
		w(0xF000, 0x03);
		snap("w_f000_03");
		w(0xF000, 0xC3);
		snap("w_f000_c3");
		w(0xFFFF, 0x07);
		snap("w_ffff_07");
		w(0x7FFF, 0x99);
		snap("w_7fff_nowrite");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	case 120: {
		w(0x41FF, 0x05);
		snap("w_41ff_05");
		w(0x4100, 0x03);
		snap("w_4100_noop");
		w(0x41FE, 0x03);
		snap("w_41fe_noop");
		w(0x4200, 0x03);
		snap("w_4200_noop");
		w(0x5FFF, 0x02);
		snap("w_5fff_noop");
		w(0x41FF, 0xFF);
		snap("w_41ff_ff");
		w(0x41FF, 0xF8);
		snap("w_41ff_f8");
		w(0x41FF, 0x0D);
		snap("w_41ff_0d");
		w(0x6000, 0x11);
		snap("w_6000_nowrite");
		w(0x40FF, 0x01);
		snap("w_40ff_outside");
		snap("state_writes", true);
		restore("restore");
		break;
	}
	default:
		break;
	}
	return steps;
}

}  // namespace mapper_f01_probe

#endif  // FCEUX11_MAPPER_F01_PROBE_H
