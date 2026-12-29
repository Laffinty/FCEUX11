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
// mapper_p3b_anchor_probe.h -- P3 batch 2 anchor probe (worker B:
// stable keys origF11 / origF12 / origF14).
//
// Plan: P3 family split and parallel execution protocol (r4, 2026-12-27).
// Baseline: P3 batch 2 execution baseline (2026-12-29).
//
// Scope (legacy files -> current generator families):
//   origF11 (current F09): iNES 28 / 132 / 172 / 173 / 216 / 225 / 255 / 228
//       and UNIF 22211 (recorded only; reuses UNL22211_Init like iNES 132).
//       Files: 28.cpp, 01-222.cpp, bonza.cpp, 225.cpp, 228.cpp.
//   origF12 (current F10): iNES 31 / 235 and UNIF 8157 / 70in1 / 70in1B.
//       Files: inlnsf.cpp, 235.cpp, 8157.cpp, bmc70in1.cpp (uses setprg16r).
//   origF14 (current F12): iNES 117 / 183 and UNIF TF1201 (HBlank).
//       Files: 117.cpp, 183.cpp, tf-1201.cpp.
//
// Each scenario drives one board through its public Init symbol the way the
// loader does (setup bus -> MapperXX_Init / UNLxx_Init -> Power -> fixed CPU
// writes/reads -> HBlank hook calls -> Reset -> StateRestore -> FCEUSS_SaveMS).
// Everything touched is a public engine entry point, so the same frozen
// fixtures stay valid after the boards move to the Rust backend.
//
// Every scenario runs in a FRESH SUBPROCESS (the test re-executes itself with
// --scenario/--out): the legacy boards keep file-scope statics and Init/Power
// do not clear every register, so sharing a process would leak state.
//
// What one snapshot records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KiB page index>
//       ("----" when the page does not point into the probe PRG buffers);
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1 KiB page index in the probe
//       CHR buffer ("----" when outside);
//   m=  the 4 nametable pages as 0 (NTARAM+0) / 1 (NTARAM+0x400) / x plus
//       the PPUNTARAM byte;
//   i=  the FCEU_IQEXT line level;
//   d=  the current CPU data bus byte;
//   r=  bytes read through the installed read handlers at the scenario read
//       list (hex per address);
//   k=  (state steps only) the board's savestate chunks in registration order
//       as tag:hexpayload -- pins chunk order, lengths and saved bytes.
//
// The separate "init" step records which engine hooks Init installed
// (power / reset / restore / cpu / hb / hb2 / ppu); the "windows_post" step
// records which write / read windows are non-default after Power, comparing
// handler identity against GetWriteHandler(0) / GetReadHandler(0).

#ifndef FCEUX11_MAPPER_P3B_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_P3B_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping, head
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper*_Init, head
#include "unif.h"      // UNL22211_Init / UNL8157_Init / BMC70in1*_Init / UNLTF1201_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT / X6502_IRQEnd
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_p3b_anchor_probe {

struct ChunkSpec {
	const char* tag;
	uint32_t    len;
};

struct Step {
	std::string label;
	std::string snapshot;
};

enum class Family { F11 = 0, F12 = 1, F14 = 2 };

enum class Kind {
	M28, M132, M172, M173, UNIF22211, M216, M225, M255, M228,
	M31, M235_64, M235_128, UNL8157, UNL8157_SPLIT, BMC70IN1, BMC70IN1B,
	M117, M183, UNLTF1201,
};

struct ScenarioInfo {
	const char* name;
	Family      family;
	Kind        kind;
	int         board;   // iNES number (0 for UNIF-name scenarios)
};

inline const std::vector<ScenarioInfo>& all_scenarios() {
	static const std::vector<ScenarioInfo> k = {
		{"f11_m28",        Family::F11, Kind::M28,        28},
		{"f11_m132",       Family::F11, Kind::M132,       132},
		{"f11_m172",       Family::F11, Kind::M172,       172},
		{"f11_m173",       Family::F11, Kind::M173,       173},
		{"f11_unif22211",  Family::F11, Kind::UNIF22211,  0},
		{"f11_m216",       Family::F11, Kind::M216,       216},
		{"f11_m225",       Family::F11, Kind::M225,       225},
		{"f11_m255",       Family::F11, Kind::M255,       255},
		{"f11_m228",       Family::F11, Kind::M228,       228},
		{"f12_m31",        Family::F12, Kind::M31,        31},
		{"f12_m235_64",    Family::F12, Kind::M235_64,    235},
		{"f12_m235_128",   Family::F12, Kind::M235_128,   235},
		{"f12_unl8157",    Family::F12, Kind::UNL8157,    0},
		{"f12_unl8157_split", Family::F12, Kind::UNL8157_SPLIT, 0},
		{"f12_70in1",      Family::F12, Kind::BMC70IN1,   0},
		{"f12_70in1B",     Family::F12, Kind::BMC70IN1B,  0},
		{"f14_m117",       Family::F14, Kind::M117,       117},
		{"f14_m183",       Family::F14, Kind::M183,       183},
		{"f14_unltf1201",  Family::F14, Kind::UNLTF1201,  0},
	};
	return k;
}

/// The ex-state chunks of one board, in legacy AddExState registration order.
inline const std::vector<ChunkSpec>& state_chunks(Kind kind) {
	static const std::vector<ChunkSpec> k28 = {
		{"REG", 1}, {"CHR", 1}, {"PRG", 1}, {"MODE", 1}, {"OUTR", 1}};
	static const std::vector<ChunkSpec> k132 = {
		{"REGS", 4}, {"CMD", 1}};
	static const std::vector<ChunkSpec> k216 = {
		{"PREG", 1}, {"CREG", 1}};
	static const std::vector<ChunkSpec> k225 = {
		{"PROT", 4}, {"PRG", 1}, {"CHR", 1}, {"MODE", 1}, {"MIRR", 1}};
	static const std::vector<ChunkSpec> k228 = {
		{"MRAM", 4}, {"AREG", 2}, {"VREG", 1}};
	static const std::vector<ChunkSpec> k31 = {
		{"REGS", 8}};
	static const std::vector<ChunkSpec> k235 = {
		{"CREG", 2}, {"OB", 1}, {"UROM", 1}, {"UDTA", 1}};
	static const std::vector<ChunkSpec> k8157 = {
		{"REST", 1}, {"CREG", 2}};
	static const std::vector<ChunkSpec> k70 = {
		{"LB", 1}, {"DPSW", 1}, {"PRG", 1}, {"CHR", 1}, {"BM", 1}, {"MIRR", 1}};
	static const std::vector<ChunkSpec> k117 = {
		{"IRQA", 1}, {"IRQC", 1}, {"IRQL", 1}, {"PREG", 4}, {"CREG", 8}, {"MREG", 1}};
	static const std::vector<ChunkSpec> k183 = {
		{"PRG", 4}, {"CHR", 8}, {"MIRR", 1}, {"IRQC", 1}, {"IRQP", 1}, {"IRQA", 1}};
	static const std::vector<ChunkSpec> ktf = {
		{"PRG0", 1}, {"PRG1", 1}, {"MIRR", 1}, {"SWAP", 1},
		{"CHR", 8}, {"IRQC", 1}, {"IRQP", 1}, {"IRQA", 1}};
	switch (kind) {
	case Kind::M28: return k28;
	case Kind::M132:
	case Kind::M172:
	case Kind::M173:
	case Kind::UNIF22211: return k132;
	case Kind::M216: return k216;
	case Kind::M225:
	case Kind::M255: return k225;
	case Kind::M228: return k228;
	case Kind::M31: return k31;
	case Kind::M235_64:
	case Kind::M235_128: return k235;
	case Kind::UNL8157:
	case Kind::UNL8157_SPLIT: return k8157;
	case Kind::BMC70IN1:
	case Kind::BMC70IN1B: return k70;
	case Kind::M117: return k117;
	case Kind::M183: return k183;
	case Kind::UNLTF1201: return ktf;
	}
	return k31;
}

/// Read-back addresses handed to the installed read handlers in r=.
inline const std::vector<uint32_t>& read_addrs(Kind kind) {
	static const std::vector<uint32_t> k28 = {0x6000, 0x7FFF, 0x8000, 0xFFFF};
	static const std::vector<uint32_t> k132 = {0x4100, 0x8000, 0xFFFF};
	static const std::vector<uint32_t> k216 = {0x5000, 0x8000, 0xFFFF};
	static const std::vector<uint32_t> k225 = {
		0x5000, 0x5800, 0x5801, 0x5802, 0x5803, 0x8000, 0xFFFF};
	static const std::vector<uint32_t> k228 = {
		0x5000, 0x5001, 0x5003, 0x8000, 0xFFFF};
	static const std::vector<uint32_t> k31 = {0x8000, 0x8FFF, 0x9000, 0xFFFF};
	static const std::vector<uint32_t> k235 = {0x8000, 0xFFFF};
	static const std::vector<uint32_t> k8157 = {
		0x8000, 0x8005, 0x800F, 0x8FF0, 0xFFFF};
	static const std::vector<uint32_t> k70 = {
		0x8000, 0x8005, 0x800F, 0x8010, 0xFFFF};
	static const std::vector<uint32_t> k117 = {
		0x8000, 0xA000, 0xC000, 0xE000, 0xFFFF};
	static const std::vector<uint32_t> k183 = {
		0x6000, 0x8000, 0xA000, 0xC000, 0xE000, 0xFFFF};
	static const std::vector<uint32_t> ktf = {
		0x8000, 0xA000, 0xC000, 0xE000, 0xFFFF};
	switch (kind) {
	case Kind::M28: return k28;
	case Kind::M132:
	case Kind::M172:
	case Kind::M173:
	case Kind::UNIF22211: return k132;
	case Kind::M216: return k216;
	case Kind::M225:
	case Kind::M255: return k225;
	case Kind::M228: return k228;
	case Kind::M31: return k31;
	case Kind::M235_64:
	case Kind::M235_128: return k235;
	case Kind::UNL8157:
	case Kind::UNL8157_SPLIT: return k8157;
	case Kind::BMC70IN1:
	case Kind::BMC70IN1B: return k70;
	case Kind::M117: return k117;
	case Kind::M183: return k183;
	case Kind::UNLTF1201: return ktf;
	}
	return k235;
}

inline std::string hex_byte(uint8_t v) {
	static const char kDigits[] = "0123456789abcdef";
	std::string out(2, '0');
	out[0] = kDigits[(v >> 4) & 0x0F];
	out[1] = kDigits[v & 0x0F];
	return out;
}

inline std::string hex_u32(uint32_t v) {
	static const char kDigits[] = "0123456789abcdef";
	std::string out;
	bool started = false;
	for (int shift = 28; shift >= 0; shift -= 4) {
		const uint8_t d = static_cast<uint8_t>((v >> shift) & 0x0F);
		if (d != 0 || started || shift == 0) {
			out += kDigits[d];
			started = true;
		}
	}
	return out;
}

/// Drives one board through its public entry points.
class Driver {
public:
	explicit Driver(Kind kind) : kind_(kind) {
		size_t prg0_size = 2 * 1024 * 1024;
		size_t prg1_size = 0;
		chr_size_ = 1024 * 1024;
		switch (kind_) {
		case Kind::M235_64:  prg0_size = 64 * 1024; break;
		case Kind::M235_128: prg0_size = 128 * 1024; break;
		case Kind::UNL8157:  prg0_size = 512 * 1024; break;
		case Kind::UNL8157_SPLIT:
			prg0_size = 512 * 1024;
			prg1_size = 512 * 1024;
			break;
		default: break;
		}
		prg0_.resize(prg0_size);
		for (size_t i = 0; i < prg0_.size(); ++i) {
			prg0_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^
			                                (((i >> 4) & 0x0F) << 4) ^
			                                (i & 0x0F));
		}
		if (prg1_size) {
			prg1_.resize(prg1_size);
			for (size_t i = 0; i < prg1_.size(); ++i) {
				prg1_[i] = static_cast<uint8_t>((((i >> 11) & 0xFF) ^
				                                 (((i >> 4) & 0x0F) << 4) ^
				                                 (i & 0x0F)) ^ 0x5A);
			}
		}
		chr_.resize(chr_size_);
		for (size_t p = 0; p < chr_.size() / 0x400; ++p) {
			uint8_t* q = chr_.data() + p * 0x400;
			std::memset(q, 0xE7, 0x400);
			q[0] = static_cast<uint8_t>(p & 0xFF);
			q[1] = static_cast<uint8_t>((p >> 8) & 0xFF);
		}
		prg0_base_ = prg0_.data();
		prg1_base_ = prg1_.empty() ? nullptr : prg1_.data();
		chr_base_ = chr_.data();
	}

	/// Prepare the bus the way the loader does before a board Init runs.
	/// Also clears every engine hook global and resets the cart mapping.
	void setup_bus() {
		GameHBIRQHook = nullptr;
		GameHBIRQHook2 = nullptr;
		PPU_hook = nullptr;
		GameStateRestore = nullptr;
		fceu11::cpu_instance().set_map_irq_hook(nullptr);
		fceu11::cpu_instance().native_layout().DB = 0;
		fceu11::cpu_instance().set_scanline(0);
		X6502_IRQEnd(FCEU_IQEXT);
		ResetCartMapping();
		SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32_t>(prg0_.size()), 0);
		SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(chr_.size()), 0);
		if (!prg1_.empty()) {
			SetupCartPRGMapping(1, prg1_.data(),
			                    static_cast<uint32_t>(prg1_.size()), 0);
		}
	}

	/// The board's public Init symbol (kept by the migration).
	void init_board(int board) {
		head.ROM_size = 0;
		if (kind_ == Kind::M235_64) {
			head.ROM_size = 4;
		} else if (kind_ == Kind::M235_128) {
			head.ROM_size = 8;
		}
		CartInfo info;
		std::memset(&info, 0, sizeof(info));
		info.mapper_number = board;
		info.mirror = 0;
		info.battery = 0;
		switch (kind_) {
		case Kind::M28: Mapper28_Init(&info); break;
		case Kind::M132:
		case Kind::UNIF22211: UNL22211_Init(&info); break;
		case Kind::M172: Mapper172_Init(&info); break;
		case Kind::M173: Mapper173_Init(&info); break;
		case Kind::M216: Mapper216_Init(&info); break;
		case Kind::M225: Mapper225_Init(&info); break;
		case Kind::M255: Mapper255_Init(&info); break;
		case Kind::M228: Mapper228_Init(&info); break;
		case Kind::M31: Mapper31_Init(&info); break;
		case Kind::M235_64:
		case Kind::M235_128: Mapper235_Init(&info); break;
		case Kind::UNL8157:
		case Kind::UNL8157_SPLIT: UNL8157_Init(&info); break;
		case Kind::BMC70IN1: BMC70in1_Init(&info); break;
		case Kind::BMC70IN1B: BMC70in1B_Init(&info); break;
		case Kind::M117: Mapper117_Init(&info); break;
		case Kind::M183: Mapper183_Init(&info); break;
		case Kind::UNLTF1201: UNLTF1201_Init(&info); break;
		}
		info_ = info;
		has_info_ = true;
	}

	void power() {
		if (has_info_ && info_.Power) info_.Power();
	}

	void reset() {
		if (has_info_ && info_.Reset) info_.Reset();
	}

	void write(uint32_t addr, uint8_t value) {
		writefunc w = GetWriteHandler(static_cast<int32>(addr));
		if (w) w(addr, value);
	}

	uint8_t read(uint32_t addr) const {
		readfunc r = GetReadHandler(static_cast<int32>(addr));
		return r ? r(addr) : 0xEE;
	}

	void set_db(uint8_t v) {
		fceu11::cpu_instance().native_layout().DB = v;
	}

	uint8_t db() const {
		return fceu11::cpu_instance().native_layout().DB;
	}

	void set_scanline(int v) {
		fceu11::cpu_instance().set_scanline(v);
	}

	/// The HBlank hook slot (M117IRQHook / M183IRQCounter / UNLTF1201IRQCounter).
	void hb() {
		if (GameHBIRQHook) GameHBIRQHook();
	}

	bool has_hb() const { return GameHBIRQHook != nullptr; }
	bool has_hb2() const { return GameHBIRQHook2 != nullptr; }
	bool has_ppu_hook() const { return PPU_hook != nullptr; }
	bool has_cpu_hook() const { return fceu11::cpu_instance().map_irq_hook() != nullptr; }
	bool has_state_restore() const { return GameStateRestore != nullptr; }

	/// The savestate-restore hook (StateRestore / the Rust thunk).
	void state_restore() {
		if (GameStateRestore) GameStateRestore(0);
	}

	/// Force every mapping away from the board's current state so the
	/// restore hook has something visible to undo.
	void corrupt_mapping() {
		fceu11::g_bus.setprg32(0x8000, 0x2A);
		fceu11::g_bus.setprg8(0x6000, 0x30);
		fceu11::g_bus.setprg8(0xA000, 0x31);
		fceu11::g_bus.setchr8(0x55);
		fceu11::g_bus.setmirror(0);
	}

	int irq_level() const {
		return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
	}

	/// Engine hook installation flags (recorded right after Init).
	std::string init_flags() const {
		std::string out = "power=";
		out += (has_info_ && info_.Power) ? '1' : '0';
		out += ";reset=";
		out += (has_info_ && info_.Reset) ? '1' : '0';
		out += ";restore=";
		out += has_state_restore() ? '1' : '0';
		out += ";cpu=";
		out += has_cpu_hook() ? '1' : '0';
		out += ";hb=";
		out += has_hb() ? '1' : '0';
		out += ";hb2=";
		out += has_hb2() ? '1' : '0';
		out += ";ppu=";
		out += has_ppu_hook() ? '1' : '0';
		return out;
	}

	/// Which write / read windows are non-default after Power.
	std::string window_summary() const {
		static const uint32_t kWindows[] = {
			0x4100, 0x5000, 0x5800, 0x6000, 0x6800, 0x7000, 0x8000, 0x8800,
			0x9000, 0xA000, 0xB000, 0xC000, 0xD000, 0xE000, 0xF000, 0xFFFF,
		};
		writefunc wdef = GetWriteHandler(0);
		readfunc rdef = GetReadHandler(0);
		std::string out = "w=";
		for (uint32_t a : kWindows) {
			out += (GetWriteHandler(static_cast<int32>(a)) != wdef) ? '1' : '0';
		}
		out += ";r=";
		for (uint32_t a : kWindows) {
			out += (GetReadHandler(static_cast<int32>(a)) != rdef) ? '1' : '0';
		}
		return out;
	}

	/// The savestate bytes (uncompressed, level 0).
	std::vector<uint8_t> save_state() const {
		EMUFILE_MEMORY mem;
		if (!FCEUSS_SaveMS(&mem, 0)) return {};
		const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
		return std::vector<uint8_t>(p, p + mem.size());
	}

	/// The board's ex-state chunks, extracted in the expected order.
	std::string chunk_summary() const {
		const std::vector<uint8_t> st = save_state();
		if (st.empty()) return "NOSTATE";
		std::string out;
		size_t pos = 0;
		for (const ChunkSpec& spec : state_chunks(kind_)) {
			char tag[4] = {0, 0, 0, 0};
			for (int k = 0; k < 4 && spec.tag[k]; ++k) tag[k] = spec.tag[k];
			bool found = false;
			for (size_t i = pos; i + 8 <= st.size(); ++i) {
				if (std::memcmp(&st[i], tag, 4) != 0) continue;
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

	/// One compact state line (see the header comment for the fields).
	std::string snapshot(bool with_chunks = false) const {
		std::string out;
		out.reserve(480);
		out += "p=";
		for (int i = 12; i < 32; ++i) {
			if (i > 12) out += ',';
			const uint8_t* ptr = page_ptr(fceu11::g_bus.page()[i],
			                              static_cast<uint32_t>(i) << 11);
			out += describe_prg(ptr);
		}
		out += ";c=";
		for (int i = 0; i < 8; ++i) {
			if (i > 0) out += ',';
			const uint8_t* ptr = page_ptr(fceu11::g_bus.vpage()[i],
			                              static_cast<uint32_t>(i) << 10);
			out += describe_chr(ptr);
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
		out += irq_level() ? '1' : '0';
		out += ";d=";
		out += hex_byte(db());
		out += ";r=";
		for (uint32_t a : read_addrs(kind_)) {
			readfunc fn = GetReadHandler(static_cast<int32>(a));
			out += hex_byte(fn ? fn(a) : 0xEE);
		}
		if (with_chunks) {
			out += ";k=";
			out += chunk_summary();
		}
		return out;
	}

private:
	static const uint8_t* page_ptr(const uint8_t* p, uint32_t cpu_addr) {
		if (!p) return nullptr;
		return p + cpu_addr;
	}

	std::string describe_prg(const uint8_t* ptr) const {
		if (!ptr) return "----";
		if (prg0_base_ && ptr >= prg0_base_ && ptr < prg0_base_ + prg0_.size()) {
			const size_t off = static_cast<size_t>(ptr - prg0_base_);
			return "0:" + hex_u32(static_cast<uint32_t>(off >> 11));
		}
		if (prg1_base_ && ptr >= prg1_base_ && ptr < prg1_base_ + prg1_.size()) {
			const size_t off = static_cast<size_t>(ptr - prg1_base_);
			return "1:" + hex_u32(static_cast<uint32_t>(off >> 11));
		}
		return "----";
	}

	std::string describe_chr(const uint8_t* ptr) const {
		if (!ptr || !chr_base_ || ptr < chr_base_ ||
		    ptr >= chr_base_ + chr_size_) {
			return "----";
		}
		const size_t off = static_cast<size_t>(ptr - chr_base_);
		return hex_u32(static_cast<uint32_t>(off >> 10));
	}

	Kind kind_;
	std::vector<uint8_t> prg0_;
	std::vector<uint8_t> prg1_;
	std::vector<uint8_t> chr_;
	size_t chr_size_ = 0;
	const uint8_t* prg0_base_ = nullptr;
	const uint8_t* prg1_base_ = nullptr;
	const uint8_t* chr_base_ = nullptr;
	CartInfo info_{};
	bool has_info_ = false;
};

/// The fixed write / hook sequence over one scenario's behaviour surface.
inline std::vector<Step> drive(const ScenarioInfo& sc) {
	std::vector<Step> steps;
	Driver d(sc.kind);
	d.setup_bus();
	d.init_board(sc.board);
	steps.push_back(Step{"init", d.init_flags()});
	d.power();
	steps.push_back(Step{"power", d.snapshot(true)});
	steps.push_back(Step{"windows_post", d.window_summary()});

	auto snap = [&](const std::string& label, bool chunks = false) {
		steps.push_back(Step{label, d.snapshot(chunks)});
	};
	auto w = [&](uint32_t addr, uint8_t value) { d.write(addr, value); };

	switch (sc.kind) {
	// ---- origF11 -----------------------------------------------------------
	case Kind::M28: {
		w(0x5000, 0x00);
		w(0x8000, 0x02);
		snap("reg0_chr2");
		w(0x5000, 0x00);
		w(0x8000, 0x83);
		snap("reg0_chr3");
		w(0x5000, 0x01);
		w(0x8000, 0x0B);
		snap("reg1_prg0b");
		w(0x5000, 0xFF);
		w(0x8000, 0x22);
		snap("exp_ff_outer22");
		w(0x5000, 0x02);
		w(0x8000, 0x01);
		snap("exp_02_reg0");
		const uint8_t modes[] = {
			0x00, 0x01, 0x02, 0x03, 0x04, 0x08, 0x0C, 0x10,
			0x14, 0x18, 0x1C, 0x20, 0x24, 0x28, 0x2C, 0x30,
			0x34, 0x38, 0x3C, 0x41,
		};
		for (uint8_t m : modes) {
			w(0x5000, 0x80);
			w(0x8000, m);
			snap(std::string("mode_") + hex_byte(m));
		}
		w(0x5000, 0x80);
		w(0x8000, 0x7F);
		snap("mode_7f_masked");
		w(0x5000, 0x81);
		w(0x8000, 0xFF);
		snap("outer_ff");
		w(0x5000, 0x81);
		w(0x8000, 0x03);
		snap("outer_03");
		d.reset();
		snap("reset1");
		w(0x5000, 0x01);
		w(0x8000, 0x05);
		snap("post_reset_prg5");
		d.reset();
		snap("reset2");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M132:
	case Kind::M172:
	case Kind::M173:
	case Kind::UNIF22211: {
		w(0x4100, 0x11);
		snap("lo0_11");
		w(0x4101, 0x22);
		snap("lo1_22");
		w(0x4102, 0x33);
		snap("lo2_33");
		w(0x4103, 0x44);
		snap("lo3_44");
		w(0x8000, 0x00);
		snap("cmd_00");
		w(0x8000, 0x10);
		snap("cmd_10");
		w(0x8000, 0x20);
		snap("cmd_20");
		w(0x8000, 0x30);
		snap("cmd_30");
		w(0x8000, 0xFF);
		snap("cmd_ff");
		w(0x4102, 0x0C);
		w(0x8000, 0x00);
		snap("r2_0c");
		w(0x4102, 0x04);
		w(0x8000, 0x00);
		snap("r2_04");
		w(0x4102, 0x03);
		w(0x8000, 0x00);
		snap("r2_03");
		w(0x4102, 0x0F);
		w(0x8000, 0x00);
		snap("r2_0f");
		w(0x4101, 0xF0);
		w(0x4102, 0x0F);
		snap("lo_read_ff");
		w(0x4101, 0x0F);
		w(0x4102, 0x00);
		snap("lo_read_0f");
		w(0x8000, 0x80);
		snap("cmd_80");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M216: {
		w(0x5000, 0xAA);
		snap("w5000_noop");
		w(0x8000, 0xFF);
		snap("hi_8000");
		w(0x8001, 0x00);
		snap("hi_8001");
		w(0x8008, 0x56);
		snap("hi_8008");
		w(0x800E, 0x12);
		snap("hi_800e");
		w(0x800F, 0x34);
		snap("hi_800f");
		w(0x8FFF, 0x78);
		snap("hi_8fff");
		w(0x8010, 0x9A);
		snap("hi_8010");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M225:
	case Kind::M255: {
		d.set_db(0x5A);
		snap("db_5a");
		w(0x5000, 0x0F);
		snap("lo_5000_gate");
		w(0x5800, 0xF1);
		snap("lo_5800");
		w(0x5801, 0x22);
		snap("lo_5801");
		w(0x5802, 0x33);
		snap("lo_5802");
		w(0x5803, 0x44);
		snap("lo_5803");
		w(0x5804, 0x55);
		snap("lo_5804_alias");
		w(0x5FFF, 0x66);
		snap("lo_5fff");
		w(0x8000, 0xFF);
		snap("w8000");
		w(0x9000, 0x00);
		snap("w9000");
		w(0xAFC0, 0x00);
		snap("wafc0");
		w(0xC123, 0x00);
		snap("wc123");
		w(0xFFFF, 0x00);
		snap("wffff");
		w(0x803F, 0x00);
		snap("w803f");
		d.reset();
		snap("reset1");
		d.reset();
		snap("reset2");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M228: {
		w(0x5000, 0x0F);
		snap("ram0_f");
		w(0x5001, 0xAA);
		snap("ram1_a");
		w(0x5002, 0x05);
		snap("ram2_5");
		w(0x5003, 0x0C);
		snap("ram3_c");
		w(0x8000, 0x01);
		snap("w8000_v1");
		w(0x8067, 0x02);
		snap("w8067_v2");
		w(0x8867, 0x03);
		snap("w8867_v3");
		w(0x9067, 0x00);
		snap("w9067_v0");
		w(0x9867, 0x01);
		snap("w9867_v1");
		w(0xA867, 0x02);
		snap("wa867_v2");
		w(0xC867, 0x03);
		snap("wc867_v3");
		w(0xE867, 0x00);
		snap("we867_v0");
		w(0x8060, 0x03);
		snap("w8060_v3");
		w(0x806F, 0x02);
		snap("w806f_v2");
		w(0x8FFF, 0x01);
		snap("w8fff_v1");
		w(0x9800, 0x02);
		snap("w9800_page30");
		d.reset();
		snap("reset");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	// ---- origF12 -----------------------------------------------------------
	case Kind::M31: {
		const uint8_t vals[8] = {
			0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88};
		for (int i = 0; i < 8; ++i) {
			w(0x5000 + i, vals[i]);
			snap(std::string("reg") + std::to_string(i));
		}
		w(0x5008, 0x99);
		snap("alias_reg0");
		w(0x5FFF, 0xAB);
		snap("alias_reg7");
		w(0x6000, 0xCD);
		snap("w6000_outside");
		w(0x4FFF, 0xEF);
		snap("w4fff_outside");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M235_64: {
		w(0x8000, 0x77);
		snap("w8000");
		w(0x8001, 0x00);
		snap("w8001");
		d.set_db(0xA5);
		w(0x8002, 0x00);
		snap("w8002_openbus");
		snap("w8002_after_read");
		w(0x8400, 0x00);
		snap("w8400_mirror0");
		w(0x8C00, 0x00);
		snap("w8c00_prg16");
		w(0x9800, 0x00);
		snap("w9800_prg16_bit12");
		w(0x9000, 0x00);
		snap("w9000_prg32");
		d.reset();
		snap("reset");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M235_128: {
		w(0x8001, 0x00);
		snap("w8001_bank1");
		w(0x8002, 0x00);
		snap("w8002_bank2");
		w(0x8003, 0x00);
		snap("w8003_bank3");
		d.set_db(0x3C);
		w(0x8004, 0x00);
		snap("w8004_openbus");
		snap("w8004_after_read");
		d.set_db(0x77);
		w(0x8100, 0x00);
		snap("w8100_openbus2");
		snap("w8100_after_read");
		w(0x8C00, 0x00);
		snap("w8c00_prg16");
		w(0x9800, 0x00);
		snap("w9800_prg16_bit12");
		w(0x8400, 0x00);
		snap("w8400_mirror0");
		d.reset();
		snap("reset1_unrom");
		w(0x8000, 0x05);
		snap("unrom_data5");
		w(0xFFFF, 0x02);
		snap("unrom_data2");
		d.reset();
		snap("reset2_nonunrom");
		d.reset();
		snap("reset3_unrom");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::UNL8157: {
		w(0x8000, 0x00);
		snap("w8000");
		w(0x8004, 0x00);
		snap("w8004_bank1");
		w(0x8002, 0x00);
		snap("w8002_mirror");
		w(0x8020, 0x00);
		snap("w8020_base8");
		w(0x803C, 0x00);
		snap("w803c_base8_bank7");
		w(0x80B4, 0x00);
		snap("w80b4_lbank_bank");
		w(0x8234, 0x00);
		snap("w8234_lbank7");
		w(0x8100, 0x00);
		snap("w8100_base32_remap");
		w(0x81FC, 0x00);
		snap("w81fc_base32_bank7");
		d.reset();
		snap("reset1", true);
		w(0x8100, 0x00);
		snap("base32_reset1_remap");
		d.reset();
		snap("reset2");
		d.reset();
		snap("reset3");
		for (int i = 0; i < 29; ++i) d.reset();
		snap("reset_many", true);
		w(0x8100, 0x00);
		snap("base32_reset0_remap");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::UNL8157_SPLIT: {
		w(0x8000, 0x00);
		snap("w8000_chip0");
		w(0x8004, 0x00);
		snap("w8004_chip0_bank1");
		w(0x8020, 0x00);
		snap("w8020_chip1_b0");
		w(0x803C, 0x00);
		snap("w803c_chip1_b7");
		w(0x80B4, 0x00);
		snap("w80b4_chip1_5_5");
		w(0x8234, 0x00);
		snap("w8234_chip1_5_7");
		w(0x8022, 0x00);
		snap("w8022_chip1_mirror");
		w(0x8020, 0x00);
		d.reset();
		snap("reset1");
		w(0x8020, 0x00);
		snap("chip1_after_reset");
		d.reset();
		snap("reset2");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::BMC70IN1:
	case Kind::BMC70IN1B: {
		w(0x8000, 0xFF);
		snap("lo_8000");
		w(0x8020, 0x00);
		snap("lo_8020");
		w(0x8025, 0x00);
		snap("lo_8025");
		w(0x8003, 0x00);
		snap("lo_8003");
		w(0x9FFF, 0x00);
		snap("lo_9fff");
		w(0xC010, 0x00);
		snap("hi_c010");
		w(0xC020, 0x00);
		snap("hi_c020");
		w(0xC030, 0x00);
		snap("hi_c030");
		w(0xC000, 0x00);
		snap("hi_c000");
		w(0xC013, 0x00);
		snap("hi_c013");
		w(0xC025, 0x00);
		snap("hi_c025");
		w(0xC037, 0x00);
		snap("hi_c037");
		w(0xC010, 0x00);
		snap("hi_c010_b0");
		w(0xC011, 0x00);
		snap("hi_c011_b1");
		w(0xC017, 0x00);
		snap("hi_c017_b7");
		w(0xC025, 0x00);
		snap("hi_c025_b5");
		w(0xC032, 0x00);
		snap("hi_c032_b2");
		w(0xC010, 0x00);
		snap("mode10_read_hw");
		snap("mode10_read_hw2");
		d.reset();
		snap("reset1");
		w(0xC010, 0x00);
		snap("mode10_read_hw_reset1");
		snap("mode10_read_hw_reset1_2");
		d.reset();
		snap("reset2");
		for (int i = 0; i < 13; ++i) d.reset();
		snap("reset_many");
		w(0xC010, 0x00);
		snap("mode10_after_many");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	// ---- origF14 -----------------------------------------------------------
	case Kind::M117: {
		w(0x8000, 0x10);
		snap("prg0");
		w(0x8001, 0x20);
		snap("prg1");
		w(0x8002, 0x30);
		snap("prg2");
		w(0x8003, 0x40);
		snap("prg3");
		w(0x8004, 0x55);
		snap("w8004_noop");
		for (int i = 0; i < 8; ++i) {
			w(0xA000 + i, static_cast<uint8_t>(0x11 + i * 3));
			snap(std::string("chr") + std::to_string(i));
		}
		w(0xA008, 0xEE);
		snap("chr_a008_noop");
		w(0xA00F, 0xDD);
		snap("chr_a00f_noop");
		w(0xD000, 0x01);
		snap("mirror_no_sync");
		w(0x8000, 0x10);
		snap("mirror_sync1");
		w(0xD000, 0x00);
		snap("mirror_back_no_sync");
		w(0x8000, 0x10);
		snap("mirror_sync0");
		w(0xC001, 0x02);
		snap("irql_2");
		w(0xC003, 0x00);
		snap("irq_armed_cnt2", true);
		w(0xE000, 0x01);
		snap("irqa_3", true);
		d.hb();
		snap("hb_a", true);
		d.hb();
		snap("hb_b_irq", true);
		w(0xC002, 0x00);
		snap("irq_end", true);
		d.hb();
		snap("hb_inert");
		w(0xC001, 0x00);
		w(0xC003, 0x00);
		w(0xE000, 0x01);
		snap("irq_zero_count", true);
		d.hb();
		snap("hb_zero_inert", true);
		w(0xE000, 0x00);
		snap("irqa_clear");
		w(0xC001, 0x01);
		w(0xC003, 0x00);
		snap("irqa_bit1_only", true);
		d.hb();
		snap("hb_bit1_inert", true);
		w(0xE000, 0x01);
		snap("irqa_arm1", true);
		d.hb();
		snap("hb_arm1_irq", true);
		w(0xC002, 0x00);
		snap("irq_end2");
		w(0xC005, 0xAA);
		snap("w_c005_noop");
		w(0xD001, 0x01);
		snap("w_d001_noop");
		w(0xE001, 0x00);
		snap("w_e001_noop");
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::M183: {
		w(0x6000, 0x55);
		snap("w6000_noop");
		w(0x6800, 0x99);
		snap("prg3_6800");
		w(0x683F, 0x00);
		snap("prg3_683f");
		w(0x6845, 0x00);
		snap("prg3_6845");
		w(0x8800, 0x12);
		snap("prg0_12");
		w(0xA800, 0x34);
		snap("prg1_34");
		w(0xA000, 0x56);
		snap("prg2_56");
		for (int m = 0; m < 4; ++m) {
			w(0x9800, static_cast<uint8_t>(m));
			snap(std::string("mirr_") + std::to_string(m));
		}
		for (int i = 0; i < 8; ++i) {
			w(0xB000 + (static_cast<uint32_t>(i) << 3),
			  static_cast<uint8_t>(0x01 + i));
			snap(std::string("chr_low") + std::to_string(i));
			w(0xB000 + (static_cast<uint32_t>(i) << 3) + 4,
			  static_cast<uint8_t>(0x0A + i));
			snap(std::string("chr_high") + std::to_string(i));
		}
		w(0xC000, 0x0F);
		snap("chr_c000");
		w(0xC004, 0x0F);
		snap("chr_c004");
		w(0xD008, 0x0A);
		snap("chr_d008");
		w(0xE00C, 0x0B);
		snap("chr_e00c");
		w(0xF000, 0x0F);
		snap("irqc_low_f");
		w(0xF000, 0x03);
		snap("irqc_low_3");
		w(0xF004, 0x0A);
		snap("irqc_high_a");
		w(0xF008, 0x01);
		snap("irqa_on");
		w(0xF00C, 0x00);
		snap("irqpre_16");
		w(0xF000, 0x00);
		w(0xF004, 0x00);
		snap("irqc_zero", true);
		for (int i = 0; i < 253; ++i) d.hb();
		snap("hb_253", true);
		d.hb();
		snap("hb_254_irq", true);
		w(0xF008, 0x00);
		snap("irqa_off", true);
		for (int i = 0; i < 5; ++i) d.hb();
		snap("hb_inert_irqa0", true);
		w(0xF000, 0x00);
		w(0xF004, 0x00);
		w(0xF008, 0x01);
		for (int i = 0; i < 237; ++i) d.hb();
		snap("hb_pre0_237", true);
		d.hb();
		snap("hb_pre0_238_irq", true);
		w(0xF008, 0x00);
		snap("irqa_off2", true);
		w(0xF00C, 0x00);
		w(0xF004, 0x0F);
		w(0xF000, 0x00);
		w(0xF008, 0x01);
		for (int i = 0; i < 13; ++i) d.hb();
		snap("hb_pre16_253", true);
		d.hb();
		snap("hb_pre16_254_irq", true);
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	case Kind::UNLTF1201: {
		w(0x8000, 0x12);
		snap("prg0_12");
		w(0xA000, 0x34);
		snap("prg1_34");
		w(0x9000, 0x01);
		snap("mirr_1");
		w(0x9000, 0x00);
		snap("mirr_0");
		for (int s = 1; s <= 3; ++s) {
			w(0x9001, static_cast<uint8_t>(s));
			snap(std::string("swap") + std::to_string(s));
		}
		w(0x9001, 0x00);
		snap("swap0");
		const uint32_t cbase[4] = {0xB000, 0xC000, 0xD000, 0xE000};
		for (int b = 0; b < 4; ++b) {
			for (int low = 0; low < 4; ++low) {
				const uint8_t v = static_cast<uint8_t>(0x01 + b * 4 + low);
				w(cbase[b] + low, v);
				snap(std::string("chr_") +
				     hex_byte(static_cast<uint8_t>(cbase[b] >> 12)) +
				     "_" + std::to_string(low));
			}
		}
		w(0xB004, 0x0F);
		snap("chr_alias_b004");
		w(0xB001, 0x0F);
		snap("chr_b001");
		w(0x8001, 0x77);
		snap("w8001_noop");
		w(0xF000, 0x05);
		snap("irqc_low5");
		w(0xF002, 0x0A);
		snap("irqc_higha");
		d.set_scanline(0);
		w(0xF001, 0x02);
		snap("arm_scan0_sub8", true);
		for (int i = 0; i < 79; ++i) d.hb();
		snap("hb_79", true);
		d.hb();
		snap("hb_80_irq", true);
		// scanline >= 240: arming does not subtract 8
		d.set_scanline(240);
		w(0xF000, 0x09);
		w(0xF002, 0x0E);
		w(0xF001, 0x02);
		snap("arm_scan240_e9", true);
		for (int i = 0; i < 4; ++i) d.hb();
		snap("hb_scan240_irq", true);
		// scanline < 240: arming subtracts 8
		d.set_scanline(100);
		w(0xF000, 0x09);
		w(0xF002, 0x0E);
		w(0xF001, 0x02);
		snap("arm_scan100_e9_sub8", true);
		for (int i = 0; i < 11; ++i) d.hb();
		snap("hb_scan100_11", true);
		d.hb();
		snap("hb_scan100_12_irq", true);
		// V & 2: V=1 clears IRQa, V=2 sets it; both subtract 8 when scanline < 240
		d.set_scanline(100);
		w(0xF000, 0x00);
		w(0xF002, 0x00);
		w(0xF003, 0x01);
		snap("arm_v1_scan100_sub8", true);
		w(0xF003, 0x02);
		snap("arm_v2_scan100_sub8", true);
		// IRQa == 0 -> HBlank hook inert (scanline >= 240 so no subtract)
		d.set_scanline(240);
		w(0xF001, 0x00);
		snap("irqa_0", true);
		for (int i = 0; i < 5; ++i) d.hb();
		snap("hb_inert", true);
		// boundary 237
		w(0xF000, 0x0B);
		w(0xF002, 0x0E);
		snap("count_eb", true);
		w(0xF001, 0x02);
		snap("arm_eb", true);
		d.hb();
		snap("hb_236", true);
		d.hb();
		snap("hb_237_irq", true);
		d.hb();
		snap("hb_238_no_fire", true);
		snap("state_a", true);
		d.corrupt_mapping();
		snap("corrupt");
		d.state_restore();
		snap("restored");
		snap("state_b", true);
		break;
	}
	}
	return steps;
}

}  // namespace mapper_p3b_anchor_probe

#endif  // FCEUX11_MAPPER_P3B_ANCHOR_PROBE_H
