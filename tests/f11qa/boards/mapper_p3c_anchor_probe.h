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
// mapper_p3c_anchor_probe.h -- P3 batch 2 worker C anchor probe.
//
// Stable keys (origFxx) and their current generator family numbers:
//   origF19 (F16): 181.cpp / 185.cpp (iNES 181, 185) + UNIF 13in1JY110
//   origF20 (F17): 77.cpp (iNES 77) + UNIF Ghostbusters63in1
//   origF21 (F18): 103.cpp (iNES 103) + UNIF KS7030
//   origF40 (F37): 222.cpp (iNES 222)
//   origF41 (F38): 471.cpp (iNES 471)
//
// The probe drives one legacy board through its public Init symbol the way
// the loader does (ResetCartMapping -> SetupCartPRGMapping/CHRMapping ->
// Init -> Power/Reset -> fixed CPU writes -> HBlank hook -> GameStateRestore
// -> FCEUSS_SaveMS) and records the resulting machine-visible state in one
// compact text line per step.  Every input is a public engine entry point, so
// the same fixture stays valid after the board moves to the Rust backend.
//
// What one snapshot records:
//   p=  20 CPU 2 KiB pages $6000-$FFFF: pNNNN = probe PRG page index,
//       wNNNN = chip 0x10 PRG (gmalloc WRAM/CROM) 2 KiB page index,
//       ---- = unmapped / not pointing into a probe buffer;
//   pv= the byte at the start of each of those CPU pages (-- when unmapped);
//   c=  8 PPU 1 KiB pages $0000-$1FFF: uNNNN = probe CHR page index,
//       cXXXX = chip 0x10 CHR (gmalloc DummyCHR/CHRRAM) raw offset,
//       ---- = unmapped / not pointing into a probe buffer;
//   cv= the first two bytes at the start of each PPU page (-- when unmapped);
//   m=  4 nametable pages (0/1/x) + PPUNTARAM + PPUCHRRAM;
//   i=  the FCEU_IQEXT line level;
//   r=  bytes read back through the installed read handlers at the fixed
//       kReads addresses (-- when the CPU page is null);
//   x=  chip 0x10 PRG mapping metadata size:ram:m2:m4:m8:m16:m32:has_ptr;
//   y=  chip 0x10 CHR mapping metadata size:ram:m1:m2:m4:m8:has_ptr;
//   k=  (state steps) the board's ex-state chunks in registration order:
//       small chunks as tag:len:hexpayload, large ones as
//       tag:len:fnv1a64:first16:last16.
//
// Board/UNIF scenarios run in separate child processes (the test binary
// re-executes itself with --child <variant index>), because the legacy
// boards keep file-scope statics.

#ifndef FCEUX11_MAPPER_P3C_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_P3C_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore / RAMInitOption
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper181_Init / Mapper185_Init / Mapper77_Init / Mapper103_Init / ...
#include "unif.h"      // BMC13in1JY110_Init / BMCGhostbusters63in1_Init / UNLKS7030_Init
#include "state.h"     // FCEUSS_SaveMS / ResetExState
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT / X6502_IRQEnd
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM / vnapage / PPUNTARAM / PPUCHRRAM

namespace mapper_p3c_probe {

/// One expected savestate chunk: tag (4 ASCII bytes) and exposed length.
struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

enum Variant {
    kMapper181 = 0,
    kMapper185,
    kUnif13in1JY110,
    kMapper77,
    kUnifGhostbusters63in1,
    kMapper103,
    kUnifKS7030,
    kMapper222,
    kMapper471,
    kVariantCount
};

inline const char* variant_name(int v) {
    switch (v) {
    case kMapper181: return "ines_181";
    case kMapper185: return "ines_185";
    case kUnif13in1JY110: return "unif_13in1JY110";
    case kMapper77: return "ines_77";
    case kUnifGhostbusters63in1: return "unif_Ghostbusters63in1";
    case kMapper103: return "ines_103";
    case kUnifKS7030: return "unif_KS7030";
    case kMapper222: return "ines_222";
    case kMapper471: return "ines_471";
    default: return "?";
    }
}

inline const char* variant_family(int v) {
    switch (v) {
    case kMapper181:
    case kMapper185:
    case kUnif13in1JY110: return "origF19";
    case kMapper77:
    case kUnifGhostbusters63in1: return "origF20";
    case kMapper103:
    case kUnifKS7030: return "origF21";
    case kMapper222: return "origF40";
    case kMapper471: return "origF41";
    default: return "?";
    }
}

inline const char* family_current_number(const char* family) {
    if (std::strcmp(family, "origF19") == 0) return "F16";
    if (std::strcmp(family, "origF20") == 0) return "F17";
    if (std::strcmp(family, "origF21") == 0) return "F18";
    if (std::strcmp(family, "origF40") == 0) return "F37";
    if (std::strcmp(family, "origF41") == 0) return "F38";
    return "?";
}

inline const std::vector<ChunkSpec>& state_chunks(int variant) {
    static const std::vector<ChunkSpec> k181_185 = {
        {"DREG", 1},
    };
    static const std::vector<ChunkSpec> k13in1 = {
        {"BNM", 1}, {"BMV", 1}, {"PRGB", 4},
    };
    static const std::vector<ChunkSpec> k77 = {
        {"CRAM", 6144}, {"LATC", 1},
    };
    static const std::vector<ChunkSpec> kGhost = {
        {"CROM", 8192}, {"REGS", 2}, {"BANK", 1},
    };
    static const std::vector<ChunkSpec> k103 = {
        {"WRAM", 16384}, {"REG0", 1}, {"REG1", 1}, {"REG2", 1},
    };
    static const std::vector<ChunkSpec> kKS = {
        {"WRAM", 8192}, {"REG0", 1}, {"REG1", 1},
    };
    static const std::vector<ChunkSpec> k222 = {
        {"IRQC", 1}, {"IRQA", 1}, {"PRG", 2}, {"CHR", 8}, {"MIRR", 1},
    };
    static const std::vector<ChunkSpec> k471 = {
        {"LATC", 4},
    };
    switch (variant) {
    case kMapper181:
    case kMapper185: return k181_185;
    case kUnif13in1JY110: return k13in1;
    case kMapper77: return k77;
    case kUnifGhostbusters63in1: return kGhost;
    case kMapper103: return k103;
    case kUnifKS7030: return kKS;
    case kMapper222: return k222;
    case kMapper471: return k471;
    default: return k181_185;
    }
}

inline std::string hex_byte(uint8_t v) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(2, '0');
    out[0] = kDigits[(v >> 4) & 0x0F];
    out[1] = kDigits[v & 0x0F];
    return out;
}

inline std::string hex4(uint32_t v) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(4, '0');
    out[0] = kDigits[(v >> 12) & 0x0F];
    out[1] = kDigits[(v >> 8) & 0x0F];
    out[2] = kDigits[(v >> 4) & 0x0F];
    out[3] = kDigits[v & 0x0F];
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

/// Drives one legacy board / UNIF Init through its public entry points.
class Driver {
public:
    static constexpr size_t kPrgSize = 2 * 1024 * 1024;   // 1024 x 2 KiB pages
    static constexpr size_t kChrSize = 2 * 1024 * 1024;   // 2048 x 1 KiB pages

    static constexpr int kReadCount = 21;
    static constexpr uint32_t kReads[kReadCount] = {
        0x6000, 0x6005, 0x6BFF, 0x6C00, 0x6FFF, 0x7000, 0x7FFF,
        0x8000, 0x9000, 0xA000, 0xB7FF, 0xB800, 0xBFFF, 0xC000,
        0xC800, 0xCC00, 0xD000, 0xD7FF, 0xD800, 0xE000, 0xFFFF,
    };

    static constexpr int kWindowCount = 21;
    static constexpr uint32_t kWindows[kWindowCount] = {
        0x6000, 0x6C00, 0x7000, 0x7FFF, 0x8000, 0x8FFF, 0x9000,
        0x9FFF, 0xA000, 0xB000, 0xB7FF, 0xB800, 0xC000, 0xD000,
        0xD7FF, 0xD800, 0xE000, 0xEFFF, 0xF000, 0xFFFF, 0x5000,
    };

    explicit Driver(int variant) : variant_(variant), prg_(kPrgSize, 0), chr_(kChrSize, 0) {
        for (size_t b = 0; b < kPrgSize / 0x2000; ++b) {
            std::memset(prg_.data() + b * 0x2000, static_cast<int>(b & 0xFF), 0x2000);
        }
        for (size_t p = 0; p < kChrSize / 0x0400; ++p) {
            uint8_t* q = chr_.data() + p * 0x0400;
            std::memset(q, 0xE7, 0x0400);
            q[0] = static_cast<uint8_t>(p & 0xFF);
            q[1] = static_cast<uint8_t>((p >> 8) & 0xFF);
        }
    }

    /// Prepare the bus the way the loader does before a board Init runs.
    /// Also clears every engine hook/cell baseline and resets the PRG/CHR
    /// handlers to the engine defaults so a missed install is visible.
    void setup_bus() {
        RAMInitOption = 0;
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        fceu11::cpu_instance().set_map_irq_hook(nullptr);
        fceu11::cpu_instance().set_scanline(0);
        fceu11::cpu_instance().native_layout().DB = 0;
        X6502_IRQEnd(FCEU_IQEXT);
        ResetExState(nullptr, nullptr);
        ResetCartMapping();
        SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
        SetReadHandler(0, 0xFFFF, nullptr);
        SetWriteHandler(0, 0xFFFF, nullptr);
        for (int i = 0; i < kWindowCount; ++i) {
            def_read_[i] = GetReadHandler(static_cast<int32>(kWindows[i]));
            def_write_[i] = GetWriteHandler(static_cast<int32>(kWindows[i]));
        }
    }

    /// The board's / UNIF name's public Init symbol (kept by the migration).
    void init_board() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mirror = 0;
        info.battery = 0;
        switch (variant_) {
        case kMapper181:
            info.mapper_number = 181;
            Mapper181_Init(&info);
            break;
        case kMapper185:
            info.mapper_number = 185;
            Mapper185_Init(&info);
            break;
        case kUnif13in1JY110:
            info.mapper_number = 0;
            BMC13in1JY110_Init(&info);
            break;
        case kMapper77:
            info.mapper_number = 77;
            Mapper77_Init(&info);
            break;
        case kUnifGhostbusters63in1:
            info.mapper_number = 0;
            BMCGhostbusters63in1_Init(&info);
            break;
        case kMapper103:
            info.mapper_number = 103;
            Mapper103_Init(&info);
            break;
        case kUnifKS7030:
            info.mapper_number = 0;
            UNLKS7030_Init(&info);
            break;
        case kMapper222:
            info.mapper_number = 222;
            Mapper222_Init(&info);
            break;
        case kMapper471:
            info.mapper_number = 471;
            Mapper471_Init(&info);
            break;
        default:
            break;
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

    /// A CPU write through the installed write handler at addr.
    void write(uint32_t addr, uint8_t value) {
        writefunc w = GetWriteHandler(static_cast<int32>(addr));
        if (w) w(addr, value);
    }

    /// A CPU read through the installed read handler at addr.
    uint8_t read(uint32_t addr) const {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    void hb() {
        if (GameHBIRQHook) GameHBIRQHook();
    }

    void set_scanline(int line) {
        fceu11::cpu_instance().set_scanline(line);
    }

    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    /// Directly corrupt the visible mapping (to observe StateRestore resync).
    void corrupt_mapping() {
        fceu11::g_bus.setprg8(0x6000, 0x07);
        fceu11::g_bus.setprg32(0x8000, 0x2A);
        fceu11::g_bus.setchr8(0x55);
        fceu11::g_bus.setmirror(0);
    }

    int irq_level() const {
        return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
    }

    /// Hook installation flags recorded right after Init.
    std::string hooks_flags() const {
        std::string out = "power=";
        out += (has_info_ && info_.Power) ? '1' : '0';
        out += ";reset=";
        out += (has_info_ && info_.Reset) ? '1' : '0';
        out += ";close=";
        out += (has_info_ && info_.Close) ? '1' : '0';
        out += ";restore=";
        out += GameStateRestore ? '1' : '0';
        out += ";cpu=";
        out += fceu11::cpu_instance().map_irq_hook() ? '1' : '0';
        out += ";hb=";
        out += GameHBIRQHook ? '1' : '0';
        out += ";hb2=";
        out += GameHBIRQHook2 ? '1' : '0';
        out += ";ppu=";
        out += PPU_hook ? '1' : '0';
        return out;
    }

    /// Which handler each probe window points at after Power:
    /// d = the pre-Init engine default, c = a board-installed handler, n = null.
    std::string window_summary() const {
        std::string out = "w=";
        for (int i = 0; i < kWindowCount; ++i) {
            writefunc w = GetWriteHandler(static_cast<int32>(kWindows[i]));
            if (!w) out += 'n';
            else if (w == def_write_[i]) out += 'd';
            else out += 'c';
        }
        out += ";r=";
        for (int i = 0; i < kWindowCount; ++i) {
            readfunc r = GetReadHandler(static_cast<int32>(kWindows[i]));
            if (!r) out += 'n';
            else if (r == def_read_[i]) out += 'd';
            else out += 'c';
        }
        return out;
    }

    /// The PPU 1 KiB page pointer start (VPage[i] + i*1024), matching the
    /// legacy setchr* pointer arithmetic.
    uint8_t* ppu_page(int i) const {
        uint8_t* vp = fceu11::g_bus.vpage()[i];
        if (!vp) return nullptr;
        return vp + (static_cast<uint32_t>(i) << 10);
    }

    void ppu_write(int page, int off, uint8_t value) {
        uint8_t* p = ppu_page(page);
        if (p) p[off] = value;
    }

    uint8_t ppu_read(int page, int off) const {
        uint8_t* p = ppu_page(page);
        return p ? p[off] : 0xEE;
    }

    /// The savestate bytes (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// The board's ex-state chunks in expected registration order.
    std::string chunk_summary() const {
        const std::vector<uint8_t> st = save_state();
        if (st.empty()) return "NOSTATE";
        std::string out;
        size_t pos = 0;
        for (const ChunkSpec& spec : state_chunks(variant_)) {
            bool found = false;
            for (size_t i = pos; i + 8 <= st.size(); ++i) {
                if (std::memcmp(&st[i], spec.tag, 4) != 0) continue;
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
                    char hbuf[32];
                    std::snprintf(hbuf, sizeof(hbuf), "%016llx",
                                  static_cast<unsigned long long>(fnv1a64(data, size)));
                    out += hbuf;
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

    /// One compact state line (see the header comment for the fields).
    std::string snapshot(bool with_chunks = false) const {
        std::string out;
        out.reserve(with_chunks ? 800 : 480);
        out += "p=";
        for (int i = 12; i < 32; ++i) {          // $6000-$FFFF
            if (i > 12) out += ',';
            out += prg_page_token(i);
        }
        out += ";pv=";
        for (int i = 12; i < 32; ++i) {
            if (i > 12) out += ',';
            out += prg_page_byte(i);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {            // $0000-$1FFF
            if (i > 0) out += ',';
            out += chr_page_token(i);
        }
        out += ";cv=";
        for (int i = 0; i < 8; ++i) {
            if (i > 0) out += ',';
            out += chr_page_value(i);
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
        out += ";i=";
        out += (irq_level() ? '1' : '0');
        out += ";r=";
        for (int i = 0; i < kReadCount; ++i) {
            out += read_token(kReads[i]);
        }
        out += ";x=";
        out += prg10_meta();
        out += ";y=";
        out += chr10_meta();
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
        }
        return out;
    }

private:
    std::string prg_page_token(int i) const {
        uint8_t* page = fceu11::g_bus.page()[i];
        if (!page) return "----";
        uint8_t* at = page + (static_cast<uint32_t>(i) << 11);
        if (in_range(at, prg_.data(), kPrgSize)) {
            return "p" + hex4(static_cast<uint32_t>(at - prg_.data()) >> 11);
        }
        uint8_t* p10 = fceu11::g_bus.prg_ptr()[0x10];
        const uint32_t s10 = fceu11::g_bus.prg_size()[0x10];
        if (in_range(at, p10, s10)) {
            return "w" + hex4(static_cast<uint32_t>(at - p10) >> 11);
        }
        return "----";
    }

    std::string prg_page_byte(int i) const {
        uint8_t* page = fceu11::g_bus.page()[i];
        if (!page) return "--";
        uint8_t* at = page + (static_cast<uint32_t>(i) << 11);
        if (in_range(at, prg_.data(), kPrgSize) ||
            in_range(at, fceu11::g_bus.prg_ptr()[0x10], fceu11::g_bus.prg_size()[0x10])) {
            return hex_byte(*at);
        }
        return "--";
    }

    std::string chr_page_token(int i) const {
        uint8_t* vp = fceu11::g_bus.vpage()[i];
        if (!vp) return "----";
        uint8_t* at = vp + (static_cast<uint32_t>(i) << 10);
        if (in_range(at, chr_.data(), kChrSize)) {
            return "u" + hex4(static_cast<uint32_t>(at - chr_.data()) >> 10);
        }
        uint8_t* c10 = fceu11::g_bus.chr_ptr()[0x10];
        const uint32_t s10 = fceu11::g_bus.chr_size()[0x10];
        if (in_range(at, c10, s10)) {
            return "c" + hex4(static_cast<uint32_t>(at - c10));
        }
        return "----";
    }

    std::string chr_page_value(int i) const {
        uint8_t* vp = fceu11::g_bus.vpage()[i];
        if (!vp) return "--";
        uint8_t* at = vp + (static_cast<uint32_t>(i) << 10);
        if (!in_range(at, chr_.data(), kChrSize) &&
            !in_range(at, fceu11::g_bus.chr_ptr()[0x10], fceu11::g_bus.chr_size()[0x10])) {
            return "--";
        }
        return hex_byte(at[0]) + hex_byte(at[1]);
    }

    std::string read_token(uint32_t addr) const {
        if (!fceu11::g_bus.page()[addr >> 11]) return "--";
        readfunc fn = GetReadHandler(static_cast<int32>(addr));
        if (!fn) return "ee";
        return hex_byte(fn(addr));
    }

    std::string prg10_meta() const {
        char buf[160];
        std::snprintf(buf, sizeof(buf), "%x:%u:%x:%x:%x:%x:%x:%d",
                      static_cast<unsigned>(fceu11::g_bus.prg_size()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_ram()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_mask2()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_mask4()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_mask8()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_mask16()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.prg_mask32()[0x10]),
                      fceu11::g_bus.prg_ptr()[0x10] ? 1 : 0);
        return std::string(buf);
    }

    std::string chr10_meta() const {
        char buf[160];
        std::snprintf(buf, sizeof(buf), "%x:%u:%x:%x:%x:%x:%d",
                      static_cast<unsigned>(fceu11::g_bus.chr_size()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.chr_ram()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.chr_mask1()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.chr_mask2()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.chr_mask4()[0x10]),
                      static_cast<unsigned>(fceu11::g_bus.chr_mask8()[0x10]),
                      fceu11::g_bus.chr_ptr()[0x10] ? 1 : 0);
        return std::string(buf);
    }

    int variant_ = 0;
    CartInfo info_{};
    bool has_info_ = false;
    readfunc def_read_[kWindowCount] = {};
    writefunc def_write_[kWindowCount] = {};
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace mapper_p3c_probe

#endif  // FCEUX11_MAPPER_P3C_ANCHOR_PROBE_H
