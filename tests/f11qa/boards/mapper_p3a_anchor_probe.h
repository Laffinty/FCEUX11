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
// mapper_p3a_anchor_probe.h -- P3 batch 2 worker A anchor probe.
//
// Stable keys: origF02 (current F01), origF06 (current F06), origF07 (current F07).
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md
//       docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批执行基线-2026-12-29.md
//
// Every scenario drives ONE legacy board through its public Init symbol the
// way the loader does: setup bus -> Init -> Power -> fixed writes/reads ->
// Reset -> state restore -> savestate chunks.  Each scenario runs in its own
// fresh subprocess (the test binary re-executes itself with --scenario), so
// legacy file-scope statics can never leak across boards.  UNIF-only boards
// are driven by calling their legacy Init symbol directly (no .unf fixture).
//
// One snapshot line records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KiB page index> ("----"
//       when the page points outside the probe buffers; the chip is 0/1);
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1KiB page index in the CHR
//       buffer ("----" when unmapped);
//   m=  the 4 nametable pages as 0/1/x plus PPUNTARAM;
//   cr= CHRram[0..1] flags (observable for 354's SetupCartCHRMapping ram arg);
//   i=  the FCEU_IQEXT line level (none of these boards drives IRQ);
//   r=  bytes read through the installed read handlers at the board's stable
//       read list ("--" when the default handler is installed);
//   rv= (only on explicit read steps) the byte returned by the read step;
//   k=  (only on the state steps) the board's savestate chunks in registration
//       order as tag:hexpayload -- pins chunk order, lengths and saved bytes.
// The init step records power/reset/restore flags plus the handler pointer
// equivalence classes over 34 probe addresses ('-' for null, distinct handlers
// get letters in first-appearance order).  This pins the exact handler windows
// installed by Init/Power without depending on absolute addresses.

#ifndef FCEUX11_MAPPER_P3A_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_P3A_ANCHOR_PROBE_H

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
#include "unif.h"      // UNL* / AC08 / BMC12IN1 / BMC64in1nr Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_p3a_anchor_probe {

struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

struct Step {
    std::string label;
    std::string snapshot;
};

enum class BoardKind {
    M151, M166, M167, M206, M226, M233, M230, M244, M354,
    BMC12IN1,
    M175, M193, N625092, M232, M234, AC08, BMC64IN1NR, KS7010,
    KS7013B
};

struct ScenarioDef {
    const char* name;
    const char* family;   // "origF02" / "origF06" / "origF07"
    BoardKind   kind;
    int         submapper;
};

inline const std::vector<ScenarioDef>& scenarios() {
    static const std::vector<ScenarioDef> k = {
        // origF02 (current F01)
        {"151",              "origF02", BoardKind::M151,       0},
        {"166",              "origF02", BoardKind::M166,       0},
        {"167",              "origF02", BoardKind::M167,       0},
        {"206",              "origF02", BoardKind::M206,       0},
        {"226",              "origF02", BoardKind::M226,       0},
        {"233",              "origF02", BoardKind::M233,       0},
        {"230",              "origF02", BoardKind::M230,       0},
        {"244",              "origF02", BoardKind::M244,       0},
        {"354s0",            "origF02", BoardKind::M354,       0},
        {"354s1",            "origF02", BoardKind::M354,       1},
        {"42in1ResetSwitch", "origF02", BoardKind::M226,       0},
        {"12in1",            "origF02", BoardKind::BMC12IN1,   0},
        // origF06 (current F06)
        {"175",              "origF06", BoardKind::M175,       0},
        {"193",              "origF06", BoardKind::M193,       0},
        {"221",              "origF06", BoardKind::N625092,    0},
        {"232",              "origF06", BoardKind::M232,       0},
        {"234",              "origF06", BoardKind::M234,       0},
        {"N625092",          "origF06", BoardKind::N625092,    0},
        {"AC08",             "origF06", BoardKind::AC08,       0},
        {"64in1NoRepeat",    "origF06", BoardKind::BMC64IN1NR, 0},
        {"KS7010",           "origF06", BoardKind::KS7010,     0},
        // origF07 (current F07)
        {"KS7013B",          "origF07", BoardKind::KS7013B,    0},
    };
    return k;
}

inline uint32_t board_number(BoardKind kind) {
    switch (kind) {
    case BoardKind::M151:       return 151;
    case BoardKind::M166:       return 166;
    case BoardKind::M167:       return 167;
    case BoardKind::M206:       return 206;
    case BoardKind::M226:       return 226;
    case BoardKind::M233:       return 233;
    case BoardKind::M230:       return 230;
    case BoardKind::M244:       return 244;
    case BoardKind::M354:       return 354;
    case BoardKind::M175:       return 175;
    case BoardKind::M193:       return 193;
    case BoardKind::N625092:    return 221;
    case BoardKind::M232:       return 232;
    case BoardKind::M234:       return 234;
    default:                    return 0;   // UNIF-only board
    }
}

inline const std::vector<ChunkSpec>& state_chunks(BoardKind kind) {
    static const std::vector<ChunkSpec> kM151    = {{"REGS", 8}};
    static const std::vector<ChunkSpec> kM166    = {{"DREG", 4}};
    static const std::vector<ChunkSpec> kM206    = {{"CMD", 1}, {"DREG", 8}};
    static const std::vector<ChunkSpec> kM226    = {{"RST", 1}, {"LATC", 2}};
    static const std::vector<ChunkSpec> kM230    = {{"RST", 1}, {"LATC", 1}};
    static const std::vector<ChunkSpec> kM244    = {{"PREG", 1}, {"CREG", 1}};
    static const std::vector<ChunkSpec> kM354    = {{"ADDR", 2}, {"DATA", 1}};
    static const std::vector<ChunkSpec> kBMC12   = {{"REGS", 2}, {"CTRL", 1}};
    static const std::vector<ChunkSpec> kM175    = {{"REG", 1}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kM193    = {{"CMD", 1}, {"MIRR", 1}, {"BANK", 1}, {"REGS", 8}};
    static const std::vector<ChunkSpec> kN625092 = {{"CMD", 2}, {"BANK", 2}};
    static const std::vector<ChunkSpec> kM232    = {{"BANK", 1}, {"PREG", 1}};
    static const std::vector<ChunkSpec> kM234    = {{"BANK", 1}, {"PREG", 1}};
    static const std::vector<ChunkSpec> kAC08    = {{"REG", 1}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kBMC64   = {{"REGS", 4}};
    static const std::vector<ChunkSpec> kKS7010  = {{"PREG", 4}, {"CREG", 1}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kKS7013B = {{"REGS", 1}, {"MIRR", 1}};
    switch (kind) {
    case BoardKind::M151:       return kM151;
    case BoardKind::M166:
    case BoardKind::M167:       return kM166;
    case BoardKind::M206:       return kM206;
    case BoardKind::M226:
    case BoardKind::M233:       return kM226;
    case BoardKind::M230:       return kM230;
    case BoardKind::M244:       return kM244;
    case BoardKind::M354:       return kM354;
    case BoardKind::BMC12IN1:   return kBMC12;
    case BoardKind::M175:       return kM175;
    case BoardKind::M193:       return kM193;
    case BoardKind::N625092:    return kN625092;
    case BoardKind::M232:       return kM232;
    case BoardKind::M234:       return kM234;
    case BoardKind::AC08:       return kAC08;
    case BoardKind::BMC64IN1NR: return kBMC64;
    case BoardKind::KS7010:     return kKS7010;
    case BoardKind::KS7013B:    return kKS7013B;
    }
    return kM151;
}

// Stable readback addresses: reading these never mutates board state.
inline const std::vector<uint32_t>& read_addrs(BoardKind kind) {
    static const std::vector<uint32_t> k2 = {0x8000, 0xFFFF};
    static const std::vector<uint32_t> k3 = {0x6000, 0x8000, 0xFFFF};
    switch (kind) {
    case BoardKind::M354:
    case BoardKind::AC08:
    case BoardKind::KS7010:
        return k3;
    default:
        return k2;
    }
}

inline const uint32_t* hook_addrs(size_t& n) {
    static const uint32_t kAddrs[] = {
        0x401F, 0x4020, 0x4024, 0x4025, 0x4026, 0x4FFF,
        0x5000, 0x5003, 0x5004, 0x5FFF,
        0x6000, 0x6003, 0x6004, 0x7FFF,
        0x8000, 0x8001, 0x80F8, 0x9FFE, 0x9FFF,
        0xA000, 0xA001, 0xBFFF,
        0xC000, 0xE000, 0xEFFF, 0xF000,
        0xFF80, 0xFF9F, 0xFFA0, 0xFFE8, 0xFFF7, 0xFFF8, 0xFFFC, 0xFFFF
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

class Driver {
public:
    static constexpr size_t kPrgSize = 4 * 1024 * 1024;  // 512 x 8 KiB banks
    static constexpr size_t kChrSize = 2 * 1024 * 1024;  // 2048 x 1 KiB pages

    Driver(BoardKind kind, int submapper)
        : kind_(kind), submapper_(submapper) {
        prg0_.resize(kPrgSize);
        for (size_t i = 0; i < prg0_.size(); ++i) {
            prg0_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x60);
        }
        if (kind_ == BoardKind::AC08) {
            // AC08's Sync calls setprg32r(1, 0x8000, 0): the loader provides
            // a second PRG chip, so the probe maps chip 1 as well.
            prg1_.resize(kPrgSize);
            for (size_t i = 0; i < prg1_.size(); ++i) {
                prg1_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x55);
            }
        }
        chr_.resize(kChrSize);
        for (size_t i = 0; i < chr_.size(); ++i) {
            chr_[i] = static_cast<uint8_t>(((i >> 10) & 0xFF) ^ 0xA5);
        }
        prg0_base_ = prg0_.data();
        prg1_base_ = prg1_.empty() ? nullptr : prg1_.data();
        chr_base_  = chr_.data();
    }

    void setup_bus() {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32_t>(prg0_.size()), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(chr_.size()), 0);
        if (!prg1_.empty()) {
            SetupCartPRGMapping(1, prg1_.data(), static_cast<uint32_t>(prg1_.size()), 0);
        }
    }

    void init_board() {
        // Clear the engine globals before Init so a stale hook never leaks in.
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;

        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_number(kind_);
        info.mirror = 0;
        info.submapper = submapper_;
        info.battery = 0;
        switch (kind_) {
        case BoardKind::M151:       Mapper151_Init(&info); break;
        case BoardKind::M166:       Mapper166_Init(&info); break;
        case BoardKind::M167:       Mapper167_Init(&info); break;
        case BoardKind::M206:       Mapper206_Init(&info); break;
        case BoardKind::M226:       Mapper226_Init(&info); break;
        case BoardKind::M233:       Mapper233_Init(&info); break;
        case BoardKind::M230:       Mapper230_Init(&info); break;
        case BoardKind::M244:       Mapper244_Init(&info); break;
        case BoardKind::M354:       Mapper354_Init(&info); break;
        case BoardKind::BMC12IN1:   BMC12IN1_Init(&info); break;
        case BoardKind::M175:       Mapper175_Init(&info); break;
        case BoardKind::M193:       Mapper193_Init(&info); break;
        case BoardKind::N625092:    UNLN625092_Init(&info); break;
        case BoardKind::M232:       Mapper232_Init(&info); break;
        case BoardKind::M234:       Mapper234_Init(&info); break;
        case BoardKind::AC08:       AC08_Init(&info); break;
        case BoardKind::BMC64IN1NR: BMC64in1nr_Init(&info); break;
        case BoardKind::KS7010:     UNLKS7010_Init(&info); break;
        case BoardKind::KS7013B:    UNLKS7013B_Init(&info); break;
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
        return r ? r(addr) : 0xEE;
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

    std::string init_summary() const {
        std::string out = "pw=";
        out += has_power() ? '1' : '0';
        out += ";rs=";
        out += has_reset() ? '1' : '0';
        out += ";restore=";
        out += has_restore() ? '1' : '0';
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
            if (i != 12) out += ',';
            const uint8_t* ptr = page_ptr(fceu11::g_bus.page()[i],
                                          static_cast<uint32_t>(i) << 11);
            out += describe_prg(ptr);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {
            if (i != 0) out += ',';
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
            if (fn == GetReadHandler(0)) {
                out += "--";
            } else {
                out += hex_byte(fn ? fn(a) : 0xEE);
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
        const uint8_t* bases[2] = {prg0_base_, prg1_base_};
        const size_t sizes[2] = {prg0_.size(), prg1_.size()};
        const char tags[2] = {'0', '1'};
        for (int c = 0; c < 2; ++c) {
            if (bases[c] && sizes[c] && ptr >= bases[c] && ptr < bases[c] + sizes[c]) {
                const size_t off = static_cast<size_t>(ptr - bases[c]);
                return std::string(1, tags[c]) + ":" + hex_u32(static_cast<uint32_t>(off >> 11));
            }
        }
        return "----";
    }

    std::string describe_chr(const uint8_t* ptr) const {
        if (!ptr || !chr_base_ || ptr < chr_base_ || ptr >= chr_base_ + chr_.size()) {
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

    BoardKind kind_ = BoardKind::M151;
    int submapper_ = 0;
    std::vector<uint8_t> prg0_;
    std::vector<uint8_t> prg1_;
    std::vector<uint8_t> chr_;
    const uint8_t* prg0_base_ = nullptr;
    const uint8_t* prg1_base_ = nullptr;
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
    case BoardKind::M151:
        w(0x8000, 0x03); snap("w8000_reg0");
        w(0x9FFF, 0x05); snap("w9fff_reg1");
        w(0xA000, 0x07); snap("wa000_reg2");
        w(0xB000, 0x09); snap("wb000_reg3");
        w(0xC000, 0x0B); snap("wc000_reg4");
        w(0xD000, 0x0D); snap("wd000_reg5");
        w(0xE000, 0x11); snap("we000_reg6");
        w(0xF000, 0x13); snap("wf000_reg7");
        w(0x8FFF, 0x22); snap("w8fff_alias_reg0");
        w(0xFFFF, 0x33); snap("wffff_alias_reg7");
        w(0x7FFF, 0x44); snap("w7fff_outside");
        w(0x8000, 0xFF); snap("w8000_ff");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M166:
    case BoardKind::M167:
        w(0x8000, 0x17); snap("w8000_r0");
        w(0xA000, 0x08); snap("wa000_branch8");
        w(0xC000, 0x03); snap("wc000_r2");
        w(0xE000, 0x0A); snap("we000_r3");
        w(0xA000, 0x04); snap("wa000_branch4");
        w(0xA000, 0x00); snap("wa000_else");
        w(0xA000, 0x14); snap("wa000_base_toggle");
        w(0x9FFF, 0x1E); snap("w9fff_alias_r0");
        w(0xFFFF, 0x00); snap("wffff_alias_r3");
        w(0xC000, 0xFF); snap("wc000_r2_ff");
        w(0xA000, 0x08); snap("wa000_branch8_mask");
        w(0x7FFF, 0x11); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M206:
        w(0x8000, 0x00); snap("cmd0");
        w(0x8001, 0x3F); snap("cmd0_val");
        w(0x8003, 0x14); snap("cmd0_alias_8003");
        w(0x8000, 0x01); w(0x8001, 0x2B); snap("cmd1_val");
        w(0x8000, 0x02); w(0x8001, 0x1F); snap("cmd2_val");
        w(0x8000, 0x03); w(0x8001, 0x35); snap("cmd3_val");
        w(0x8000, 0x04); w(0x8001, 0x1A); snap("cmd4_val");
        w(0x8000, 0x05); w(0x8001, 0x2C); snap("cmd5_val");
        w(0x8000, 0x06); w(0x8001, 0xFF); snap("cmd6_val");
        w(0x8000, 0x07); w(0x8001, 0x12); snap("cmd7_val");
        w(0x8000, 0x0F); snap("cmd_mask0f");
        w(0x8000, 0xFF); snap("cmd_maskff");
        w(0x8001, 0x03); snap("cmd7_val3");
        w(0x8000, 0x04); w(0x9FFF, 0x11); snap("cmd4_alias_9fff");
        w(0x9FFE, 0x06); snap("cmd6_alias_9ffe");
        w(0x7FFF, 0xAA); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M226:
    case BoardKind::M233:
        w(0x8000, 0x00); snap("w8000_00");
        w(0x8001, 0x01); snap("w8001_01");
        w(0x8000, 0x1F); snap("w8000_1f");
        w(0x8000, 0x6F); snap("w8000_6f_prg16");
        w(0x8000, 0x8F); snap("w8000_8f_prg32");
        w(0x8000, 0xAF); snap("w8000_af_prg16");
        w(0x8000, 0xCF); snap("w8000_cf_mirror");
        w(0x8001, 0x00); snap("w8001_00");
        w(0x8001, 0xFE); snap("w8001_fe");
        w(0x8001, 0xFF); snap("w8001_ff");
        w(0x7FFF, 0x11); snap("w7fff_outside");
        w(0xFFFF, 0x30); snap("wffff_30");
        if (sc.kind == BoardKind::M233) {
            w(0x8000, 0x0F); w(0x8001, 0x01); snap("pre_reset_toggle");
            d.reset(); snap("reset1");
            d.reset(); snap("reset2");
            w(0x8000, 0x2F); d.reset(); snap("reset3_prg16");
            w(0x8000, 0x6F); w(0x8001, 0x01); d.reset(); snap("reset4");
            d.reset(); snap("reset5");
            snap("state_reset_state", true);
            restore("restore");
            snap("state_after", true);
        } else {
            snap("state_writes", true);
            restore("restore");
            snap("state_after", true);
        }
        break;

    case BoardKind::M230:
        w(0x8000, 0x00); snap("w8000_00");
        w(0x8000, 0x27); snap("w8000_27_prg16");
        w(0x8000, 0x45); snap("w8000_45_mirror");
        w(0x8000, 0x3F); snap("w8000_3f_prg16");
        w(0x8000, 0xFF); snap("w8000_ff");
        w(0x8000, 0x1F); snap("w8000_1f_prg32");
        w(0xFFFF, 0x20); snap("wffff_20");
        d.reset(); snap("reset1");
        w(0x8000, 0x2A); snap("w8000_2a_reset");
        d.reset(); snap("reset2");
        w(0x7FFF, 0x11); snap("w7fff_outside");
        snap("state_writes", true);
        d.reset(); snap("reset3");
        snap("state_after_reset", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M244: {
        for (int p = 0; p < 4; ++p) {
            for (int idx = 0; idx < 4; ++idx) {
                w(0x8000, static_cast<uint8_t>((p << 4) | idx));
                snap("prg_p" + std::to_string(p) + "_i" + std::to_string(idx));
            }
        }
        for (int row = 0; row < 8; ++row) {
            for (int idx = 0; idx < 8; ++idx) {
                w(0x8000, static_cast<uint8_t>(0x08 | (row << 4) | idx));
                snap("chr_r" + std::to_string(row) + "_i" + std::to_string(idx));
            }
        }
        w(0x8000, 0x88); snap("chr_high_bits_ignored");
        w(0x8000, 0xF7); snap("prg_high_bits_ignored");
        w(0x9FFF, 0x05); snap("w9fff_alias");
        w(0xFFFF, 0x0A); snap("wffff_alias");
        w(0x7FFF, 0x0B); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }

    case BoardKind::M354: {
        const uint32_t base = (sc.submapper == 1) ? 0xE000u : 0xF000u;
        const uint32_t outside = (sc.submapper == 1) ? 0xD000u : 0xEFFFu;
        w(outside, 0x77); snap("outside_before_window");
        w(base + 0x000, 0x11); snap("case0_a");
        w(base + 0x008, 0x80); snap("case0_chr_mode_zero");
        w(base + 0x010, 0x40); snap("case0_prgbits_mirror");
        w(base + 0x401, 0x21); snap("case1_prg16");
        w(base + 0x002, 0x5A); snap("case2_prg8");
        w(base + 0x002, 0xDA); snap("case2_prg8_bit7");
        w(base + 0x003, 0x0F); snap("case3_prg16_both");
        w(base + 0x004, 0x22); snap("case4_prg32");
        w(base + 0x005, 0x33); snap("case5_6000_prg32_3");
        w(base + 0x006, 0x24); snap("case6_prg8");
        w(base + 0x007, 0x25); snap("case7_prg16_both");
        w(base + 0xFFF, 0x3F); snap("case7_ffff");
        w(base + 0x100, 0x7F); snap("case0_mirror_chr_alt");
        w(base + 0x101, 0x2A); snap("case1_alias_1");
        w(0x7FFF, 0x55); snap("w7fff_outside");
        w(0x6000, 0x66); snap("w6000_no_write");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1");
        w(base + 0x000, 0x12); snap("after_reset_write");
        snap("state_after", true);
        break;
    }

    case BoardKind::BMC12IN1:
        w(0xA000, 0x28); snap("wa000_28");
        w(0xC000, 0x50); snap("wc000_50");
        w(0xE000, 0x01); snap("we000_01");
        w(0xE000, 0x02); snap("we000_02");
        w(0xE000, 0x03); snap("we000_03");
        w(0xE000, 0x0C); snap("we000_0c_prg16");
        w(0xE000, 0x0F); snap("we000_0f");
        w(0xE000, 0xF5); snap("we000_f5_mask");
        w(0xA000, 0x2E); snap("wa000_2e");
        w(0xA000, 0xFF); snap("wa000_ff");
        w(0xB000, 0x00); snap("wb000_alias_a000");
        w(0xD000, 0x00); snap("wd000_alias_c000");
        w(0xFFFF, 0x00); snap("wffff_alias_e000");
        w(0x7FFF, 0x11); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M175:
        w(0x8000, 0x00); snap("w8000_mirr0_delay");
        w(0xA000, 0x05); snap("wa000_reg5_delay");
        rd("rd_fffc_resync", 0xFFFC);
        w(0x8000, 0x04); snap("w8000_mirr4_delay");
        w(0xA000, 0x0B); snap("wa000_regb_delay");
        rd("rd_fffb_no_clear", 0xFFFB);
        rd("rd_fffc_resync2", 0xFFFC);
        w(0xA000, 0xFF); snap("wa000_ff_mask");
        rd("rd_fffc_resync3", 0xFFFC);
        w(0x8001, 0x04); snap("w8001_outside");
        w(0x9FFF, 0x00); snap("w9fff_outside");
        w(0xA001, 0x03); snap("wa001_outside");
        w(0xFFFF, 0x04); snap("wffff_outside");
        snap("state_writes", true);
        w(0xA000, 0x02); snap("delay1_pre_restore");
        d.corrupt(); snap("restore_delay1_corrupt");
        d.state_restore(); snap("restore_delay1_after");
        rd("rd_fffc_after_restore", 0xFFFC);
        snap("state_after", true);
        break;

    case BoardKind::M193:
        w(0x6000, 0x14); snap("w6000_reg0");
        w(0x6001, 0x3F); snap("w6001_reg1");
        w(0x6002, 0x40); snap("w6002_reg2");
        w(0x6003, 0x0A); snap("w6003_reg3");
        w(0x6003, 0xFF); snap("w6003_ff");
        w(0x6000, 0xFF); snap("w6000_ff");
        w(0x6001, 0xFE); snap("w6001_fe");
        w(0x6002, 0xFE); snap("w6002_fe");
        w(0x6004, 0x11); snap("w6004_outside");
        w(0x5FFF, 0x11); snap("w5fff_outside");
        w(0x8000, 0x55); snap("w8000_cartbw");
        w(0xFFFF, 0xAA); snap("wffff_cartbw");
        d.reset(); snap("reset_noop");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::N625092:
        w(0x8000, 0x00); snap("cmd_8000");
        w(0x8001, 0x00); snap("cmd_8001");
        w(0x8002, 0x00); snap("cmd_8002_branch2");
        w(0x8003, 0x00); snap("cmd_8003");
        w(0x8100, 0x00); snap("cmd_8100");
        w(0x8102, 0x00); snap("cmd_8102_bit8");
        w(0x82FD, 0x00); snap("cmd_82fd_max_fc");
        w(0x83FE, 0x00); snap("cmd_83fe_bit8_fc");
        w(0xC000, 0x00); snap("bank_c000_0");
        w(0xC003, 0x00); snap("bank_c003_3");
        w(0x8002, 0x00); snap("cmd_8002_again");
        w(0xC007, 0x00); snap("bank_c007_7");
        w(0xC000, 0x00); snap("bank_c000_0b");
        w(0xDFFF, 0x00); snap("bank_dfff_7");
        w(0xBFFF, 0x00); snap("cmd_bfff");
        w(0x80F8, 0x00); snap("cmd_80f8_special_ass0");
        d.reset(); snap("reset1_no_sync");
        snap("state_reset1", true);
        w(0xC000, 0x00); snap("after_reset_bank_write");
        w(0x8000, 0x00); snap("after_reset_cmd_write");
        w(0x80F8, 0x00); snap("cmd_80f8_special_ass1");
        d.reset(); snap("reset2_no_sync");
        w(0x80F8, 0x00); snap("cmd_80f8_special_ass2");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M232:
        w(0x8000, 0x01); snap("bank_8001");
        w(0x8000, 0x08); snap("bank_8008");
        w(0x8000, 0x10); snap("bank_8010");
        w(0x8000, 0x18); snap("bank_8018");
        w(0x8000, 0xFF); snap("bank_80ff");
        w(0xC000, 0x01); snap("preg_c001");
        w(0xC000, 0x02); snap("preg_c002");
        w(0xC000, 0x03); snap("preg_c003");
        w(0xC000, 0xFF); snap("preg_c0ff");
        w(0xBFFF, 0x00); snap("bank_bfff_0");
        w(0xC000, 0x00); snap("preg_c000_0");
        w(0x7FFF, 0x10); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M234:
        // Mapper 234 has NO write handler: bank/preg are latched only by
        // reads at $FF80-$FF9F (M234ReadBank, only when bank == 0) and
        // $FFE8-$FFF7 (M234ReadPreg).  The PRG fill maps 2KiB page 15 to
        // 0x6F (PRG page byte ^ 0x60), so the latch yields 0x6F (bit6 = 1).
        rd("rd_ff7f_default_no_latch", 0xFF7F);
        rd("rd_ffa0_default_no_latch", 0xFFA0);
        rd("rd_ffe8_preg_from_power", 0xFFE8);
        rd("rd_ffe8_preg_again", 0xFFE8);
        rd("rd_ff80_latch_bank_6f", 0xFF80);
        rd("rd_ff80_nonzero_no_latch", 0xFF80);
        rd("rd_ff9f_nonzero", 0xFF9F);
        rd("rd_ffa0_after_latch", 0xFFA0);
        rd("rd_fff7_preg_9f", 0xFFF7);
        rd("rd_fff8_default", 0xFFF8);
        w(0x8000, 0x41); snap("w8000_no_write_handler");
        snap("state_nonzero", true);
        restore("restore");
        snap("state_restored", true);
        d.reset(); snap("reset1");
        snap("state_reset1", true);
        rd("rd_ff80_after_reset", 0xFF80);
        rd("rd_ffe8_after_latch", 0xFFE8);
        rd("rd_ff80_after_latch", 0xFF80);
        rd("rd_ffe7_default_no_preg", 0xFFE7);
        d.reset(); snap("reset2");
        snap("state_after", true);
        break;

    case BoardKind::AC08:
        w(0x8000, 0x05); snap("w8000_05");
        w(0x8001, 0x0A); snap("w8001_shift");
        w(0x8001, 0x1F); snap("w8001_1f");
        w(0x8000, 0xFF); snap("w8000_ff");
        w(0x8003, 0x02); snap("w8003_02");
        w(0x8002, 0x11); snap("w8002_11");
        w(0x4025, 0x00); snap("w4025_mirr1");
        w(0x4025, 0x08); snap("w4025_mirr0");
        w(0x4025, 0xFF); snap("w4025_ff");
        w(0x4024, 0x00); snap("w4024_outside");
        w(0x4026, 0x08); snap("w4026_outside");
        w(0x7FFF, 0x05); snap("w7fff_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::BMC64IN1NR:
        w(0x5000, 0x00); snap("w5000_00");
        w(0x5001, 0x01); snap("w5001_01_prg16_hi");
        w(0x5000, 0x80); snap("w5000_80_prg16_both");
        w(0x5001, 0x81); snap("w5001_81_prg32");
        w(0x5001, 0xA3); snap("w5001_a3_prg32_3");
        w(0x5000, 0xA1); snap("w5000_a1_mirror_h");
        w(0x5002, 0x3F); snap("w5002_3f_chr");
        w(0x5000, 0x87); snap("w5000_87_chr_low");
        w(0x5003, 0x55); snap("w5003_55_regs3");
        w(0x4FFF, 0x11); snap("w4fff_outside");
        w(0x5004, 0x22); snap("w5004_outside");
        w(0x7FFF, 0x33); snap("w7fff_outside");
        w(0x8000, 0xAB); snap("w8000_ab_hi", true);
        w(0x5001, 0x1F); snap("w5001_1f");
        w(0x5001, 0x7F); snap("w5001_7f");
        w(0x5001, 0x8F); snap("w5001_8f_prg32_0f");
        w(0x5000, 0x07); snap("w5000_07_prg16_preserve");
        w(0x5001, 0x3F); snap("w5001_3f");
        w(0x5001, 0x7F); snap("w5001_7f_c000");
        w(0x5000, 0x80); snap("w5000_80_both_3f");
        w(0x5000, 0x20); snap("w5000_20_mirror_h");
        w(0x5001, 0x81); snap("w5001_81_hi_ignored");
        w(0x5000, 0x80); snap("w5000_80_prg32_1");
        w(0x5000, 0xE0); snap("w5000_e0");
        w(0x5000, 0x06); snap("w5000_06_chr_low");
        w(0x8000, 0x12); snap("w8000_12_hi", true);
        w(0xFFFF, 0x34); snap("wffff_34_hi", true);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::KS7010:
        w(0x4025, 0x00); snap("w4025_mirr1");
        w(0x4025, 0x08); snap("w4025_mirr0");
        w(0x4025, 0xFF); snap("w4025_ff");
        w(0x4024, 0x08); snap("w4024_outside");
        w(0x4026, 0x00); snap("w4026_outside");
        w(0x4020, 0x00); snap("w4020_default");
        w(0x401F, 0x01); snap("w401f_outside");
        w(0x6000, 0x55); snap("w6000_default");
        w(0x8000, 0xAA); snap("w8000_default");
        w(0xFFFF, 0x01); snap("wffff_default");
        w(0x4025, 0x00); snap("mirr1_pre_reset");
        d.reset(); snap("reset1");
        d.reset(); snap("reset2");
        for (int i = 3; i <= 15; ++i) d.reset();
        snap("reset15");
        d.reset(); snap("reset16_preg1_carry");
        snap("state_reset16", true);
        d.reset(); snap("reset17");
        for (int i = 18; i <= 256; ++i) d.reset();
        snap("reset256_preg2_carry");
        snap("state_reset256", true);
        d.reset(); snap("reset257");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::KS7013B:
        w(0x6000, 0x05); snap("w6000_05");
        w(0x7FFF, 0xAA); snap("w7fff_aa");
        w(0x8000, 0x00); snap("w8000_mirr1");
        w(0x8000, 0x01); snap("w8000_mirr0");
        w(0x8000, 0xFF); snap("w8000_ff");
        w(0xFFFF, 0x01); snap("wffff_01");
        w(0x5FFF, 0x00); snap("w5fff_outside");
        w(0x6000, 0xFF); snap("w6000_ff");
        snap("state_writes", true);
        w(0x8000, 0x00); snap("mirr1_pre_reset");
        d.reset(); snap("reset1_mirr_preserved");
        d.reset(); snap("reset2");
        snap("state_after_reset", true);
        restore("restore");
        snap("state_after_restore", true);
        break;
    }
    return steps;
}

}  // namespace mapper_p3a_anchor_probe

#endif  // FCEUX11_MAPPER_P3A_ANCHOR_PROBE_H
