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
// mapper_f05_probe.h -- the F05 family behavioural fingerprint probe.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P3 batch 1).
//
// Drives one F05 board (27 / 36 / 41 / 46 / 51 / 53 / 57 / 170) through its
// public Init symbol the way the loader does: setup bus -> MapperXX_Init ->
// Power -> fixed CPU writes/reads -> StateRestore -> Reset -> savestate chunks.
// One compact text line per step records the machine-visible state, so the
// fixture captured from the legacy implementation stays valid after the board
// moves to the Rust backend.
//
// Every scene runs in a FRESH SUBPROCESS (the test spawns itself with
// --board/--scene): several legacy boards keep file-scope statics (36's mirr,
// 41's mirror, ...), so the parent never shares one process across boards.
//
// What one snapshot records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KB page index> ("----"
//       when the page points outside the probe buffers; the chip is 0/1/4);
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1KB page index in the CHR buffer
//       ("----" when unmapped);
//   m=  the 4 nametable pages as 0/1/x plus PPUNTARAM;
//   i=  the FCEU_IQEXT line level;
//   r=  reads through the installed read handlers at the board's read list
//       (36's $4100, 57's $6000, 170's $7001/$7777, CartBR $8000/$FFFF);
//   d=  the current CPU data bus byte (170's read handler ORs its low 7 bits);
//   k=  (only on the state steps) the board's savestate chunks in registration
//       order as tag:hexpayload -- pins chunk order, lengths and saved bytes.
//
// The hook summary (separate steps) records the read/write handler pointer
// equivalence classes over 17 probe addresses: distinct handlers get letters
// in first-appearance order ('-' for null).  This pins the exact handler
// windows installed by Power (and 27's two distinct write handlers, 170's
// shared write/read handlers) without depending on absolute addresses.

#ifndef FCEUX11_MAPPER_F05_PROBE_H
#define FCEUX11_MAPPER_F05_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper36/41/46/51/57/170_Init
#include "unif.h"      // UNLCC21_Init / Supervision16_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook / NTARAM / vnapage / PPUNTARAM

namespace mapper_f05_probe {

struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

inline std::vector<ChunkSpec> state_chunks(uint32_t board) {
    switch (board) {
    case 27:  return {{"LATC", 2}};
    case 36:  return {{"LATC", 1}, {"MIRR", 1}};
    case 41:  return {{"MREG", 1}, {"CREG", 1}, {"MIRR", 1}};
    case 46:  return {{"REG0", 1}, {"REG1", 1}};
    case 51:  return {{"BANK", 1}, {"MODE", 1}};
    case 53:  return {{"L1", 1}, {"L2", 1}};
    case 57:  return {{"DPSW", 1}, {"PRG", 1}, {"CHR", 1}};
    case 170: return {{"REGS", 1}};
    }
    return {};
}

inline std::vector<uint32_t> read_addrs(uint32_t board) {
    switch (board) {
    case 27:  return {0x8000, 0x8001, 0xFFFF};
    case 36:  return {0x4100, 0x8000, 0xFFFF};
    case 41:  return {0x8000, 0xFFFF};
    case 46:  return {0x8000, 0xFFFF};
    case 51:  return {0x6000, 0x8000, 0xFFFF};
    case 53:  return {0x6000, 0x8000, 0xFFFF};
    case 57:  return {0x6000, 0x8000, 0xFFFF};
    case 170: return {0x7001, 0x7777, 0x8000, 0xFFFF};
    }
    return {};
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

class Driver {
public:
    Driver(uint32_t board, const std::string& scene)
        : board_(board), scene_(scene) {
        size_t prg0_size = 2 * 1024 * 1024;
        chr_size_ = 8192;
        chip1_size_ = 0;
        chip4_size_ = 0;
        switch (board_) {
        case 27:
            chr_size_ = (scene_ == "chr8k") ? 8192u : 16384u;
            break;
        case 36:
        case 41:
            chr_size_ = 128 * 1024;
            break;
        case 46:
            chr_size_ = 1024 * 1024;
            break;
        case 51:
            chr_size_ = 8192;
            break;
        case 53:
            prg0_size = 4 * 1024 * 1024;
            chr_size_ = 8192;
            if (scene_ == "chip1_4" || scene_ == "chip1") chip1_size_ = 512 * 1024;
            if (scene_ == "chip1_4" || scene_ == "chip4") chip4_size_ = 128 * 1024;
            break;
        default:  // 57, 170
            chr_size_ = 8192;
            break;
        }
        prg0_.resize(prg0_size);
        for (size_t i = 0; i < prg0_.size(); ++i) {
            prg0_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x00);
        }
        if (chip1_size_) {
            prg1_.resize(chip1_size_);
            for (size_t i = 0; i < prg1_.size(); ++i) {
                prg1_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x55);
            }
        }
        if (chip4_size_) {
            prg4_.resize(chip4_size_);
            for (size_t i = 0; i < prg4_.size(); ++i) {
                prg4_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0xAA);
            }
        }
        chr_.resize(chr_size_);
        for (size_t i = 0; i < chr_.size(); ++i) {
            chr_[i] = static_cast<uint8_t>(((i >> 10) & 0xFF) ^ 0xA5);
        }
        prg0_base_ = prg0_.data();
        prg1_base_ = prg1_.data();
        prg4_base_ = prg4_.data();
        chr_base_ = chr_.data();
    }

    void setup_bus() {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32_t>(prg0_.size()), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(chr_size_), 0);
        if (!prg1_.empty()) SetupCartPRGMapping(1, prg1_.data(), static_cast<uint32_t>(prg1_.size()), 0);
        if (!prg4_.empty()) SetupCartPRGMapping(4, prg4_.data(), static_cast<uint32_t>(prg4_.size()), 0);
    }

    void init_board() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_;
        info.mirror = 0;
        info.battery = 0;
        switch (board_) {
        case 27:  UNLCC21_Init(&info); break;
        case 36:  Mapper36_Init(&info); break;
        case 41:  Mapper41_Init(&info); break;
        case 46:  Mapper46_Init(&info); break;
        case 51:  Mapper51_Init(&info); break;
        case 53:  Supervision16_Init(&info); break;
        case 57:  Mapper57_Init(&info); break;
        case 170: Mapper170_Init(&info); break;
        default: break;
        }
        info_ = info;
        has_info_ = true;
    }

    std::string init_summary() const {
        std::string out = "pw=";
        out += (has_info_ && info_.Power) ? '1' : '0';
        out += ";rs=";
        out += (has_info_ && info_.Reset) ? '1' : '0';
        out += ";restore=";
        out += GameStateRestore ? '1' : '0';
        out += ';';
        out += hook_summary();
        return out;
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

    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    /// Handler pointer equivalence classes over the probe address set.
    std::string hook_summary() const {
        static const uint32_t addrs[] = {
            0x4100, 0x5FFF, 0x6000, 0x6502, 0x6503, 0x67FF, 0x6800, 0x7000,
            0x7001, 0x7777, 0x7778, 0x7FFF, 0x8000, 0x8001, 0x8800, 0xFFFE,
            0xFFFF,
        };
        const size_t n = sizeof(addrs) / sizeof(addrs[0]);
        std::string rlabels(n, '-');
        std::string wlabels(n, '-');
        label_handlers(addrs, n, true, rlabels);
        label_handlers(addrs, n, false, wlabels);
        return "r=" + rlabels + ";w=" + wlabels;
    }

    int irq_level() const {
        return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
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
                if (std::memcmp(&st[i], spec.tag, std::strlen(spec.tag)) != 0) continue;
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
        out.reserve(320);
        out += "p=";
        for (int i = 12; i < 32; ++i) {
            if (i > 12) out += ',';
            const uint8_t* ptr = page_ptr(fceu11::g_bus.page()[i], static_cast<uint32_t>(i) << 11);
            out += describe_prg(ptr);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {
            if (i > 0) out += ',';
            const uint8_t* ptr = page_ptr(fceu11::g_bus.vpage()[i], static_cast<uint32_t>(i) << 10);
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
        for (uint32_t a : read_addrs(board_)) {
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
        const uint8_t* bases[3] = {prg0_base_, prg1_base_, prg4_base_};
        const size_t sizes[3] = {prg0_.size(), prg1_.size(), prg4_.size()};
        const char tags[3] = {'0', '1', '4'};
        for (int c = 0; c < 3; ++c) {
            if (bases[c] && ptr >= bases[c] && ptr < bases[c] + sizes[c]) {
                const size_t off = static_cast<size_t>(ptr - bases[c]);
                return std::string(1, tags[c]) + ":" + hex_u32(static_cast<uint32_t>(off >> 11));
            }
        }
        return "----";
    }

    std::string describe_chr(const uint8_t* ptr) const {
        if (!ptr || !chr_base_ || ptr < chr_base_ || ptr >= chr_base_ + chr_size_) {
            return "----";
        }
        const size_t off = static_cast<size_t>(ptr - chr_base_);
        return hex_u32(static_cast<uint32_t>(off >> 10));
    }

    template <typename Fn>
    static void label_one(Fn fn, std::vector<Fn>& seen, std::string& labels, size_t i) {
        if (!fn) {
            labels[i] = '-';
            return;
        }
        for (size_t k = 0; k < seen.size(); ++k) {
            if (seen[k] == fn) {
                labels[i] = static_cast<char>('A' + k);
                return;
            }
        }
        const size_t idx = seen.size();
        seen.push_back(fn);
        labels[i] = static_cast<char>('A' + (idx < 25 ? idx : 25));
    }

    void label_handlers(const uint32_t* addrs, size_t n, bool reads,
                        std::string& labels) const {
        if (reads) {
            std::vector<readfunc> seen;
            for (size_t i = 0; i < n; ++i) {
                label_one(GetReadHandler(static_cast<int32>(addrs[i])), seen, labels, i);
            }
        } else {
            std::vector<writefunc> seen;
            for (size_t i = 0; i < n; ++i) {
                label_one(GetWriteHandler(static_cast<int32>(addrs[i])), seen, labels, i);
            }
        }
    }

    uint32_t board_;
    std::string scene_;
    std::vector<uint8_t> prg0_;
    std::vector<uint8_t> prg1_;
    std::vector<uint8_t> prg4_;
    std::vector<uint8_t> chr_;
    size_t chr_size_ = 0;
    size_t chip1_size_ = 0;
    size_t chip4_size_ = 0;
    const uint8_t* prg0_base_ = nullptr;
    const uint8_t* prg1_base_ = nullptr;
    const uint8_t* prg4_base_ = nullptr;
    const uint8_t* chr_base_ = nullptr;
    CartInfo info_{};
    bool has_info_ = false;
};

}  // namespace mapper_f05_probe

#endif  // FCEUX11_MAPPER_F05_PROBE_H
