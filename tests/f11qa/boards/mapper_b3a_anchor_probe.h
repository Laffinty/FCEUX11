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
// mapper_b3a_anchor_probe.h -- P3 batch 3 worker A anchor probe.
//
// Stable key: origH01 (current generator family F03, used only for reference).
// Legacy boards: 34.cpp, 82.cpp, 99.cpp, lh32.cpp, 156.cpp, 177.cpp,
//                246.cpp, ks7012.cpp (8 files; 246 and ks7012 had no anchor).
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行派活-2026-12-30.md
//       docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md (r8)
//
// Every scenario drives ONE legacy board through its public Init symbol the
// way the loader does: setup bus -> Init -> Power -> fixed writes/reads ->
// Reset / state restore -> savestate chunks.  Each scenario runs in its own
// fresh subprocess (the test binary re-executes itself with --scenario), so
// legacy file-scope statics can never leak across boards.  The UNIF-only board
// (KS7012) is driven by calling its legacy Init symbol directly (no .unf
// fixture).
//
// One snapshot line records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as <chip>:<2KiB page index> ("----"
//       when the page points outside the probe buffers, e.g. WRAM chip 0x10);
//   c=  8 PPU 1 KiB pages $0000-$1FFF as the 1KiB page index in the CHR
//       buffer ("----" when unmapped);
//   m=  the 4 nametable pages as 0/1/x plus PPUNTARAM;
//   cr= CHRram[0..1] flags;
//   i=  the FCEU_IQEXT line level (none of these boards drives IRQ);
//   r=  bytes read through the installed read handlers at the board's stable
//       read list ("--" when the default handler is installed);
//   k=  (state steps) the board's savestate chunks in registration order:
//       tag:hexpayload for payloads <= 64 bytes, else
//       tag:len:fnv1a64_hex:first8bytes_hex (compact digest, still pins
//       chunk order, length and full payload bytes).
// The init step records power/reset/restore flags plus the handler pointer
// equivalence classes over the 34 probe addresses ('-' for null, distinct
// handlers get letters in first-appearance order).  This pins the exact
// handler windows installed by Init/Power without depending on absolute
// addresses.

#ifndef FCEUX11_MAPPER_B3A_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_B3A_ANCHOR_PROBE_H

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
#include "unif.h"      // LH32_Init / UNLKS7012_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM

namespace mapper_b3a_anchor_probe {

struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

struct Step {
    std::string label;
    std::string snapshot;
};

enum class BoardKind {
    M34, M82, M99, M125, M156, M177, M246, KS7012
};

struct ScenarioDef {
    const char* name;
    const char* family;   // "origH01"
    BoardKind   kind;
    int         submapper;
};

inline const std::vector<ScenarioDef>& scenarios() {
    static const std::vector<ScenarioDef> k = {
        {"34",     "origH01", BoardKind::M34,    0},
        {"82",     "origH01", BoardKind::M82,    0},
        {"99",     "origH01", BoardKind::M99,    0},
        {"125",    "origH01", BoardKind::M125,   0},
        {"156",    "origH01", BoardKind::M156,   0},
        {"177",    "origH01", BoardKind::M177,   0},
        {"246",    "origH01", BoardKind::M246,   0},
        {"KS7012", "origH01", BoardKind::KS7012, 0},
    };
    return k;
}

inline uint32_t board_number(BoardKind kind) {
    switch (kind) {
    case BoardKind::M34:     return 34;
    case BoardKind::M82:     return 82;
    case BoardKind::M99:     return 99;
    case BoardKind::M125:    return 125;
    case BoardKind::M156:    return 156;
    case BoardKind::M177:    return 177;
    case BoardKind::M246:    return 246;
    default:                 return 0;   // UNIF-only board
    }
}

inline const std::vector<ChunkSpec>& state_chunks(BoardKind kind) {
    static const std::vector<ChunkSpec> kM34     = {{"WRAM", 8192}, {"REGS", 3}};
    static const std::vector<ChunkSpec> kM82     = {{"WRAM", 8192}, {"REGS", 9}, {"CTRL", 1}};
    static const std::vector<ChunkSpec> kM99     = {{"WRAM", 8192}, {"LATC", 1}};
    static const std::vector<ChunkSpec> kM125    = {{"WRAM", 8192}, {"REG", 1}};
    static const std::vector<ChunkSpec> kM156    = {{"WRAM", 8192}, {"PREG", 1}, {"CRGL", 8}, {"CRGH", 8}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kM177    = {{"WRAM", 8192}, {"REG", 1}};
    static const std::vector<ChunkSpec> kM246    = {{"WRAM", 2048}, {"REGS", 8}};
    static const std::vector<ChunkSpec> kKS7012  = {{"WRAM", 8192}, {"REGS", 1}};
    switch (kind) {
    case BoardKind::M34:     return kM34;
    case BoardKind::M82:     return kM82;
    case BoardKind::M99:     return kM99;
    case BoardKind::M125:    return kM125;
    case BoardKind::M156:    return kM156;
    case BoardKind::M177:    return kM177;
    case BoardKind::M246:    return kM246;
    case BoardKind::KS7012:  return kKS7012;
    }
    return kM34;
}

// Stable readback addresses: reading these never mutates board state.
inline const std::vector<uint32_t>& read_addrs(BoardKind kind) {
    static const std::vector<uint32_t> k2 = {0x8000, 0xFFFF};
    static const std::vector<uint32_t> k246 = {0x6800, 0x8000, 0xFFFF};
    switch (kind) {
    case BoardKind::M246:
        return k246;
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
    uint64_t h = 1469598103934665603ull;
    for (size_t i = 0; i < n; ++i) {
        h ^= p[i];
        h *= 1099511628211ull;
    }
    return h;
}

// The legacy mapper 99 Power captures the previous $4016 write handler and
// forwards to it from M99Write.  The real engine installs the input handler
// (InitializeInput -> B4016) before board Power; the probe has no input setup,
// so it installs this harmless no-op to stand in for it.
inline void probe_4016_noop(uint32_t, uint8_t) {}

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

        if (kind_ == BoardKind::M99) {
            // Stand in for the engine's InitializeInput B4016 handler so the
            // legacy M99Power's captured old4016 is a callable no-op.
            SetWriteHandler(0x4016, 0x4016, probe_4016_noop);
        }

        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_number(kind_);
        info.mirror = 0;
        info.submapper = submapper_;
        info.battery = 0;
        switch (kind_) {
        case BoardKind::M34:     Mapper34_Init(&info); break;
        case BoardKind::M82:     Mapper82_Init(&info); break;
        case BoardKind::M99:     Mapper99_Init(&info); break;
        case BoardKind::M125:    LH32_Init(&info); break;
        case BoardKind::M156:    Mapper156_Init(&info); break;
        case BoardKind::M177:    Mapper177_Init(&info); break;
        case BoardKind::M246:    Mapper246_Init(&info); break;
        case BoardKind::KS7012:  UNLKS7012_Init(&info); break;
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
                const uint8_t* payload = &st[i + 8];
                if (size <= 64) {
                    for (uint32_t j = 0; j < size; ++j) {
                        out += hex_byte(payload[j]);
                    }
                } else {
                    out += std::to_string(size);
                    out += ':';
                    out += hex_u64(fnv1a64(payload, size));
                    out += ':';
                    for (uint32_t j = 0; j < 8; ++j) {
                        out += hex_byte(payload[j]);
                    }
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
        if (prg0_base_ && ptr >= prg0_base_ && ptr < prg0_base_ + prg0_.size()) {
            const size_t off = static_cast<size_t>(ptr - prg0_base_);
            return std::string("0:") + hex_u32(static_cast<uint32_t>(off >> 11));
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

    BoardKind kind_ = BoardKind::M34;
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
    auto restore = [&](const std::string& prefix) {
        d.corrupt();
        snap(prefix + "_corrupt");
        d.state_restore();
        snap(prefix + "_after");
    };

    snap("power");
    snap("state_power", true);

    switch (sc.kind) {
    case BoardKind::M34:
        // Mapper 34 (NINA-001): $7FFD/$7FFE/$7FFF write regs[0..2],
        // $8000-$FFFF write regs[0]; $6000-$7FFC is CartBW (WRAM).
        w(0x7FFD, 0x00); snap("w7ffd_00");
        w(0x7FFE, 0x03); snap("w7ffe_03_chr4_lo");
        w(0x7FFF, 0x05); snap("w7fff_05_chr4_hi");
        w(0x8000, 0x07); snap("w8000_07_prg32");
        w(0xFFFF, 0xFF); snap("wffff_ff_prg32_mask");
        w(0x7FFD, 0x02); snap("w7ffd_02_reg0");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x7FFC, 0xAA); snap("w7ffc_cartbw");
        w(0x7FFB, 0x33); snap("w7ffb_cartbw_outside_m34");
        w(0x7FFD, 0xFE); snap("w7ffd_fe_prg32");
        w(0x7FFE, 0xFF); snap("w7ffe_ff_chr4_lo");
        w(0x7FFF, 0xFE); snap("w7fff_fe_chr4_hi");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M82:
        // Mapper 82 (Taito X1-017): $7EF0-$7EF5 regs[0..5]; $7EF6 ctrl;
        // $7EFA-$7EFC regs[6..8] (>>2); $7EF7-$7EF9 only Sync; CartBW below.
        w(0x7EF0, 0x04); snap("w7ef0_reg0");
        w(0x7EF1, 0x06); snap("w7ef1_reg1");
        w(0x7EF2, 0x11); snap("w7ef2_reg2");
        w(0x7EF3, 0x22); snap("w7ef3_reg3");
        w(0x7EF4, 0x33); snap("w7ef4_reg4");
        w(0x7EF5, 0x44); snap("w7ef5_reg5");
        w(0x7EF6, 0x01); snap("w7ef6_ctrl1_mirr");
        w(0x7EF6, 0x02); snap("w7ef6_ctrl2_chr_swap");
        w(0x7EF6, 0x03); snap("w7ef6_ctrl3_swap_mirr");
        w(0x7EF6, 0xFF); snap("w7ef6_ff_mask3");
        w(0x7EFA, 0x88); snap("w7efa_reg6_shr2");
        w(0x7EFB, 0xCC); snap("w7efb_reg7_shr2");
        w(0x7EFC, 0x44); snap("w7efc_reg8_shr2");
        w(0x7EF7, 0x99); snap("w7ef7_nocase_sync");
        w(0x7EF8, 0x99); snap("w7ef8_nocase_sync");
        w(0x7EF9, 0x99); snap("w7ef9_nocase_sync");
        w(0x7EFF, 0x99); snap("w7eff_cartbw");
        w(0x7EEF, 0x77); snap("w7eef_cartbw");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x8000, 0x12); snap("w8000_default");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M99:
        // Mapper 99: only $4016 write handler (latch); $6000-$7FFF CartBW.
        w(0x4016, 0x04); snap("w4016_04");
        w(0x4016, 0x08); snap("w4016_08");
        w(0x4016, 0x0C); snap("w4016_0c");
        w(0x4016, 0xFF); snap("w4016_ff");
        w(0x4016, 0x02); snap("w4016_02");
        w(0x4016, 0x00); snap("w4016_00");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x7FFF, 0xAA); snap("w7fff_cartbw");
        w(0x8000, 0x12); snap("w8000_default");
        w(0x4017, 0x77); snap("w4017_default");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M125:
        // Mapper 125 (LH32): $6000 write reg (also PRG bank at $6000!),
        // $C000-$DFFF CartBW (WRAM at $C000).
        w(0x6000, 0x00); snap("w6000_00");
        w(0x6000, 0x05); snap("w6000_05");
        w(0x6000, 0x7F); snap("w6000_7f");
        w(0x6000, 0xFF); snap("w6000_ff");
        w(0x6001, 0x11); snap("w6001_outside");
        w(0x5FFF, 0x22); snap("w5fff_outside");
        w(0xC000, 0x55); snap("wc000_cartbw");
        w(0xDFFF, 0xAA); snap("wdfff_cartbw");
        w(0xE000, 0x33); snap("we000_default");
        w(0x8000, 0x44); snap("w8000_default");
        w(0xBFFF, 0x66); snap("wbfff_default");
        w(0x6000, 0x02); snap("w6000_02");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M156:
        // Mapper 156: $C000-$CFFF window; $C000-$C003 chrlo[0..3],
        // $C004-$C007 chrhi[0..3], $C008-$C00B chrlo[4..7],
        // $C00C-$C00F chrhi[4..7], $C010 prg, $C014 mirr+mirrisused.
        w(0xC000, 0x01); snap("wc000_chrlo0");
        w(0xC001, 0x02); snap("wc001_chrlo1");
        w(0xC002, 0x03); snap("wc002_chrlo2");
        w(0xC003, 0x04); snap("wc003_chrlo3");
        w(0xC004, 0x10); snap("wc004_chrhi0");
        w(0xC005, 0x11); snap("wc005_chrhi1");
        w(0xC006, 0x12); snap("wc006_chrhi2");
        w(0xC007, 0x13); snap("wc007_chrhi3");
        w(0xC008, 0x05); snap("wc008_chrlo4");
        w(0xC009, 0x06); snap("wc009_chrlo5");
        w(0xC00A, 0x07); snap("wc00a_chrlo6");
        w(0xC00B, 0x08); snap("wc00b_chrlo7");
        w(0xC00C, 0x14); snap("wc00c_chrhi4");
        w(0xC00D, 0x15); snap("wc00d_chrhi5");
        w(0xC00E, 0x16); snap("wc00e_chrhi6");
        w(0xC00F, 0x17); snap("wc00f_chrhi7");
        w(0xC010, 0x0A); snap("wc010_prg16");
        w(0xC014, 0x00); snap("wc014_mirr0_used");
        w(0xC014, 0x01); snap("wc014_mirr1");
        w(0xC014, 0x02); snap("wc014_mirr2");
        w(0xC011, 0xEE); snap("wc011_nocase");
        w(0xC013, 0xEE); snap("wc013_nocase");
        w(0xC015, 0xEE); snap("wc015_nocase");
        w(0xCFFF, 0xEE); snap("wcfff_nocase");
        w(0xC010, 0xFF); snap("wc010_ff_prg16");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x7FFF, 0xAA); snap("w7fff_cartbw");
        w(0xBFFF, 0x66); snap("wbfff_default");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        // M156Reset zeroes the regs but does NOT call Sync: mappings keep the
        // previous values until the next $C000-$CFFF write triggers Sync.
        d.reset(); snap("reset_no_sync");
        w(0xC010, 0x05); snap("after_reset_write_sync");
        snap("state_after_reset", true);
        break;

    case BoardKind::M177:
        // Mapper 177: $8000-$FFFF write reg; $6000-$7FFF CartBW.
        w(0x8000, 0x00); snap("w8000_00");
        w(0x8000, 0x05); snap("w8000_05");
        w(0x8000, 0x1F); snap("w8000_1f");
        w(0x8000, 0x20); snap("w8000_20_mirr");
        w(0x8000, 0x25); snap("w8000_25");
        w(0x8000, 0xFF); snap("w8000_ff");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x7FFF, 0xAA); snap("w7fff_cartbw");
        w(0xFFFF, 0x01); snap("wffff_01");
        w(0x8001, 0x03); snap("w8001_alias");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M246:
        // Mapper 246: $6000-$67FF write regs[A&7]; $6800-$6FFF CartBW (2K
        // WRAM via setprg2r); $8000-$FFFF read CartBR (no write handler).
        w(0x6000, 0x01); snap("w6000_reg0");
        w(0x6001, 0x02); snap("w6001_reg1");
        w(0x6002, 0x03); snap("w6002_reg2");
        w(0x6003, 0x04); snap("w6003_reg3");
        w(0x6004, 0x05); snap("w6004_reg4");
        w(0x6005, 0x06); snap("w6005_reg5");
        w(0x6006, 0x07); snap("w6006_reg6");
        w(0x6007, 0x08); snap("w6007_reg7");
        w(0x6008, 0x09); snap("w6008_alias_reg0");
        w(0x67FF, 0xAA); snap("w67ff_alias_reg7");
        w(0x67F8, 0xBB); snap("w67f8_alias_reg0");
        w(0x6800, 0x55); snap("w6800_cartbw_wram");
        w(0x6FFF, 0xAA); snap("w6fff_cartbw_wram");
        w(0x7000, 0x77); snap("w7000_default");
        w(0x8000, 0x77); snap("w8000_default");
        w(0xFFFF, 0x77); snap("wffff_default");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::KS7012:
        // UNIF KS7012: $E0A0 write reg=0, $EE36 write reg=1 (other addresses
        // in $8000-$FFFF hit the handler but do nothing); Reset sets reg=~0.
        w(0xE0A0, 0x00); snap("we0a0_reg0");
        w(0xEE36, 0x00); snap("wee36_reg1");
        w(0xE0A0, 0xFF); snap("we0a0_ff_reg0");
        w(0xEE36, 0xFF); snap("wee36_ff_reg1");
        w(0xE0A1, 0x00); snap("we0a1_nocase");
        w(0xEE37, 0x00); snap("wee37_nocase");
        w(0x8000, 0x00); snap("w8000_nocase");
        w(0xFFFF, 0x00); snap("wffff_nocase");
        w(0xE0A0, 0x00); snap("we0a0_before_reset");
        d.reset(); snap("reset1_reg_ff");
        w(0xEE36, 0x00); snap("wee36_after_reset");
        w(0xE0A0, 0x00); snap("we0a0_after_reset");
        d.reset(); snap("reset2_reg_ff");
        w(0x6000, 0x55); snap("w6000_cartbw");
        w(0x7FFF, 0xAA); snap("w7fff_cartbw");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }
    return steps;
}

}  // namespace mapper_b3a_anchor_probe

#endif  // FCEUX11_MAPPER_B3A_ANCHOR_PROBE_H
