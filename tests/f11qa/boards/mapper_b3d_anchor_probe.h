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
// mapper_b3d_anchor_probe.h -- P3 batch 3 worker D anchor probe.
//
// Stable keys: origH11 (current F33, src/boards/68.cpp) and
//              origH12 (current F34, src/boards/sachen.cpp, 15 iNES faces).
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行派活-2026-12-30.md
//       docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md (r8)
//
// Every scenario drives ONE legacy board face through its public Init symbol
// the way the loader does: setup bus -> Init -> Power -> fixed writes/reads
// -> Reset -> state restore -> savestate chunks.  Each scenario runs in its
// own fresh subprocess (the test binary re-executes itself with --scenario),
// so legacy file-scope statics (sachen.cpp shares cmd/dip/latch[]/type/WSync
// across all 15 faces) can never leak across faces.  No .unf fixture is
// built: every sachen Init symbol is declared in unif.h; Mapper68_Init is
// declared in ines.h.
//
// One snapshot line records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KiB page index> ("----"
//       when the page points outside the probe buffers; chip 0/1 are the
//       PRG buffers, 'w' is the mapper-68 WRAM chip 0x10);
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1KiB page index in the CHR
//       buffer ("----" when unmapped);
//   m=  the 4 nametable pages as 4 comma separated entries where each is
//       "0" (NTARAM), "1" (NTARAM+0x400), "c<hex>" (inside the CHR buffer,
//       the 1KiB page index; mapper 68's M68NTfix maps nametables into CHR)
//       or "x", followed by ':' + the PPUNTARAM byte;
//   cr= CHRram[0..1] flags;
//   i=  the FCEU_IQEXT line level (none of these boards drives IRQ);
//   r=  bytes read through the installed read handlers at the board's stable
//       read list ("--" when the default/null handler is installed);
//   rv= (only on explicit read steps) the byte returned by the read step;
//   k=  (only on the state steps) the board's savestate chunks in registration
//       order as tag:hexpayload -- pins chunk order, lengths and saved bytes
//       (TCA01 registers no chunks, so its k= is empty).
// The init step records power/reset/restore flags plus the handler pointer
// equivalence classes over the probe address list ('-' for null, distinct
// handlers get letters in first-appearance order).  This pins the exact
// handler windows installed by Init/Power without depending on absolute
// addresses.

#ifndef FCEUX11_MAPPER_B3D_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_B3D_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper68_Init
#include "unif.h"      // S74LS374N / S8259A-D / SA* / TCU01 / TCU02 / TCA01 Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_b3d_anchor_probe {

struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

struct Step {
    std::string label;
    std::string snapshot;
};

enum class BoardKind {
    M68,
    SA72008, TCU02, S8259D, S8259B, S8259C, S8259A, TCA01,
    SA72007, SA0161M, TCU01, SA0037, SA0036, S74LS374N, SA009,
    S74LS374NA
};

struct ScenarioDef {
    const char* name;
    const char* family;   // "origH11" / "origH12"
    BoardKind   kind;
    int         submapper;
};

inline const std::vector<ScenarioDef>& scenarios() {
    static const std::vector<ScenarioDef> k = {
        // origH11 (current F33)
        {"68",  "origH11", BoardKind::M68,       0},
        // origH12 (current F34) -- one scenario per sachen iNES face
        {"133", "origH12", BoardKind::SA72008,   0},
        {"136", "origH12", BoardKind::TCU02,     0},
        {"137", "origH12", BoardKind::S8259D,    0},
        {"138", "origH12", BoardKind::S8259B,    0},
        {"139", "origH12", BoardKind::S8259C,    0},
        {"141", "origH12", BoardKind::S8259A,    0},
        {"143", "origH12", BoardKind::TCA01,     0},
        {"145", "origH12", BoardKind::SA72007,   0},
        {"146", "origH12", BoardKind::SA0161M,   0},
        {"147", "origH12", BoardKind::TCU01,     0},
        {"148", "origH12", BoardKind::SA0037,    0},
        {"149", "origH12", BoardKind::SA0036,    0},
        {"150", "origH12", BoardKind::S74LS374N, 0},
        {"160", "origH12", BoardKind::SA009,     0},
        {"243", "origH12", BoardKind::S74LS374NA, 0},
    };
    return k;
}

inline uint32_t board_number(BoardKind kind) {
    switch (kind) {
    case BoardKind::M68:        return 68;
    case BoardKind::SA72008:    return 133;
    case BoardKind::TCU02:      return 136;
    case BoardKind::S8259D:     return 137;
    case BoardKind::S8259B:     return 138;
    case BoardKind::S8259C:     return 139;
    case BoardKind::S8259A:     return 141;
    case BoardKind::TCA01:      return 143;
    case BoardKind::SA72007:    return 145;
    case BoardKind::SA0161M:    return 146;
    case BoardKind::TCU01:      return 147;
    case BoardKind::SA0037:     return 148;
    case BoardKind::SA0036:     return 149;
    case BoardKind::S74LS374N:  return 150;
    case BoardKind::SA009:      return 160;
    case BoardKind::S74LS374NA: return 243;
    }
    return 0;
}

inline const std::vector<ChunkSpec>& state_chunks(BoardKind kind) {
    // 68.cpp: AddExState(WRAM, 8192, 0, "WRAM") then AddExState(&StateRegs,...)
    static const std::vector<ChunkSpec> kM68 = {
        {"WRAM", 8192}, {"NT1", 1}, {"NT2", 1}, {"MIRR", 1},
        {"PRG", 1}, {"KGME", 1}, {"CNT", 4}, {"CHR", 4}
    };
    static const std::vector<ChunkSpec> k374N  = {{"LATC", 5}, {"CMD", 1}, {"DIP", 1}};
    static const std::vector<ChunkSpec> k374NA = {{"LATC", 5}, {"CMD", 1}};
    static const std::vector<ChunkSpec> k8259  = {{"LATC", 8}, {"CMD", 1}};
    static const std::vector<ChunkSpec> kSA    = {{"LATC", 1}};
    static const std::vector<ChunkSpec> kNone  = {};
    switch (kind) {
    case BoardKind::M68:        return kM68;
    case BoardKind::S74LS374N:  return k374N;
    case BoardKind::S74LS374NA: return k374NA;
    case BoardKind::S8259A:
    case BoardKind::S8259B:
    case BoardKind::S8259C:
    case BoardKind::S8259D:     return k8259;
    case BoardKind::SA0161M:
    case BoardKind::SA72007:
    case BoardKind::SA72008:
    case BoardKind::SA009:
    case BoardKind::SA0036:
    case BoardKind::SA0037:
    case BoardKind::TCU01:
    case BoardKind::TCU02:      return kSA;
    case BoardKind::TCA01:      return kNone;
    }
    return kNone;
}

// Stable readback addresses: reading these never mutates board state.
inline const std::vector<uint32_t>& read_addrs(BoardKind kind) {
    // mapper 68: $6000 (CartBR -> WRAM), $C000/$FFFF (CartBR -> PRG ROM).
    // Deliberately NOT $8000: M68Read increments the 'count' register there.
    static const std::vector<uint32_t> kM68 = {0x6000, 0xC000, 0xFFFF};
    static const std::vector<uint32_t> k2   = {0x8000, 0xFFFF};
    static const std::vector<uint32_t> k374N = {
        0x4100, 0x4101, 0x5000, 0x5FFF, 0x8000, 0xFFFF
    };
    static const std::vector<uint32_t> kTCU02 = {
        0x4100, 0x4101, 0x8000, 0x4103, 0xFFFF
    };
    static const std::vector<uint32_t> kTCA01 = {
        0x4100, 0x4101, 0x5000, 0x5FFF, 0x8000, 0xFFFF
    };
    switch (kind) {
    case BoardKind::M68:        return kM68;
    case BoardKind::S74LS374N:  return k374N;
    case BoardKind::TCU02:      return kTCU02;
    case BoardKind::TCA01:      return kTCA01;
    default:                    return k2;
    }
}

inline const uint32_t* hook_addrs(size_t& n) {
    static const uint32_t kAddrs[] = {
        0x4000, 0x40FF, 0x4100, 0x4101, 0x4102, 0x41FF, 0x4200, 0x4300,
        0x4500, 0x4FFF, 0x5000, 0x5FFF,
        0x6000, 0x6001, 0x6003, 0x6004, 0x7FFF,
        0x8000, 0x8001, 0x8002, 0x8003, 0x8100, 0x8102, 0x8302, 0x8FFF,
        0x9000, 0x9FFE, 0x9FFF,
        0xA000, 0xA001, 0xB000, 0xBFFF,
        0xC000, 0xCFFF, 0xD000, 0xDFFF, 0xE000, 0xEFFF,
        0xF000, 0xF001, 0xFC00, 0xFFFF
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
        chr_.resize(kChrSize);
        for (size_t i = 0; i < chr_.size(); ++i) {
            chr_[i] = static_cast<uint8_t>(((i >> 10) & 0xFF) ^ 0xA5);
        }
        prg0_base_ = prg0_.data();
        prg1_base_ = nullptr;
        chr_base_  = chr_.data();
    }

    void setup_bus() {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32_t>(prg0_.size()), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(chr_.size()), 0);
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
        case BoardKind::M68:        Mapper68_Init(&info); break;
        case BoardKind::SA72008:    SA72008_Init(&info); break;
        case BoardKind::TCU02:      TCU02_Init(&info); break;
        case BoardKind::S8259D:     S8259D_Init(&info); break;
        case BoardKind::S8259B:     S8259B_Init(&info); break;
        case BoardKind::S8259C:     S8259C_Init(&info); break;
        case BoardKind::S8259A:     S8259A_Init(&info); break;
        case BoardKind::TCA01:      TCA01_Init(&info); break;
        case BoardKind::SA72007:    SA72007_Init(&info); break;
        case BoardKind::SA0161M:    SA0161M_Init(&info); break;
        case BoardKind::TCU01:      TCU01_Init(&info); break;
        case BoardKind::SA0037:     SA0037_Init(&info); break;
        case BoardKind::SA0036:     SA0036_Init(&info); break;
        case BoardKind::S74LS374N:  S74LS374N_Init(&info); break;
        case BoardKind::SA009:      SA009_Init(&info); break;
        case BoardKind::S74LS374NA: S74LS374NA_Init(&info); break;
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
            if (i != 0) out += ',';
            out += describe_nt(::vnapage[i]);
        }
        out += ':';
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
        // mapper 68 maps its 8 KiB WRAM at $6000 via SetupCartPRGMapping(0x10,...)
        uint8_t* wram = fceu11::g_bus.prg_ptr()[0x10];
        const uint32_t wram_size = fceu11::g_bus.prg_size()[0x10];
        if (wram && wram_size && ptr >= wram && ptr < wram + wram_size) {
            const size_t off = static_cast<size_t>(ptr - wram);
            return std::string("w:") + hex_u32(static_cast<uint32_t>(off >> 11));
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

    std::string describe_nt(const uint8_t* vp) const {
        if (vp == ::NTARAM) return "0";
        if (vp == ::NTARAM + 0x400) return "1";
        if (vp && chr_base_ && vp >= chr_base_ && vp < chr_base_ + chr_.size()) {
            const size_t off = static_cast<size_t>(vp - chr_base_);
            return std::string("c") + hex_u32(static_cast<uint32_t>(off >> 10));
        }
        return "x";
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

    BoardKind kind_ = BoardKind::M68;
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
    case BoardKind::M68:
        // CHR window $8000-$BFFF: chr_reg[(A>>12)&3]
        w(0x8000, 0x12); snap("w8000_chr0");
        w(0x9000, 0x34); snap("w9000_chr1");
        w(0xA000, 0x56); snap("wa000_chr2");
        w(0xB000, 0x78); snap("wb000_chr3");
        w(0x8FFF, 0x0F); snap("w8fff_alias_chr0");
        w(0xBFFF, 0x11); snap("wbfff_alias_chr3");
        // NT windows $C000-$EFFF
        w(0xC000, 0x05); snap("wc000_nt1_05");
        w(0xD000, 0x02); snap("wd000_nt2_02");
        w(0xCFFF, 0x06); snap("wcfff_alias_nt1_06");
        w(0xDFFF, 0x03); snap("wdfff_alias_nt2_03");
        // MIRR window $E000-$EFFF: plain setmirror cases 0..3
        w(0xE000, 0x00); snap("we000_mirr0_v");
        w(0xE000, 0x01); snap("we000_mirr1_h");
        w(0xE000, 0x02); snap("we000_mirr2_0");
        w(0xE000, 0x03); snap("we000_mirr3_1");
        w(0xEFFF, 0x02); snap("wefff_alias_mirr2");
        // MIRR bit4 (0x10): nametables mapped into CHR (M68NTfix)
        w(0xE000, 0x10); snap("we000_mirr10_chr_case0");
        w(0xE000, 0x11); snap("we000_mirr11_chr_case1");
        w(0xE000, 0x12); snap("we000_mirr12_chr_case2");
        w(0xE000, 0x13); snap("we000_mirr13_chr_case3");
        w(0xE000, 0x1F); snap("we000_mirr1f_chr_case3");
        w(0xE000, 0x20); snap("we000_mirr20_bit4_unset");
        w(0xE000, 0x12); snap("we000_mirr12_before_romwrites");
        // ROM window $F000-$FFFF: prg_reg = V&7, kogame = ((V>>3)&1)^1
        w(0xF000, 0x03); snap("wf000_03_prg3_kogame1");
        w(0xF000, 0x7B); snap("wf000_7b_prg3_kogame0");
        w(0xFBFF, 0x05); snap("wfbff_alias_prg5_kogame1");
        w(0xF000, 0x01); snap("wf000_01_prg1_kogame1");
        // $6000 M68WriteLo (V==0 resets count + resync); $6001-$7FFF CartBW (WRAM)
        w(0x6000, 0x00); snap("w6000_00_count_reset");
        w(0x6005, 0xAB); snap("w6005_wram_ab");
        w(0x7FFF, 0xCD); snap("w7fff_wram_cd");
        // M68Read at $8000-$BFFF increments count; at 1784 it re-syncs PRG
        rd("rd_8000_count1", 0x8000);
        rd("rd_8000_count2", 0x8000);
        for (int i = 3; i <= 1783; ++i) d.read(0x8000);
        snap("state_count1783", true);
        rd("rd_8000_count1784_resync", 0x8000);
        snap("state_count1784", true);
        w(0x6000, 0x01); snap("w6000_01_count_kept");
        w(0x6000, 0x00); snap("w6000_00_count_cleared");
        w(0x6001, 0xAB); snap("w6001_wram_ab");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::SA72008:
    case BoardKind::SA72007:
    case BoardKind::SA009:
    case BoardKind::SA0161M:
        // SAPower boards: write window $4100-$5FFF, SAWrite only latches when
        // (A & 0x100) != 0 ($4100-$41FF, $4300-$43FF, ... odd high bytes).
        w(0x4100, 0x07); snap("w4100_07");
        w(0x4100, 0x04); snap("w4100_04");
        w(0x4200, 0xFF); snap("w4200_alias_noop");
        w(0x41FF, 0x00); snap("w41ff_00");
        w(0x4300, 0x0A); snap("w4300_0a");
        w(0x5FFF, 0xFF); snap("w5fff_ff");
        w(0x4000, 0x55); snap("w4000_outside");
        w(0x6000, 0x66); snap("w6000_outside");
        w(0x7FFF, 0x77); snap("w7fff_outside");
        // extra latch values for the sync shifts / masks of each face
        w(0x4100, 0x80); snap("w4100_80");
        w(0x4100, 0x7F); snap("w4100_7f");
        w(0x4100, 0x01); snap("w4100_01");
        w(0x4100, 0xFF); snap("w4100_ff");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::SA0036:
    case BoardKind::SA0037:
        // SADPower boards: write window $8000-$FFFF (SADWrite always latches);
        // writes below $8000 fall on the null handler.
        w(0x8000, 0x80); snap("w8000_80");
        w(0x8000, 0x08); snap("w8000_08");
        w(0x8000, 0x07); snap("w8000_07");
        w(0x9FFF, 0x7F); snap("w9fff_7f");
        w(0xFFFF, 0xFF); snap("wffff_ff");
        w(0x8000, 0x10); snap("w8000_10");
        w(0x7FFF, 0xFF); snap("w7fff_outside");
        w(0x4100, 0x80); snap("w4100_outside");
        w(0x6000, 0xFF); snap("w6000_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::TCU01:
        // TCU01Write $4100-$FFFF, latch when (A & 0x103) == 0x102.
        w(0x4100, 0x80); snap("w4100_nomatch");
        w(0x4102, 0x80); snap("w4102_80");
        w(0x4102, 0x24); snap("w4102_24");
        w(0x4102, 0xFF); snap("w4102_ff");
        w(0x4103, 0x00); snap("w4103_nomatch");
        w(0x4302, 0x10); snap("w4302_10");
        w(0x4106, 0x08); snap("w4106_08");
        w(0x8002, 0x80); snap("w8002_nomatch");
        w(0x8102, 0x80); snap("w8102_80");
        w(0x4000, 0x80); snap("w4000_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::TCU02:
        // TCU02Write $4100-$FFFF when (A & 0x103) == 0x102: latch = V + 3
        // (uint8 wrap); read at exactly $4100 returns latch & 0x3F | DB & 0xC0.
        w(0x4100, 0x10); snap("w4100_nomatch");
        w(0x4102, 0x00); snap("w4102_00_latch3");
        rd("rd_4100_after_latch3", 0x4100);
        w(0x4102, 0x3C); snap("w4102_3c_latch3f");
        rd("rd_4100_after_latch3f", 0x4100);
        rd("rd_4101_no_handler", 0x4101);
        w(0x4102, 0xFE); snap("w4102_fe_wrap01");
        w(0x4102, 0xFF); snap("w4102_ff_wrap02");
        w(0x4103, 0x00); snap("w4103_nomatch");
        w(0x4302, 0x05); snap("w4302_05_latch08");
        w(0x8002, 0x00); snap("w8002_nomatch");
        w(0x8102, 0x01); snap("w8102_01_latch04");
        w(0x4000, 0x00); snap("w4000_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::S8259A:
    case BoardKind::S8259B:
    case BoardKind::S8259C:
    case BoardKind::S8259D:
        // S8259A/B/C/D share one writer: A &= 0x4101; $4100 sets cmd (no
        // sync), every other address writes latch[cmd&7] and re-syncs.
        w(0x4100, 0x00); snap("cmd0");
        w(0x4101, 0x01); snap("latch0_01");
        w(0x4100, 0x01); w(0x4101, 0x02); snap("latch1_02");
        w(0x4100, 0x02); w(0x4101, 0x03); snap("latch2_03");
        w(0x4100, 0x03); w(0x4101, 0x04); snap("latch3_04");
        w(0x4100, 0x04); w(0x4101, 0x05); snap("latch4_05");
        w(0x4100, 0x05); w(0x4101, 0x06); snap("latch5_06_prg6");
        w(0x4100, 0x06); w(0x4101, 0x01); snap("latch6_01");
        w(0x4100, 0x07); w(0x4101, 0x02); snap("latch7_02_mirror2");
        w(0x4101, 0x01); snap("latch7_01_mirrorV");
        w(0x4101, 0x00); snap("latch7_00_mirrorV");
        w(0x4101, 0x04); snap("latch7_04_mirror2");
        w(0x4101, 0x06); snap("latch7_06_mirror0");
        w(0x4101, 0x08); snap("latch7_08_mirror0");
        // high-bit / all-ones latch values across every bank field
        w(0x4100, 0x00); w(0x4101, 0xFF); snap("latch0_ff");
        w(0x4100, 0x01); w(0x4101, 0xFF); snap("latch1_ff");
        w(0x4100, 0x02); w(0x4101, 0xFF); snap("latch2_ff");
        w(0x4100, 0x03); w(0x4101, 0xFF); snap("latch3_ff");
        w(0x4100, 0x04); w(0x4101, 0xFF); snap("latch4_ff");
        w(0x4100, 0x05); w(0x4101, 0xFF); snap("latch5_ff_prg7");
        w(0x4100, 0x06); w(0x4101, 0xFF); snap("latch6_ff");
        // cmd masks & address aliases
        w(0x4100, 0xFF); snap("cmd_ff");
        w(0x5FFF, 0x00); snap("w5fff_data_latch7_00");
        w(0x4500, 0x02); snap("w4500_alias_cmd2");
        w(0x5FFF, 0xAA); snap("w5fff_data_latch2_aa");
        w(0x7FFF, 0xBB); snap("w7fff_data_latch2_bb");
        w(0x40FF, 0xCC); snap("w40ff_outside");
        w(0x8000, 0xDD); snap("w8000_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::TCA01:
        // No write handlers, no state chunks, no restore hook; the read
        // handler at $4100-$5FFF returns (~A)&0x3F on (A&0x4100)==0x4100.
        rd("rd_4100", 0x4100);
        rd("rd_4101", 0x4101);
        rd("rd_413f", 0x413F);
        rd("rd_41ff", 0x41FF);
        rd("rd_5000_db_branch", 0x5000);
        rd("rd_5fff_db_branch", 0x5FFF);
        w(0x8000, 0x12); snap("w8000_noop");
        w(0x4100, 0x34); snap("w4100_noop");
        w(0x6000, 0x56); snap("w6000_noop");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::S74LS374N:
        // Mapper 150: writer $4100-$7FFF (cmd = V&7 at $4100, data otherwise),
        // reader $4100-$5FFF ((~cmd)&0x3F ^ dip), Reset toggles dip and clears
        // latch[0..4] but leaves cmd untouched.
        rd("rd_4100_power_cmd0_dip0", 0x4100);
        rd("rd_5000_db_branch", 0x5000);
        w(0x4100, 0x02); snap("cmd2");
        w(0x4101, 0x01); snap("case2_latch0_1_latch3_8");
        rd("rd_4100_cmd2", 0x4100);
        w(0x4101, 0xFE); snap("case2_latch0_0_latch3_0");
        w(0x4100, 0x04); snap("cmd4");
        w(0x4101, 0x01); snap("case4_latch4_4");
        w(0x4101, 0x00); snap("case4_latch4_0");
        w(0x4100, 0x05); snap("cmd5");
        w(0x4101, 0x07); snap("case5_latch0_7");
        w(0x4101, 0xFE); snap("case5_latch0_6");
        w(0x4100, 0x06); snap("cmd6");
        w(0x4101, 0x02); snap("case6_latch1_2");
        w(0x4101, 0xFF); snap("case6_latch1_3");
        w(0x4100, 0x07); snap("cmd7");
        w(0x4101, 0x02); snap("case7_latch2_1_mirrH");
        w(0x4101, 0x06); snap("case7_latch2_3_mirr0");
        w(0x4101, 0x04); snap("case7_latch2_2_mirr2");
        w(0x4101, 0x00); snap("case7_latch2_0_mirrV");
        w(0x4100, 0x01); snap("cmd1_noop_case");
        w(0x4101, 0x55); snap("case1_synco_only");
        w(0x4100, 0x03); snap("cmd3_noop_case");
        w(0x4101, 0x55); snap("case3_synco_only");
        rd("rd_4100_cmd3", 0x4100);
        w(0x4100, 0xFF); snap("cmd_ff");
        w(0x5FFF, 0x00); snap("w5fff_data_latch7_0");
        w(0x5000, 0x04); snap("w5000_data_latch7_2");
        w(0x4500, 0x06); snap("w4500_alias_cmd6");
        w(0x40FF, 0x99); snap("w40ff_outside");
        w(0x8000, 0x99); snap("w8000_outside");
        snap("state_writes", true);
        d.reset(); snap("reset1_dip1");
        snap("state_reset1", true);
        rd("rd_4100_after_reset1", 0x4100);
        d.reset(); snap("reset2_dip0");
        snap("state_reset2", true);
        rd("rd_4100_after_reset2", 0x4100);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::S74LS374NA:
        // Mapper 243: writer $4100-$7FFF only; case0 sets latch0=0/latch1=3,
        // case2 latch3=(V&1)<<3, case4 latch1=(latch1&6)|(V&3), case5
        // latch0=V&1, case6 latch1=(latch1&1)|latch3|((V&3)<<1), case7 latch2=V&1;
        // cmd has no case 1 / 3 (only the sync runs).
        w(0x4100, 0x00); snap("cmd0");
        w(0x4101, 0x00); snap("case0_latch0_0_latch1_3");
        w(0x4100, 0x02); snap("cmd2");
        w(0x4101, 0x01); snap("case2_latch3_8");
        w(0x4100, 0x04); snap("cmd4");
        w(0x4101, 0x02); snap("case4_latch1_2");
        w(0x4101, 0x01); snap("case4_latch1_3");
        w(0x4101, 0x00); snap("case4_latch1_2b");
        w(0x4100, 0x05); snap("cmd5");
        w(0x4101, 0x01); snap("case5_latch0_1");
        w(0x4101, 0xFF); snap("case5_latch0_1_ff");
        w(0x4101, 0xFE); snap("case5_latch0_0_fe");
        w(0x4100, 0x06); snap("cmd6");
        w(0x4101, 0x01); snap("case6_latch1_0a");
        w(0x4101, 0x02); snap("case6_latch1_0c");
        w(0x4101, 0x03); snap("case6_latch1_0e");
        w(0x4101, 0x00); snap("case6_latch1_08");
        w(0x4100, 0x07); snap("cmd7");
        w(0x4101, 0x01); snap("case7_latch2_1_mirrH");
        w(0x4101, 0x00); snap("case7_latch2_0_mirrV");
        w(0x4100, 0x01); snap("cmd1_noop_case");
        w(0x4101, 0x55); snap("case1_synco_only");
        w(0x4100, 0x03); snap("cmd3_noop_case");
        w(0x4101, 0x55); snap("case3_synco_only");
        w(0x4100, 0xFF); snap("cmd_ff");
        w(0x5FFF, 0x00); snap("w5fff_data_latch7_0");
        w(0x4500, 0x05); snap("w4500_alias_cmd5");
        w(0x40FF, 0x99); snap("w40ff_outside");
        w(0x8000, 0x99); snap("w8000_outside");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }
    return steps;
}

}  // namespace mapper_b3d_anchor_probe

#endif  // FCEUX11_MAPPER_B3D_ANCHOR_PROBE_H
