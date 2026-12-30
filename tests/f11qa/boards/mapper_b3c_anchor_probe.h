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
// mapper_b3c_anchor_probe.h -- legacy anchor probe for P3 batch-3 worker C.
//
// Scope (legacy source tree at HEAD 23c226c):
//   origH06: ks7037.cpp (UNIF-only KS7037 / LH10 -> two Init symbols)
//   origH07: pec-586.cpp (iNES 257; 4 MiB PRG fixture + 512 KiB PRG branch)
//   origH08: 190.cpp (iNES 190)
//   origH09: 32.cpp (iNES 32)
//   origH10: 186.cpp (iNES 186)
//
// Every scenario drives ONE legacy board through its public Init symbol the
// way the loader does: setup bus -> Init -> Power -> fixed writes/reads ->
// state restore -> savestate chunks.  Each scenario runs in its own fresh
// child process (the test binary re-executes itself with --scenario), so
// legacy file-scope statics can never leak across boards.  The UNIF-only
// KS7037 / LH10 entries are driven by calling their legacy Init symbols
// directly; no .unf fixture is created.
//
// One snapshot line records (no spaces, tokens separated by ';'):
//   p=  20 CPU 2 KiB pages $6000-$FFFF as "<chip2hex>:<off6hex>" where chip
//       is the PRG chip the page pointer lands in (00 / 01 / 10 for the
//       board WRAM chip) and off is the byte offset inside that chip, or
//       "----" when the page is null / outside every registered chip.
//   c=  8 PPU 1 KiB pages $0000-$1FFF as "<chip2hex>:<off6hex>".
//   m=  the 4 nametable pages as 0/1/x plus PPUNTARAM.
//   cr= CHRram[0..1] flags (hex).
//   i=  FCEU_IQEXT line level (none of these boards drives IRQ).
//   r=  bytes read through the installed read handlers at the board's stable
//       read list ("--" when no handler is installed).
//   h=  (pec-586 scenarios only) PEC586Hack global after the last write.
//   rv= (explicit read steps only) the byte returned by that read.
//   k=  (state steps only) the board's AddExState records in registration
//       order, parsed out of the V2 savestate's type-0x10 chunk:
//       tag:len:payload for payloads <= 64 bytes, tag:len:fnv1a64:head16:
//       tail16 for larger ones.  "NONE" when the board registers nothing.
//
// The init step records power/reset/restore flags plus the handler pointer
// equivalence classes over the fixed hook_addrs list ('-' for null, distinct
// handlers get letters in first-appearance order).  The power_hooks step
// records the same classes after Power installed the board windows.
//
// Fixture fill (per the P3-3A dispatch):
//   PRG 4 MiB (512 KiB for the 257_512k scenario), 2 KiB page byte pattern
//   (((i >> 11) & 0xFF) ^ 0x60);
//   CHR 2 MiB, 1 KiB page byte pattern (((i >> 10) & 0xFF) ^ 0xA5).
// The PRG size matters for pec-586: Sync()/Power() branch on
// PRGsize[0] == 512 * 1024.

#ifndef FCEUX11_MAPPER_B3C_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_B3C_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore / PEC586Hack
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper*_Init (32 / 186 / 190 / UNLPEC586Init)
#include "unif.h"      // UNLKS7037_Init / LH10_Init / UNLPEC586Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook* / NTARAM / vnapage / PPUNTARAM

namespace mapper_b3c_anchor_probe {

struct Step {
    std::string label;
    std::string snapshot;
};

/// One expected savestate record: tag (registered desc, NUL-padded to 4)
/// and exposed length.
struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

enum class BoardKind {
    KS7037, LH10, M190, M32, M186, PEC586, PEC586_512K
};

struct ScenarioDef {
    const char* name;
    const char* family;      // "origH06" .. "origH10"
    BoardKind   kind;
    uint32_t    prg_size;    // mapped PRG chip 0 size
};

inline const std::vector<ScenarioDef>& scenarios() {
    static const std::vector<ScenarioDef> k = {
        // origH06 (ks7037.cpp, UNIF-only KS7037 / LH10)
        {"KS7037",    "origH06", BoardKind::KS7037,      4u * 1024u * 1024u},
        {"LH10",      "origH06", BoardKind::LH10,        4u * 1024u * 1024u},
        // origH07 (pec-586.cpp, iNES 257)
        {"257",       "origH07", BoardKind::PEC586,      4u * 1024u * 1024u},
        {"257_512k",  "origH07", BoardKind::PEC586_512K, 512u * 1024u},
        // origH08 (190.cpp, iNES 190)
        {"190",       "origH08", BoardKind::M190,        4u * 1024u * 1024u},
        // origH09 (32.cpp, iNES 32)
        {"32",        "origH09", BoardKind::M32,         4u * 1024u * 1024u},
        // origH10 (186.cpp, iNES 186)
        {"186",       "origH10", BoardKind::M186,        4u * 1024u * 1024u},
    };
    return k;
}

inline uint32_t board_number(BoardKind kind) {
    switch (kind) {
    case BoardKind::M190:        return 190;
    case BoardKind::M32:         return 32;
    case BoardKind::M186:        return 186;
    case BoardKind::PEC586:
    case BoardKind::PEC586_512K: return 257;
    default:                     return 0;   // UNIF-only board
    }
}

inline bool is_pec586(BoardKind kind) {
    return kind == BoardKind::PEC586 || kind == BoardKind::PEC586_512K;
}

/// The AddExState records of one board, in legacy registration order.
inline const std::vector<ChunkSpec>& state_chunks(BoardKind kind) {
    static const std::vector<ChunkSpec> kNone = {};
    static const std::vector<ChunkSpec> kKs7037 = {{"WRAM", 8192}, {"CMD", 1}, {"REGS", 8}};
    static const std::vector<ChunkSpec> kM190   = {{"PRGR", 1}, {"CHRR", 4}, {"WRAM", 8192}};
    static const std::vector<ChunkSpec> kM32    = {{"WRAM", 8192}, {"PREG", 4}, {"CREG", 8}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kM186   = {{"WRAM", 32768}, {"DREG", 4}, {"SWRM", 3072}};
    static const std::vector<ChunkSpec> kPec586 = {{"WRAM", 8192}, {"REG", 2}, {"LNT", 4}};
    switch (kind) {
    case BoardKind::KS7037:
    case BoardKind::LH10:        return kKs7037;
    case BoardKind::M190:        return kM190;
    case BoardKind::M32:         return kM32;
    case BoardKind::M186:        return kM186;
    case BoardKind::PEC586:
    case BoardKind::PEC586_512K: return kPec586;
    }
    return kNone;
}

/// Read-back addresses sampled through the installed read handlers.  Every
/// address here is side-effect free.
inline const std::vector<uint32_t>& read_addrs(BoardKind kind) {
    static const std::vector<uint32_t> kKs7037  = {0x6000, 0x7000, 0x8000, 0xA000,
                                                   0xB000, 0xC000, 0xE000, 0xFFFF};
    static const std::vector<uint32_t> kLH10    = {0x6000, 0x8000, 0xA000, 0xC000,
                                                   0xE000, 0xFFFF};
    static const std::vector<uint32_t> kPec586  = {0x5000, 0x6000, 0x8000, 0xA000,
                                                   0xC000, 0xFFFF};
    static const std::vector<uint32_t> kPec512  = {0x5000, 0x6000, 0x8000, 0x9FFF,
                                                   0xA000, 0xC000, 0xFFFF};
    static const std::vector<uint32_t> kM190    = {0x6000, 0x8000, 0xC000, 0xFFFF};
    static const std::vector<uint32_t> kM32     = {0x6000, 0x8000, 0xA000, 0xC000,
                                                   0xE000, 0xFFFF};
    static const std::vector<uint32_t> kM186    = {0x4200, 0x4202, 0x4204, 0x4400,
                                                   0x4FFF, 0x6000, 0x8000, 0xC000, 0xFFFF};
    switch (kind) {
    case BoardKind::KS7037:      return kKs7037;
    case BoardKind::LH10:        return kLH10;
    case BoardKind::PEC586:      return kPec586;
    case BoardKind::PEC586_512K: return kPec512;
    case BoardKind::M190:        return kM190;
    case BoardKind::M32:         return kM32;
    case BoardKind::M186:        return kM186;
    }
    return kM190;
}

inline const uint32_t* hook_addrs(size_t& n) {
    static const uint32_t kAddrs[] = {
        0x41FF, 0x4200, 0x4203, 0x43FF, 0x4400, 0x4FFF,
        0x5000, 0x5001, 0x5100, 0x5400, 0x5800, 0x5FFF,
        0x6000, 0x6800, 0x7000, 0x7FFF,
        0x8000, 0x8001, 0x8FFF, 0x9000, 0x9001, 0x9FFF,
        0xA000, 0xA001, 0xAFFF, 0xB000, 0xBFFF,
        0xC000, 0xC001, 0xD000, 0xDFFF,
        0xE000, 0xE001, 0xF000, 0xFFFF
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

inline std::string hex_digits(uint32_t v, int n) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(static_cast<size_t>(n), '0');
    for (int i = n - 1; i >= 0; --i) {
        out[static_cast<size_t>(i)] = kDigits[v & 0x0F];
        v >>= 4;
    }
    return out;
}

inline std::string hex6(uint32_t v) { return hex_digits(v, 6); }
inline std::string hex2(uint32_t v) { return hex_digits(v, 2); }

inline uint32_t le32(const uint8_t* p) {
    return static_cast<uint32_t>(p[0]) |
           (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) |
           (static_cast<uint32_t>(p[3]) << 24);
}

inline uint64_t fnv1a64(const uint8_t* p, size_t n) {
    uint64_t h = 14695981039346656037ULL;
    for (size_t i = 0; i < n; ++i) {
        h ^= static_cast<uint64_t>(p[i]);
        h *= 1099511628211ULL;
    }
    return h;
}

/// Drives one board through its public entry points.
class Driver {
public:
    static constexpr size_t kChrSize = 2 * 1024 * 1024;   // 2048 x 1 KiB pages

    Driver(BoardKind kind, uint32_t prg_size)
        : kind_(kind) {
        prg0_.resize(prg_size, 0);
        for (size_t i = 0; i < prg0_.size(); ++i) {
            prg0_[i] = static_cast<uint8_t>(((i >> 11) & 0xFF) ^ 0x60);
        }
        chr_.resize(kChrSize, 0);
        for (size_t i = 0; i < chr_.size(); ++i) {
            chr_[i] = static_cast<uint8_t>(((i >> 10) & 0xFF) ^ 0xA5);
        }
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
        fceu11::cpu_instance().set_map_irq_hook(nullptr);

        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_number(kind_);
        info.mirror = 0;
        info.battery = 0;
        switch (kind_) {
        case BoardKind::KS7037:      UNLKS7037_Init(&info); break;
        case BoardKind::LH10:        LH10_Init(&info); break;
        case BoardKind::PEC586:
        case BoardKind::PEC586_512K: UNLPEC586Init(&info); break;
        case BoardKind::M190:        Mapper190_Init(&info); break;
        case BoardKind::M32:         Mapper32_Init(&info); break;
        case BoardKind::M186:        Mapper186_Init(&info); break;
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

    void set_db(uint8_t v) {
        fceu11::cpu_instance().set_db(v);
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

    std::string snapshot(bool with_chunks = false) const {
        std::string out;
        out.reserve(384);
        out += "p=";
        for (int i = 12; i < 32; ++i) {
            if (i != 12) out += ',';
            append_prg_page(out, i);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {
            if (i != 0) out += ',';
            append_chr_page(out, i);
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
        if (is_pec586(kind_)) {
            out += ";h=";
            out += PEC586Hack ? '1' : '0';
        }
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
        }
        return out;
    }

private:
    void append_prg_page(std::string& out, int i) const {
        uint8_t* page = fceu11::g_bus.page()[i];
        const uint8_t* p = page ? page + (static_cast<uint32_t>(i) << 11) : nullptr;
        if (p) {
            for (uint32_t c = 0; c < 32; ++c) {
                uint8_t* base = fceu11::g_bus.prg_ptr()[c];
                const uint32_t sz = fceu11::g_bus.prg_size()[c];
                if (base && sz && p >= base && p < base + sz) {
                    out += hex2(c);
                    out += ':';
                    out += hex6(static_cast<uint32_t>(p - base));
                    return;
                }
            }
        }
        out += "----";
    }

    void append_chr_page(std::string& out, int i) const {
        uint8_t* vp = fceu11::g_bus.vpage()[i];
        const uint8_t* p = vp ? vp + (static_cast<uint32_t>(i) << 10) : nullptr;
        if (p) {
            for (uint32_t c = 0; c < 32; ++c) {
                uint8_t* base = fceu11::g_bus.chr_ptr()[c];
                const uint32_t sz = fceu11::g_bus.chr_size()[c];
                if (base && sz && p >= base && p < base + sz) {
                    out += hex2(c);
                    out += ':';
                    out += hex6(static_cast<uint32_t>(p - base));
                    return;
                }
            }
        }
        out += "----";
    }

    /// The full V2 savestate (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// Extract one chunk's data from a V2 (FCEU11ST) savestate buffer.
    static bool extract_v2_chunk(const std::vector<uint8_t>& st, uint8_t type,
                                 std::vector<uint8_t>& out) {
        if (st.size() < 24 || std::memcmp(st.data(), "FCEU11ST", 8) != 0) return false;
        const uint32_t flags = le32(&st[20]);
        if (flags & 1u) return false;  // level 0 must be uncompressed
        const uint32_t count = le32(&st[12]);
        size_t pos = 24;
        for (uint32_t i = 0; i < count; ++i) {
            if (pos + 9 > st.size()) return false;
            const uint8_t t = st[pos];
            const uint32_t sz = le32(&st[pos + 1]);
            if (pos + 9 + sz > st.size()) return false;
            if (t == type) {
                out.assign(st.begin() + static_cast<std::ptrdiff_t>(pos + 9),
                           st.begin() + static_cast<std::ptrdiff_t>(pos + 9 + sz));
                return true;
            }
            pos += 9 + sz;
        }
        return false;
    }

    /// The board's AddExState records, in registration order.
    std::string chunk_summary() const {
        const std::vector<ChunkSpec>& specs = state_chunks(kind_);
        if (specs.empty()) return "NONE";
        const std::vector<uint8_t> st = save_state();
        std::vector<uint8_t> sf;
        if (!extract_v2_chunk(st, 0x10, sf)) return "NOCHUNK";
        std::string out;
        size_t pos = 0;
        for (const ChunkSpec& spec : specs) {
            bool found = false;
            if (pos + 8 <= sf.size()) {
                const uint8_t* tag = &sf[pos];
                const uint32_t len = le32(&sf[pos + 4]);
                const size_t tlen = std::strlen(spec.tag);
                bool tag_ok = false;
                if (tlen >= 4) {
                    tag_ok = std::memcmp(tag, spec.tag, 4) == 0;
                } else {
                    // Short tags (pec-586's "LNT"): AddExState allocates
                    // strlen+1 bytes but SubWrite always writes 4, so the
                    // 4th byte is heap garbage; only match the meaningful
                    // prefix + NUL.
                    tag_ok = std::memcmp(tag, spec.tag, tlen) == 0 && tag[tlen] == 0;
                }
                if (tag_ok && len == spec.len && pos + 8 + len <= sf.size()) {
                    if (!out.empty()) out += ',';
                    out += spec.tag;
                    out += ':';
                    out += std::to_string(len);
                    out += ':';
                    const uint8_t* d = &sf[pos + 8];
                    if (len <= 64) {
                        for (uint32_t j = 0; j < len; ++j) out += hex_byte(d[j]);
                    } else {
                        char h[32];
                        std::snprintf(h, sizeof(h), "%016llx",
                                      static_cast<unsigned long long>(fnv1a64(d, len)));
                        out += h;
                        out += ':';
                        for (int j = 0; j < 16; ++j) out += hex_byte(d[j]);
                        out += ':';
                        for (int j = 0; j < 16; ++j) out += hex_byte(d[len - 16 + j]);
                    }
                    pos += 8 + len;
                    found = true;
                }
            }
            if (!found) {
                if (!out.empty()) out += ',';
                out += spec.tag;
                out += ":MISS";
            }
        }
        return out;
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

    BoardKind kind_;
    std::vector<uint8_t> prg0_;
    std::vector<uint8_t> chr_;
    CartInfo info_{};
    bool has_info_ = false;
};

/// The fixed write / reset / state sequence over one board's behaviour.
inline std::vector<Step> drive(const ScenarioDef& sc) {
    std::vector<Step> steps;
    Driver d(sc.kind, sc.prg_size);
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
    case BoardKind::KS7037:
        // UNIF "KS7037" (UNLKS7037_Init / SyncKS7037):
        //   $8000-$9FFF cmd/reg write window (A & 0xE001), $C000-$FFFF also
        //   routed to UNLKS7037Write but A & 0xE001 never hits a case there.
        //   $6000-$7FFF and $A000-$BFFF are CartBW (WRAM only where mapped
        //   as RAM: $6000 page = WRAM bank 0, $B000 page = WRAM bank 1).
        w(0x8000, 0x03); snap("w8000_cmd3");
        w(0x8001, 0x05); snap("w8001_reg3_05_mirror");
        w(0x9000, 0x02); snap("w9000_alias_cmd2");
        w(0x9001, 0x01); snap("w9001_alias_reg2_01");
        w(0x8000, 0x04); w(0x8001, 0x01); snap("w8001_reg4_01");
        w(0x8000, 0x05); w(0x8001, 0x00); snap("w8001_reg5_00");
        w(0x8000, 0x06); w(0x8001, 0x15); snap("w8001_reg6_15_prg8");
        w(0x8000, 0x07); w(0x8001, 0xFC); snap("w8001_reg7_fc_prg8");
        w(0x8000, 0x0F); snap("w8000_cmd_mask_07");
        w(0x8001, 0xFE); snap("w8001_reg7_fe");
        w(0x8000, 0x06); w(0x9FFF, 0x22); snap("w9fff_alias_reg6_22");
        w(0x8000, 0x00); w(0x8001, 0x77); snap("w8001_reg0_77");
        w(0x8000, 0x01); w(0x8001, 0x88); snap("w8001_reg1_88");
        w(0xA000, 0x11); snap("wa000_cartbw_prg_noop");
        w(0xB000, 0x22); snap("wb000_cartbw_wram_22");
        w(0x6000, 0x33); snap("w6000_cartbw_wram_33");
        w(0x7000, 0x44); snap("w7000_cartbw_prg_noop");
        w(0x7FFF, 0x77); snap("w7fff_cartbw_prg_noop");
        w(0xC000, 0x55); snap("wc000_write_noop");
        w(0xFFFF, 0x66); snap("wffff_write_noop");
        rd("rd_6000", 0x6000);
        rd("rd_8000", 0x8000);
        rd("rd_b000", 0xB000);
        rd("rd_c000", 0xC000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::LH10:
        // UNIF "LH10" (LH10_Init / SyncLH10):
        //   write windows: $8000-$BFFF and $E000-$FFFF UNLKS7037Write (only
        //   $8000-$9FFF hits a case), $8000-$BFFF/$E000-$FFFF no-op outside
        //   $8000-$9FFF, $C000-$DFFF CartBW into the 8 KiB WRAM, and NO
        //   write handler at $6000-$7FFF at all.
        w(0x8000, 0x06); snap("w8000_cmd6");
        w(0x8001, 0x21); snap("w8001_reg6_21_prg8");
        w(0x8000, 0x07); w(0x8001, 0x42); snap("w8001_reg7_42_prg8");
        w(0x9000, 0x02); w(0x9001, 0x03); snap("w9001_alias_reg2_03");
        w(0x8000, 0x0F); snap("w8000_cmd_mask_07");
        w(0x8001, 0xFF); snap("w8001_reg7_ff");
        w(0x8000, 0x00); w(0x8001, 0x11); snap("w8001_reg0_11");
        w(0x8000, 0x01); w(0x8001, 0x22); snap("w8001_reg1_22");
        w(0x8000, 0x02); w(0x8001, 0x33); snap("w8001_reg2_33");
        w(0x8000, 0x03); w(0x8001, 0x44); snap("w8001_reg3_44");
        w(0x8000, 0x04); w(0x8001, 0x55); snap("w8001_reg4_55");
        w(0x8000, 0x05); w(0x8001, 0x66); snap("w8001_reg5_66");
        w(0x8000, 0x06); w(0x8001, 0x77); snap("w8001_reg6_77");
        w(0x8000, 0x07); w(0x8001, 0x88); snap("w8001_reg7_88");
        w(0xA000, 0x12); snap("wa000_write_noop");
        w(0xC000, 0x5A); snap("wc000_cartbw_wram_5a");
        w(0xDFFF, 0xA5); snap("wdfff_cartbw_wram_a5");
        w(0xE000, 0x34); snap("we000_write_noop");
        w(0xFFFF, 0x56); snap("wffff_write_noop");
        w(0x7000, 0x78); snap("w7000_no_write_handler");
        rd("rd_6000", 0x6000);
        rd("rd_8000", 0x8000);
        rd("rd_a000", 0xA000);
        rd("rd_c000", 0xC000);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::PEC586: {
        // iNES 257 (4 MiB PRG fixture -> the PRGsize[0] != 512K branch of
        // Sync/Power: bs_tbl mapping, CartBR at $8000-$FFFF, no ReadHi).
        // reg index = (A & 0x700) >> 8 on writes in $5000-$5FFF.
        w(0x5000, 0x05); snap("w5000_reg0_05");
        w(0x5000, 0x10); snap("w5000_reg0_10");
        w(0x5000, 0x2F); snap("w5000_reg0_2f");
        w(0x5000, 0x40); snap("w5000_reg0_40");
        w(0x5000, 0x6C); snap("w5000_reg0_6c");
        w(0x5000, 0x7F); snap("w5000_reg0_7f");
        w(0x5000, 0x80); snap("w5000_reg0_80_hack1");
        w(0x5000, 0xFF); snap("w5000_reg0_ff_hack1");
        w(0x5100, 0xAB); snap("w5100_reg1_ab");
        w(0x5200, 0x12); snap("w5200_reg2_12");
        w(0x5300, 0x34); snap("w5300_reg3_34");
        w(0x5400, 0x00); snap("w5400_reg4_00");
        rd("rd_5000_reg4_00", 0x5000);
        w(0x5400, 0x10); snap("w5400_reg4_10");
        rd("rd_5000_reg4_10", 0x5000);
        w(0x5400, 0x70); snap("w5400_reg4_70");
        rd("rd_5000_reg4_70", 0x5000);
        w(0x5400, 0x80); snap("w5400_reg4_80");
        rd("rd_5000_reg4_80", 0x5000);
        w(0x5400, 0xF0); snap("w5400_reg4_f0");
        rd("rd_5000_reg4_f0", 0x5000);
        w(0x5400, 0xFF); snap("w5400_reg4_ff");
        rd("rd_5000_reg4_ff", 0x5000);
        d.set_db(0x28);
        rd("rd_5000_db28_reg4_ff", 0x5000);
        snap("db28");
        w(0x5500, 0x55); snap("w5500_reg5_55");
        w(0x5600, 0x66); snap("w5600_reg6_66");
        w(0x5700, 0x77); snap("w5700_reg7_77");
        w(0x5800, 0x07); snap("w5800_alias_reg0_07");
        w(0x5900, 0x99); snap("w5900_alias_reg1_99");
        w(0x5FFF, 0x22); snap("w5fff_alias_reg7_22");
        w(0x4FFF, 0xEE); snap("w4fff_outside");
        w(0x6000, 0x5A); snap("w6000_cartbw_wram");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }

    case BoardKind::PEC586_512K: {
        // iNES 257 with a 512 KiB PRG chip: Power sets reg[0] = 0x00 and
        // installs UNLPEC586ReadHi at $8000-$FFFF.  Sync 512K branch:
        //   reg0 & 0x10 -> setprg32(0x8000, reg0 & 7)
        //   else reg0 & 0x40 -> setprg8(0x8000, (reg0&0x0F)|0x20|((reg0&0x20)>>1))
        //   (reg0 & 0x18) == 0x18 -> mirror H else mirror V
        w(0x5000, 0x01); snap("w5000_reg0_01_nomap");
        w(0x5000, 0x10); snap("w5000_reg0_10_prg32_0");
        w(0x5000, 0x17); snap("w5000_reg0_17_prg32_7");
        rd("rd_8000_reg0_17", 0x8000);
        rd("rd_9fff_reg0_17", 0x9FFF);
        rd("rd_a000_reg0_17", 0xA000);
        rd("rd_ffff_reg0_17", 0xFFFF);
        w(0x5000, 0x40); snap("w5000_reg0_40_prg8_20");
        rd("rd_8000_reg0_40", 0x8000);
        rd("rd_9fff_reg0_40", 0x9FFF);
        rd("rd_a000_reg0_40", 0xA000);
        rd("rd_ffff_reg0_40", 0xFFFF);
        w(0x5000, 0x60); snap("w5000_reg0_60_prg8_30");
        w(0x5000, 0x80); snap("w5000_reg0_80_hack1");
        w(0x5000, 0x18); snap("w5000_reg0_18_mirror_h_prg32_0");
        w(0x5000, 0x58); snap("w5000_reg0_58_mirror_h_prg32_0");
        w(0x5000, 0x2F); snap("w5000_reg0_2f_mirror_v");
        w(0x5100, 0xAB); snap("w5100_reg1_ab");
        w(0x5400, 0x80); snap("w5400_reg4_80");
        rd("rd_5000_reg4_80", 0x5000);
        w(0x5400, 0xF0); snap("w5400_reg4_f0");
        rd("rd_5000_reg4_f0", 0x5000);
        d.set_db(0x28);
        rd("rd_5000_db28_reg4_f0", 0x5000);
        snap("db28");
        w(0x6000, 0x5A); snap("w6000_cartbw_wram");
        w(0x5800, 0x03); snap("w5800_alias_reg0_03");
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }

    case BoardKind::M190:
        // iNES 190 (Mapper190_Init / Mapper190_Power):
        //   $8000-$8FFF prgr = V & 7; $C000-$DFFF prgr = 8 | (V & 7);
        //   $A000-$BFFF chrr[A & 3] = V & 63; $9000-$9FFF and $E000-$FFFF
        //   have no write handler; $6000-$7FFF CartBW into the 8 KiB WRAM.
        w(0x8000, 0x03); snap("w8000_prgr3");
        w(0x8FFF, 0x05); snap("w8fff_alias_prgr5");
        w(0x9000, 0x77); snap("w9000_outside");
        w(0xC000, 0x02); snap("wc000_prgr10");
        w(0xDFFF, 0xFF); snap("wdfff_prgr15");
        w(0xA000, 0x11); snap("wa000_chrr0_11");
        w(0xA001, 0x22); snap("wa001_chrr1_22");
        w(0xA002, 0x33); snap("wa002_chrr2_33");
        w(0xA003, 0x44); snap("wa003_chrr3_44");
        w(0xA3FF, 0xFF); snap("wa3ff_chrr3_3f");
        w(0xB000, 0x40); snap("wb000_chrr0_00");
        w(0xA800, 0x7F); snap("wa800_chrr0_3f");
        w(0xABFF, 0x01); snap("wabff_chrr3_01");
        w(0xE000, 0x99); snap("we000_outside");
        w(0x6000, 0x5A); snap("w6000_wram_5a");
        w(0x7FFF, 0xA5); snap("w7fff_wram_a5");
        rd("rd_6000", 0x6000);
        rd("rd_8000", 0x8000);
        rd("rd_c000", 0xC000);
        rd("rd_ffff", 0xFFFF);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M32:
        // iNES 32 (Mapper32_Init / M32Power):
        //   $8000-$8FFF preg[0]; $9000-$9FFF mirr; $A000-$AFFF preg[1];
        //   $9000-$BFFF -> $B000-$BFFF creg[A & 7]; $C000-$FFFF no write.
        //   mirr bit 0 flips the hard mirror, bit 1 swaps the $8000/$C000
        //   PRG windows (0x8000 ^ 0x4000).
        w(0x8000, 0x03); snap("w8000_preg0_03");
        w(0x8FFF, 0x05); snap("w8fff_alias_preg0_05");
        w(0x9000, 0x00); snap("w9000_mirr_00");
        w(0x9000, 0x01); snap("w9000_mirr_01");
        w(0x9000, 0x02); snap("w9000_mirr_02_swap");
        w(0x9000, 0x03); snap("w9000_mirr_03_swap_h");
        w(0x9000, 0xFE); snap("w9000_mirr_fe");
        w(0x9000, 0xFF); snap("w9000_mirr_ff");
        w(0x9FFF, 0x02); snap("w9fff_alias_mirr_02");
        w(0xA000, 0x07); snap("wa000_preg1_07");
        w(0xAFFF, 0xFF); snap("wafff_preg1_ff");
        w(0xB000, 0x11); snap("wb000_creg0_11");
        w(0xB001, 0x22); snap("wb001_creg1_22");
        w(0xB002, 0x33); snap("wb002_creg2_33");
        w(0xB003, 0x44); snap("wb003_creg3_44");
        w(0xB004, 0x55); snap("wb004_creg4_55");
        w(0xB005, 0x66); snap("wb005_creg5_66");
        w(0xB006, 0x77); snap("wb006_creg6_77");
        w(0xB007, 0x88); snap("wb007_creg7_88");
        w(0xB008, 0x99); snap("wb008_alias_creg0_99");
        w(0xBFFF, 0xAA); snap("wbfff_alias_creg7_aa");
        w(0xC000, 0x55); snap("wc000_outside");
        w(0x7000, 0x5A); snap("w7000_wram_5a");
        rd("rd_6000", 0x6000);
        rd("rd_8000", 0x8000);
        rd("rd_a000", 0xA000);
        rd("rd_c000", 0xC000);
        rd("rd_e000", 0xE000);
        rd("rd_ffff", 0xFFFF);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;

    case BoardKind::M186:
        // iNES 186 (Mapper186_Init / M186Power):
        //   $4200-$43FF M186Write -> regs[A & 3] = V (all addresses in the
        //   window satisfy A & 0x4203); $4400-$4FFF SWRAM[A - 0x4400];
        //   $6000-$FFFF CartBW (WRAM only where mapped as RAM);
        //   Sync maps WRAM bank (regs[0] >> 6), setprg16(0x8000, regs[1]),
        //   setprg16(0xC000, 0).  Power does regs[0..2] = regs[3] (legacy
        //   typo, clears 0..2 from the stale regs[3], not from zero).
        w(0x4200, 0x80); snap("w4200_regs0_80_wrambank2");
        w(0x4200, 0xFF); snap("w4200_regs0_ff_wrambank3");
        w(0x4200, 0x3F); snap("w4200_regs0_3f_wrambank0");
        w(0x4201, 0x05); snap("w4201_regs1_05_prg16");
        w(0x4201, 0xFF); snap("w4201_regs1_ff_prg16");
        w(0x4202, 0x33); snap("w4202_regs2_33");
        w(0x4203, 0x07); snap("w4203_regs3_07");
        w(0x4204, 0x11); snap("w4204_alias_regs0_11");
        w(0x43FF, 0x44); snap("w43ff_alias_regs3_44");
        w(0x43FD, 0x09); snap("w43fd_alias_regs1_09");
        w(0x4400, 0x5A); snap("w4400_swram0_5a");
        w(0x4401, 0x3C); snap("w4401_swram1_3c");
        w(0x4FFF, 0xA5); snap("w4fff_swramfff_a5");
        rd("rd_4200", 0x4200);
        rd("rd_4201", 0x4201);
        rd("rd_4202", 0x4202);
        rd("rd_4203", 0x4203);
        rd("rd_4204", 0x4204);
        rd("rd_43ff", 0x43FF);
        rd("rd_4400", 0x4400);
        rd("rd_4fff", 0x4FFF);
        w(0x4202, 0x12); snap("w4202_regs2_12");
        w(0x43FF, 0x03); snap("w43ff_regs3_03");
        w(0x4400, 0x77); snap("w4400_swram0_77");
        w(0x5FFF, 0x99); snap("w5fff_outside");
        w(0x6000, 0x5A); snap("w6000_cartbw_wram_5a");
        rd("rd_6000", 0x6000);
        rd("rd_8000", 0x8000);
        rd("rd_c000", 0xC000);
        rd("rd_ffff", 0xFFFF);
        snap("state_writes", true);
        restore("restore");
        snap("state_after", true);
        break;
    }
    return steps;
}

}  // namespace mapper_b3c_anchor_probe

#endif  // FCEUX11_MAPPER_B3C_ANCHOR_PROBE_H
