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
// mapper_b3b_anchor_probe.h -- P3 batch 3 worker B anchor probe.
//
// Stable keys: origH02 / origH03 / origH04 / origH05 (current generator
// families F07 / F08 / F26 / F27 are recorded only in the delivery doc).
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行派活-2026-12-30.md
//       docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md
//
// Every scenario drives ONE legacy board through its public Init symbol the
// way the loader does: setup bus -> Init -> Power -> fixed writes/reads ->
// HBlank hook calls (origH02 / origH04 are hblank families) -> Reset ->
// state restore -> savestate chunks.  Each scenario runs in its own fresh
// subprocess (the test binary re-executes itself with --scenario), so legacy
// file-scope statics can never leak across boards.  UNIF-only boards
// (SSS-NROM-256, EDU2000) are driven by calling their legacy Init symbol
// directly; no .unf fixture is created.
//
// One snapshot line records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KiB page index>
//       ("0:" chip 0 PRG, "w:" chip 0x10 WRAM; "----" when outside);
//   l=  the 3 low CPU 2 KiB pages $0800 / $1000 / $1800 (famicombox's
//       setprg2r windows) in the same token form;
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1KiB page index in the CHR
//       buffer ("----" when unmapped);
//   m=  the 4 nametable pages as 0/1/x plus PPUNTARAM and PPUCHRRAM;
//   cr= CHRram[0..1] flags (observable for mapper 15's SetupCartCHRMapping);
//   i=  the FCEU_IQEXT line level;
//   r=  bytes read through the installed read handlers at the board's stable
//       read list ("--" when the engine default handler is installed or the
//       page is unmapped before the board's first Sync);
//   rv= (only on explicit read steps) the byte returned by the read step;
//   k=  (only on the state steps) the board's savestate chunks in registration
//       order.  Small chunks (<= 32 bytes) are tag:size:fullhex; larger chunks
//       (WRAM) are tag:size:fnv1a64:first16hex:last16hex so the fixture stays
//       bounded while still pinning order, length and every byte by hash.
// The init step records power/reset/restore/cpu/hb/hb2/ppu flags plus the
// handler pointer equivalence classes over 59 probe addresses ('-' for null,
// distinct handlers get letters in first-appearance order).  power_hooks
// repeats the hook summary after Power() installed the board windows.

#ifndef FCEUX11_MAPPER_B3B_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_B3B_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore / RAMInitOption
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo, CartBR, setprg2
#include "ines.h"      // Mapper15_Init / Mapper112_Init / Mapper163_Init / Mapper164_Init
#include "unif.h"      // SSSNROM_Init / UNLEDU2000_Init / UNLFS304_Init / UNLSC127_Init
#include "state.h"     // FCEUSS_SaveMS / ResetExState
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT / X6502_IRQEnd
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_b3b_anchor_probe {

struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

struct Step {
    std::string label;
    std::string snapshot;
};

enum class BoardKind {
    SC127, SSSNROM,
    M15, EDU2000,
    M162, M163, M164,
    M112
};

struct ScenarioDef {
    const char* name;
    const char* family;   // "origH02" / "origH03" / "origH04" / "origH05"
    BoardKind   kind;
    int         submapper;
};

inline const std::vector<ScenarioDef>& scenarios() {
    static const std::vector<ScenarioDef> k = {
        // origH02 (current F07, hblank): 35 sc-127.cpp + UNIF SSS-NROM-256 famicombox.cpp
        {"h02_sc127",         "origH02", BoardKind::SC127,   0},
        {"h02_famicombox",    "origH02", BoardKind::SSSNROM, 0},
        // origH03 (current F08, none): 15.cpp + UNIF EDU2000 edu2000.cpp
        {"h03_m15",           "origH03", BoardKind::M15,     0},
        {"h03_edu2000",       "origH03", BoardKind::EDU2000, 0},
        // origH04 (current F26, hblank): 164.cpp (162 / 163 / 164)
        {"h04_m162",          "origH04", BoardKind::M162,    0},
        {"h04_m163",          "origH04", BoardKind::M163,    0},
        {"h04_m164",          "origH04", BoardKind::M164,    0},
        // origH05 (current F27, none): 112.cpp
        {"h05_m112",          "origH05", BoardKind::M112,    0},
    };
    return k;
}

inline uint32_t board_number(BoardKind kind) {
    switch (kind) {
    case BoardKind::SC127:  return 35;
    case BoardKind::M15:    return 15;
    case BoardKind::M162:   return 162;
    case BoardKind::M163:   return 163;
    case BoardKind::M164:   return 164;
    case BoardKind::M112:   return 112;
    default:                return 0;   // UNIF-only board
    }
}

inline const std::vector<ChunkSpec>& state_chunks(BoardKind kind) {
    static const std::vector<ChunkSpec> kSC127    = {
        {"WRAM", 8192}, {"REGS", 8}, {"CHRS", 8}, {"IRQc", 2}, {"IRQa", 2}};
    static const std::vector<ChunkSpec> kSSSNROM  = {
        {"WRAM", 16384}, {"REGS", 8}};
    static const std::vector<ChunkSpec> kM15     = {
        {"WRAM", 8192}, {"AREG", 2}, {"DREG", 1}};
    static const std::vector<ChunkSpec> kEDU2000 = {
        {"WRAM", 32768}, {"REG", 1}};
    static const std::vector<ChunkSpec> kM16x    = {
        {"WRAM", 8192}, {"STB", 1}, {"TRG", 1}, {"REGS", 8}};
    static const std::vector<ChunkSpec> kM112    = {
        {"WRAM", 8192}, {"CMD", 1}, {"MIRR", 1}, {"BANK", 1}, {"REGS", 8}};
    switch (kind) {
    case BoardKind::SC127:  return kSC127;
    case BoardKind::SSSNROM: return kSSSNROM;
    case BoardKind::M15:    return kM15;
    case BoardKind::EDU2000: return kEDU2000;
    case BoardKind::M162:
    case BoardKind::M163:
    case BoardKind::M164:   return kM16x;
    case BoardKind::M112:   return kM112;
    }
    return kSC127;
}

// Stable readback addresses: reading these never mutates board state.
inline const std::vector<uint32_t>& read_addrs(BoardKind kind) {
    static const std::vector<uint32_t> kSC127 = {0x5800, 0x6000, 0x8000, 0xFFFF};
    static const std::vector<uint32_t> kSSSNROM = {
        0x5002, 0x5003, 0x5007, 0x5011, 0x6000, 0x8000};
    static const std::vector<uint32_t> kM15 = {0x6000, 0x8000, 0xFFFF};
    static const std::vector<uint32_t> kEDU2000 = {0x6000, 0x8000, 0xFFFF};
    static const std::vector<uint32_t> kM16x = {0x6000, 0x8000, 0xFFFF};
    static const std::vector<uint32_t> kM163 = {
        0x5000, 0x5100, 0x5200, 0x5300, 0x5500, 0x5600,
        0x6000, 0x8000, 0xFFFF};
    static const std::vector<uint32_t> kM112 = {0x6000, 0x8000, 0xA000, 0xFFFF};
    switch (kind) {
    case BoardKind::SC127:   return kSC127;
    case BoardKind::SSSNROM: return kSSSNROM;
    case BoardKind::M15:     return kM15;
    case BoardKind::EDU2000: return kEDU2000;
    case BoardKind::M162:
    case BoardKind::M164:    return kM16x;
    case BoardKind::M163:    return kM163;
    case BoardKind::M112:    return kM112;
    }
    return kM15;
}

inline const uint32_t* hook_addrs(size_t& n) {
    static const uint32_t kAddrs[] = {
        0x0800, 0x1000, 0x1800, 0x1FFF,
        0x4011, 0x4020, 0x4024, 0x4025, 0x4FFF,
        0x5000, 0x5001, 0x5002, 0x5003, 0x5004, 0x5007,
        0x5100, 0x5101, 0x5200, 0x5300, 0x5500, 0x5600, 0x5800, 0x5FFF,
        0x6000, 0x6003, 0x6004, 0x7FFF,
        0x8000, 0x8001, 0x8002, 0x8003, 0x8004, 0x8800,
        0x9000, 0x9001, 0x9007, 0x9008, 0x9FFF,
        0xA000, 0xA001, 0xA008, 0xAFFF, 0xB000, 0xBFFF,
        0xC000, 0xC001, 0xC002, 0xC003, 0xC005, 0xCFFF,
        0xD000, 0xD001, 0xDFFF, 0xE000, 0xE001, 0xEFFF,
        0xF000, 0xFFFF
    };
    n = sizeof(kAddrs) / sizeof(kAddrs[0]);
    return kAddrs;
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

inline std::string hex_u64(uint64_t v) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(16, '0');
    for (int i = 15; i >= 0; --i) {
        out[i] = kDigits[v & 0x0F];
        v >>= 4;
    }
    return out;
}

inline uint64_t fnv1a64(const uint8_t* p, size_t n) {
    uint64_t h = 14695981039346656037ULL;
    for (size_t i = 0; i < n; ++i) {
        h ^= static_cast<uint64_t>(p[i]);
        h *= 1099511628211ULL;
    }
    return h;
}

inline bool in_range(const void* p, const void* base, size_t len) {
    if (!p || !base || len == 0) return false;
    const uintptr_t v = reinterpret_cast<uintptr_t>(p);
    const uintptr_t b = reinterpret_cast<uintptr_t>(base);
    return v >= b && v < b + len;
}

class Driver {
public:
    static constexpr size_t kPrgSize = 4 * 1024 * 1024;  // 2048 x 2 KiB pages
    static constexpr size_t kChrSize = 2 * 1024 * 1024;  // 2048 x 1 KiB pages

    Driver(BoardKind kind, int submapper)
        : kind_(kind), submapper_(submapper) {
        prg0_.resize(kPrgSize);
        for (size_t i = 0; i < prg0_.size(); ++i) {
            prg0_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x60);
        }
        chr_.resize(kChrSize);
        for (size_t i = 0; i < chr_.size(); ++i) {
            chr_[i] = static_cast<uint8_t>(((i >> 10) & 0xFF) ^ 0xA5);
        }
        prg0_base_ = prg0_.data();
        chr_base_  = chr_.data();
    }

    void setup_bus() {
        RAMInitOption = 0;
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        fceu11::cpu_instance().set_map_irq_hook(nullptr);
        fceu11::cpu_instance().native_layout().DB = 0;
        fceu11::cpu_instance().set_scanline(0);
        X6502_IRQEnd(FCEU_IQEXT);
        ResetExState(nullptr, nullptr);
        ResetCartMapping();
        SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32_t>(prg0_.size()), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(chr_.size()), 0);
    }

    void init_board() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_number(kind_);
        info.mirror = 0;
        info.submapper = submapper_;
        info.battery = 0;
        switch (kind_) {
        case BoardKind::SC127:   UNLSC127_Init(&info); break;
        case BoardKind::SSSNROM: SSSNROM_Init(&info); break;
        case BoardKind::M15:     Mapper15_Init(&info); break;
        case BoardKind::EDU2000: UNLEDU2000_Init(&info); break;
        case BoardKind::M162:    UNLFS304_Init(&info); break;
        case BoardKind::M163:    Mapper163_Init(&info); break;
        case BoardKind::M164:    Mapper164_Init(&info); break;
        case BoardKind::M112:    Mapper112_Init(&info); break;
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

    uint8_t read(uint32_t addr) const {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        if (!r) return 0xEE;
        if (r == CartBR && !fceu11::g_bus.page()[addr >> 11]) return 0xEE;
        return r(addr);
    }

    void set_scanline(int v) {
        fceu11::cpu_instance().set_scanline(v);
    }

    void set_db(uint8_t v) {
        fceu11::cpu_instance().native_layout().DB = v;
    }

    void hb() {
        if (GameHBIRQHook) GameHBIRQHook();
    }

    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    /// Force every mapping away from the board's current state so the
    /// restore hook has something visible to undo.
    void corrupt() {
        fceu11::g_bus.setprg32(0x8000, 0x20);
        fceu11::g_bus.setprg8(0x6000, 0x30);
        fceu11::g_bus.setprg8(0xC000, 0x31);
        fceu11::g_bus.setprg8(0xE000, 0x32);
        fceu11::g_bus.setchr8(0x10);
        fceu11::g_bus.setmirror(2);
        setprg2(0x0800, 0x15);
        setprg2(0x1000, 0x16);
        setprg2(0x1800, 0x17);
    }

    int irq_level() const {
        return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
    }

    std::string init_summary() const {
        std::string out = "pw=";
        out += has_power() ? '1' : '0';
        out += ";rs=";
        out += has_reset() ? '1' : '0';
        out += ";restore=";
        out += has_restore() ? '1' : '0';
        out += ";cpu=";
        out += fceu11::cpu_instance().map_irq_hook() ? '1' : '0';
        out += ";hb=";
        out += GameHBIRQHook ? '1' : '0';
        out += ";hb2=";
        out += GameHBIRQHook2 ? '1' : '0';
        out += ";ppu=";
        out += PPU_hook ? '1' : '0';
        out += ';';
        out += hook_summary();
        return out;
    }

    std::string hook_summary() const {
        size_t n = 0;
        const uint32_t* addrs = hook_addrs(n);
        std::string rlabels(n, '-');
        std::string wlabels(n, '-');
        label_handlers(addrs, n, true, rlabels);
        label_handlers(addrs, n, false, wlabels);
        return "r=" + rlabels + ";w=" + wlabels;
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
        for (const ChunkSpec& spec : state_chunks(kind_)) {
            bool found = false;
            const size_t taglen = std::strlen(spec.tag);
            for (size_t i = pos; i + 8 <= st.size(); ++i) {
                if (std::memcmp(&st[i], spec.tag, taglen) != 0) continue;
                const uint32_t size = static_cast<uint32_t>(st[i + 4]) |
                                      (static_cast<uint32_t>(st[i + 5]) << 8) |
                                      (static_cast<uint32_t>(st[i + 6]) << 16) |
                                      (static_cast<uint32_t>(st[i + 7]) << 24);
                if (size != spec.len) continue;
                if (i + 8 + size > st.size()) continue;
                const uint8_t* data = &st[i + 8];
                if (!out.empty()) out += ',';
                out += spec.tag;
                out += ':';
                out += std::to_string(size);
                out += ':';
                if (size <= 32) {
                    for (uint32_t j = 0; j < size; ++j) out += hex_byte(data[j]);
                } else {
                    out += hex_u64(fnv1a64(data, size));
                    out += ':';
                    for (int j = 0; j < 16; ++j) out += hex_byte(data[j]);
                    out += ':';
                    for (int j = 0; j < 16; ++j) out += hex_byte(data[size - 16 + j]);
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
        out.reserve(with_chunks ? 640 : 400);
        out += "p=";
        for (int i = 12; i < 32; ++i) {
            if (i != 12) out += ',';
            out += describe_prg(page_ptr(fceu11::g_bus.page()[i],
                                         static_cast<uint32_t>(i) << 11));
        }
        out += ";l=";
        for (int i = 1; i <= 3; ++i) {
            if (i != 1) out += ',';
            out += describe_prg(page_ptr(fceu11::g_bus.page()[i],
                                         static_cast<uint32_t>(i) << 11));
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {
            if (i != 0) out += ',';
            out += describe_chr(page_ptr(fceu11::g_bus.vpage()[i],
                                         static_cast<uint32_t>(i) << 10));
        }
        out += ";m=";
        for (int i = 0; i < 4; ++i) {
            const uint8_t* vp = ::vnapage[i];
            if (vp == ::NTARAM) out += '0';
            else if (vp == ::NTARAM + 0x400) out += '1';
            else out += 'x';
        }
        out += hex_byte(::PPUNTARAM);
        out += hex_byte(::PPUCHRRAM);
        out += ";cr=";
        out += hex_byte(fceu11::g_bus.chr_ram()[0]);
        out += hex_byte(fceu11::g_bus.chr_ram()[1]);
        out += ";i=";
        out += irq_level() ? '1' : '0';
        out += ";r=";
        const std::vector<uint32_t>& reads = read_addrs(kind_);
        for (size_t i = 0; i < reads.size(); ++i) {
            if (i != 0) out += ',';
            const uint32_t a = reads[i];
            readfunc fn = GetReadHandler(static_cast<int32>(a));
            if (!fn || fn == GetReadHandler(0)) {
                out += "--";
            } else if (fn == CartBR && !fceu11::g_bus.page()[a >> 11]) {
                out += "--";
            } else {
                out += hex_byte(fn(a));
            }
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
        if (prg0_base_ && in_range(ptr, prg0_base_, prg0_.size())) {
            return "0:" + hex_u32(static_cast<uint32_t>(ptr - prg0_base_) >> 11);
        }
        const uint8_t* p10 = fceu11::g_bus.prg_ptr()[0x10];
        const uint32_t s10 = fceu11::g_bus.prg_size()[0x10];
        if (in_range(ptr, p10, s10)) {
            return "w:" + hex_u32(static_cast<uint32_t>(ptr - p10) >> 11);
        }
        return "----";
    }

    std::string describe_chr(const uint8_t* ptr) const {
        if (!ptr || !chr_base_ || !in_range(ptr, chr_base_, chr_.size())) {
            return "----";
        }
        return hex_u32(static_cast<uint32_t>(ptr - chr_base_) >> 10);
    }

    template <typename Fn>
    static void label_one(Fn fn, std::vector<Fn>& seen, std::string& labels, size_t i) {
        if (!fn) {
            labels[i] = '-';
            return;
        }
        for (size_t k = 0; k < seen.size(); ++k) {
            if (seen[k] == fn) {
                labels[i] = static_cast<char>('A' + (k < 25 ? k : 25));
                return;
            }
        }
        const size_t idx = seen.size();
        seen.push_back(fn);
        labels[i] = static_cast<char>('A' + (idx < 25 ? idx : 25));
    }

    void label_handlers(const uint32_t* addrs, size_t n, bool reads, std::string& labels) const {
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

    BoardKind kind_ = BoardKind::SC127;
    int submapper_ = 0;
    std::vector<uint8_t> prg0_;
    std::vector<uint8_t> chr_;
    const uint8_t* prg0_base_ = nullptr;
    const uint8_t* chr_base_ = nullptr;
    CartInfo info_{};
    bool has_info_ = false;
};

inline std::vector<Step> drive(const ScenarioDef& sc) {
    std::vector<Step> steps;
    Driver d(sc.kind, sc.submapper);
    d.setup_bus();
    d.init_board();

    steps.push_back({"init", d.init_summary()});
    d.power();
    steps.push_back({"power_hooks", d.hook_summary()});

    auto snap = [&](const std::string& label, bool chunks = false) {
        steps.push_back({label, d.snapshot(chunks)});
    };
    auto w = [&](uint32_t a, uint8_t v) { d.write(a, v); };
    auto rd = [&](const std::string& label, uint32_t a) {
        const uint8_t v = d.read(a);
        steps.push_back({label, d.snapshot() + ";rv=" + hex_byte(v)});
    };
    auto restore = [&](const std::string& prefix) {
        d.corrupt();
        snap(prefix + "_corrupt");
        d.state_restore();
        snap(prefix + "_after");
    };

    snap("power");
    snap("state_power", true);

    switch (sc.kind) {
    // ---- origH02 (current F07, hblank) ------------------------------------
    case BoardKind::SC127:
        w(0x8000, 0x11); snap("w8000_reg0");
        w(0x8001, 0x22); snap("w8001_reg1");
        w(0x8002, 0x33); snap("w8002_reg2");
        w(0xD001, 0x01); snap("wd001_mirror0");
        w(0xD001, 0x00); snap("wd001_mirror1");
        w(0x9000, 0x05); w(0x9001, 0x06); w(0x9002, 0x07); w(0x9003, 0x08);
        w(0x9004, 0x09); w(0x9005, 0x0A); w(0x9006, 0x0B); w(0x9007, 0x0C);
        snap("chr_all");
        w(0x9008, 0x77); snap("w9008_noop");
        w(0x8003, 0x99); snap("w8003_noop");
        w(0xFFFF, 0x55); snap("wffff_noop");
        w(0x7FFF, 0x66); snap("w7fff_wram");
        rd("rd7fff_wram", 0x7FFF);
        rd("rd6000_wram", 0x6000);
        rd("rd5800_prot", 0x5800);
        rd("rd8000_prg", 0x8000);
        rd("rdffff_prg", 0xFFFF);
        d.hb(); snap("hb_inert");
        w(0xC005, 0x03); snap("count3");
        w(0xC003, 0x01); snap("armed3");
        d.hb(); snap("hb1");
        d.hb(); snap("hb2");
        d.hb(); snap("hb3_irq");
        d.hb(); snap("hb4_inert");
        w(0xC002, 0x00); snap("irq_clear");
        w(0xC005, 0x00); w(0xC003, 0x01); snap("arm_count0");
        d.hb(); snap("hb_count0_irq");
        w(0xC002, 0x00); snap("irq_clear2");
        w(0xC005, 0x02); w(0xC003, 0x01);
        d.hb(); snap("hb_count2_to1");
        w(0xC002, 0x00); snap("disarm_before_fire");
        d.hb(); snap("hb_after_disarm");
        w(0xC005, 0x01); w(0xC003, 0x01);
        d.hb(); snap("hb_count1_irq");
        w(0xC002, 0x00); snap("irq_clear3");
        w(0x8000, 0x2A); w(0x8001, 0x1B); w(0x8002, 0x3C); w(0xD001, 0x01);
        w(0x9000, 0x21); w(0x9007, 0x28);
        w(0xC005, 0xAB); w(0xC003, 0x01);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        d.reset(); snap("after_reset");
        snap("state_reset", true);
        break;

    case BoardKind::SSSNROM:
        w(0x0800, 0x11); w(0x1000, 0x22); w(0x1800, 0x33); w(0x0801, 0x44);
        snap("w_low_pages");
        w(0x6000, 0x55); w(0x7FFF, 0x66);
        snap("w_wram_pages");
        w(0x8000, 0x99); snap("w8000_noop");
        rd("rd5000_clear_regs0", 0x5000);
        rd("rd5002_dip", 0x5002);
        rd("rd5003_attract", 0x5003);
        rd("rd5007_selftest", 0x5007);
        rd("rd5001_zero", 0x5001);
        rd("rd0800_wram", 0x0800);
        rd("rd1000_wram", 0x1000);
        rd("rd1800_wram", 0x1800);
        rd("rd6000_wram", 0x6000);
        rd("rd7fff_wram", 0x7FFF);
        rd("rd8000_prg", 0x8000);
        rd("rdc000_prg", 0xC000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        d.reset(); snap("after_reset");
        snap("state_reset", true);
        break;

    // ---- origH03 (current F08, none) --------------------------------------
    case BoardKind::M15:
        w(0x8000, 0x15); snap("w8000_mode0");
        w(0x8001, 0x2A); snap("w8001_mode1");
        w(0x8002, 0x2A); snap("w8002_mode2");
        w(0x8002, 0xAA); snap("w8002_mode2_hi");
        w(0x8003, 0x2A); snap("w8003_mode3_ram0");
        w(0x8FFF, 0x7B); snap("w8fff_mode3");
        w(0x8000, 0x40); snap("w8000_mode0_mirror0");
        w(0xFFFF, 0xBF); snap("wffff_mode3");
        w(0x8000, 0x2A); snap("w8000_mode0_ram1");
        w(0x6000, 0x5A); snap("w6000_wram");
        rd("rd6000_wram", 0x6000);
        rd("rd8000_prg", 0x8000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        d.reset(); snap("after_reset");
        snap("state_reset", true);
        break;

    case BoardKind::EDU2000:
        w(0x8000, 0x05); snap("w8000_reg05");
        w(0xFFFF, 0xC5); snap("wffff_regc5_wram3");
        w(0xA000, 0x3F); snap("wa000_reg3f");
        w(0x8001, 0x54); snap("w8001_reg54_wram1");
        w(0x6000, 0x77); snap("w6000_wram_bank1");
        w(0x7FFF, 0x88); snap("w7fff_wram_bank1");
        rd("rd6000_bank1", 0x6000);
        rd("rd7fff_bank1", 0x7FFF);
        w(0x8000, 0x14); snap("w8000_reg14_bank0");
        rd("rd6000_bank0", 0x6000);
        w(0x6000, 0xAA); snap("w6000_wram_bank0");
        w(0x8000, 0x54); snap("w8000_reg54_bank1_again");
        rd("rd6000_bank1_again", 0x6000);
        w(0x8000, 0x14);
        rd("rd6000_bank0_aa", 0x6000);
        rd("rd8000_prg", 0x8000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    // ---- origH04 (current F26, hblank) ------------------------------------
    case BoardKind::M162:
        snap("initial_case7");
        w(0x5000, 0x0F); snap("w5000_reg0_0f");
        w(0x5200, 0x0A); snap("w5200_reg2_0a_case7");
        w(0x5300, 0x00); snap("w5300_reg3_0_case0");
        w(0x5300, 0x02); snap("w5300_reg3_2_case2");
        w(0x5100, 0x02); snap("w5100_reg1_02_case2");
        w(0x5300, 0x01); snap("w5300_reg3_1_case1");
        w(0x5300, 0x03); snap("w5300_reg3_3_case3");
        w(0x5300, 0x04); snap("w5300_reg3_4_case4");
        w(0x5300, 0x06); snap("w5300_reg3_6_case6");
        w(0x5300, 0x05); snap("w5300_reg3_5_case5");
        w(0x5300, 0x07); snap("w5300_reg3_7_case7");
        w(0x5300, 0x08); snap("w5300_reg3_8_mask7");
        w(0x5400, 0x05); snap("w5400_alias_reg0_05");
        w(0x5F00, 0x09); snap("w5f00_alias_reg3_09");
        w(0x5FFF, 0x0B); snap("w5fff_alias_reg3_0b");
        w(0x4FFF, 0xEE); snap("w4fff_outside");
        w(0x6000, 0xCC); snap("w6000_wram");
        rd("rd6000_wram", 0x6000);
        rd("rd8000_prg", 0x8000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M163:
        w(0x5101, 0x00); snap("w5101_fall_trigger1");
        w(0x5101, 0x00); snap("w5101_hold0");
        w(0x5101, 0x01); snap("w5101_rise");
        w(0x5101, 0x00); snap("w5101_fall_trigger0");
        w(0x5200, 0x01); snap("w5200_reg0_01");
        w(0x5000, 0x02); snap("w5000_reg1_02_scan0");
        w(0x5300, 0x04); snap("w5300_reg2_04");
        w(0x5100, 0x08); snap("w5100_reg3_08");
        w(0x5100, 0x06); snap("w5100_v6_special");
        w(0x5100, 0x08); snap("w5100_reg3_08_again");
        rd("rd5100", 0x5100);
        rd("rd5500_trigger0", 0x5500);
        rd("rd5000_default4", 0x5000);
        rd("rd5200_default4", 0x5200);
        rd("rd5300_default4", 0x5300);
        rd("rd5600_default4", 0x5600);
        rd("rd6000_wram", 0x6000);
        rd("rd8000_prg", 0x8000);
        w(0x5101, 0x01); w(0x5101, 0x00); snap("trigger1");
        rd("rd5500_trigger1", 0x5500);
        w(0x5000, 0x80); snap("w5000_reg1_80");
        d.set_scanline(127); d.hb(); snap("hb_scan127_chr4");
        d.set_scanline(239); d.hb(); snap("hb_scan239_chr0");
        d.set_scanline(127); d.hb(); snap("hb_scan127_again_chr4");
        d.set_scanline(100); w(0x5000, 0x82); snap("w5000_reg1_82_scan100_keep");
        w(0x5000, 0x02); snap("w5000_reg1_02_scan100_reset0");
        w(0x5000, 0x82); d.set_scanline(127); d.hb(); snap("chr4_again");
        d.set_scanline(128); w(0x5000, 0x02); snap("w5000_reg1_02_scan128_keep");
        d.set_scanline(127); d.hb(); snap("hb_inert_reg1_02");
        w(0x5000, 0x80); snap("w5000_reg1_80_chr4");
        d.set_scanline(0); d.hb(); snap("hb_scan0_inert");
        d.set_scanline(126); d.hb(); snap("hb_scan126_inert");
        d.set_scanline(128); d.hb(); snap("hb_scan128_inert");
        d.set_scanline(238); d.hb(); snap("hb_scan238_inert");
        d.set_scanline(240); d.hb(); snap("hb_scan240_inert");
        d.set_scanline(239); d.hb(); snap("hb_scan239_chr0_b");
        d.set_scanline(127); d.hb(); snap("hb_scan127_chr4_b");
        w(0x6000, 0x5A); snap("w6000_wram");
        rd("rd6000_wram2", 0x6000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M164:
        w(0x5100, 0x02); snap("w5100_reg0_02");
        w(0x5000, 0x03); snap("w5000_reg1_03");
        w(0x5200, 0x05); snap("w5200_reg3_05");
        w(0x5300, 0xAA); snap("w5300_reg2_aa_no_sync");
        w(0x5101, 0x04); snap("w5101_reg0_04");
        w(0x5500, 0x06); snap("w5500_alias_reg0_06");
        w(0x5400, 0x07); snap("w5400_alias_reg1_07");
        w(0x5800, 0x08); snap("w5800_alias_reg1_08");
        w(0x5C00, 0x09); snap("w5c00_alias_reg1_09");
        w(0x5301, 0x55); snap("w5301_alias_reg2_55");
        w(0x4FFF, 0xEE); snap("w4fff_outside");
        w(0x5000, 0x0F); snap("w5000_reg1_0f");
        w(0x5100, 0xFF); snap("w5100_reg0_ff");
        w(0x6000, 0x42); snap("w6000_wram");
        rd("rd6000_wram", 0x6000);
        rd("rd8000_prg", 0x8000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    // ---- origH05 (current F27, none) --------------------------------------
    case BoardKind::M112:
        w(0x8000, 0x00); snap("w8000_cmd0");
        w(0xA000, 0x11); snap("wa000_reg0_11_sync");
        w(0x8000, 0x01); snap("w8000_cmd1");
        w(0xA000, 0x22); snap("wa000_reg1_22");
        w(0x8000, 0x02); w(0xA000, 0x07); snap("chr_reg2_07");
        w(0x8000, 0x03); w(0xA000, 0x0D); snap("chr_reg3_0d");
        w(0x8000, 0x04); w(0xA000, 0x15); snap("chr_reg4_15");
        w(0x8000, 0x05); w(0xA000, 0x26); snap("chr_reg5_26");
        w(0x8000, 0x06); w(0xA000, 0x37); snap("chr_reg6_37");
        w(0x8000, 0x07); w(0xA000, 0x48); snap("chr_reg7_48");
        w(0x8000, 0x08); snap("w8000_cmd_mask8");
        w(0x8000, 0x0F); w(0xA000, 0x50); snap("chr_reg7_50_cmd7");
        w(0xC000, 0xFF); snap("wc000_bank_ff");
        snap("state_bank_ff", true);
        w(0xC000, 0x00); snap("wc000_bank_00");
        w(0xC000, 0x50); snap("wc000_bank_50");
        w(0xE000, 0x01); snap("we000_mirror1");
        w(0xE000, 0x00); snap("we000_mirror0");
        w(0xE000, 0xFF); snap("we000_mirror_ff_mask");
        w(0x8001, 0x99); snap("w8001_noop");
        w(0xA001, 0x99); snap("wa001_noop");
        w(0xC001, 0x99); snap("wc001_noop");
        w(0xE001, 0x99); snap("we001_noop");
        w(0x4020, 0x99); snap("w4020_noop");
        w(0x5FFF, 0x99); snap("w5fff_noop");
        w(0x6000, 0x5C); snap("w6000_wram");
        w(0x7FFF, 0x6D); snap("w7fff_wram");
        rd("rd6000_wram", 0x6000);
        rd("rd7fff_wram", 0x7FFF);
        rd("rd8000_prg", 0x8000);
        rd("rdffff_prg", 0xFFFF);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }
    return steps;
}

}  // namespace mapper_b3b_anchor_probe

#endif  // FCEUX11_MAPPER_B3B_ANCHOR_PROBE_H