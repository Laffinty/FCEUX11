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
// mapper_f47_probe.h -- the mapper 168 (F47, P3 batch 1) behavioural
// fingerprint probe.
//
// The existing mapper 168 anchor (tests/fixtures/golden_mapper/mapper168.bin)
// only captures the 16-byte StrategyA cart metadata, so the F47 migration
// first captures a behavioural fingerprint from the legacy implementation.
//
// The probe drives the board through its public Init symbol the way the
// loader does (ResetCartMapping -> SetupCartPRGMapping/CHRMapping ->
// Mapper168_Init -> info.Power -> fixed CPU writes through the installed
// handlers -> state restore), and records the resulting machine-visible
// state in one compact text line per step.  Everything it reads is engine
// state (bus tables, installed handler identity, FCEUSS_SaveMS chunks), so
// the same fixture stays valid after the board moves to the Rust backend.
//
// What one snapshot records:
//   p=  the 16 CPU 2 KiB pages $8000-$FFFF (first byte of each mapped
//       probe PRG 2 KiB page, or ---- when unmapped);
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF as the CRAM offset they map to
//       (c + 4 hex digits) or the user CHR chip-0 offset (u + 4 hex), or
//       ---- when unmapped;
//   x=  the CHR chip 0x10 mapping metadata: size:ram:mask4:has_ptr, which
//       pins legacy's Init-time SetupCartCHRMapping(0x10, ..., 65536, 1);
//   m=  the 4 nametable pages (0 / 1 / x) + PPUNTARAM;
//   h=  write-handler identity over 16 boundary addresses relative to the
//       default handler ($4000 -> d), the dummy handler ($4020 -> u) and the
//       $B000 write handler ($B000 -> w);
//   hr= read-handler identity (c = CartBR, n = other) at $6000/$7FFF/$8000/$FFFF;
//   v=  6 bytes read through the mapped CHR page pointers (CRAM offsets
//       0/5/15, page 4 offsets 0/5, page 7 offset 0x3FF);
//   k=  the 2 ex-state chunks in registration order: REGS:len:payload and
//       CRAM:len:fnv1a64:first16:last16 (so the 64 KiB CRAM stays compact).

#ifndef FCEUX11_MAPPER_F47_PROBE_H
#define FCEUX11_MAPPER_F47_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo, CartBR
#include "ines.h"      // Mapper168_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "ppu.h"       // PPU_hook / GameHBIRQHook* / NTARAM / vnapage / PPUNTARAM

namespace mapper_f47_probe {

/// One expected savestate chunk: tag (4 ASCII bytes) and exposed length.
struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

/// The 2 legacy mapper 168 chunks, in registration order.
inline const std::vector<ChunkSpec>& state_chunks() {
    static const std::vector<ChunkSpec> k = {
        {"REGS", 1}, {"CRAM", 65536},
    };
    return k;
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

/// Drives mapper 168 through its public entry points.
class Driver {
public:
    /// 64 KiB = 4 x 16 KiB banks = 32 x 2 KiB pages (fill = page index).
    static constexpr size_t kPrgSize = 64 * 1024;
    /// 32 KiB user CHR chip 0 buffer (fill = 0x40 + page index).
    static constexpr size_t kChrSize = 32 * 1024;
    /// Legacy CHRRAMSIZE = 8192 * 8.
    static constexpr size_t kCramSize = 65536;

    Driver() : prg_(kPrgSize, 0), chr_(kChrSize, 0) {
        for (size_t p = 0; p < kPrgSize / 0x800; ++p) {
            std::memset(prg_.data() + p * 0x800, static_cast<int>(p & 0xFF), 0x800);
        }
        for (size_t p = 0; p < kChrSize / 0x400; ++p) {
            uint8_t* q = chr_.data() + p * 0x400;
            std::memset(q, 0xE7, 0x400);
            q[0] = static_cast<uint8_t>(0x40 + (p & 0x3F));
            q[1] = static_cast<uint8_t>(p & 0xFF);
        }
    }

    /// Prepare the bus the way the loader does before a board Init runs.
    void setup_bus() {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
    }

    /// Clear every engine global hook before Init so a missed install is
    /// visible as a flag rather than inherited state.
    void clear_engine_hooks() {
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        fceu11::cpu_instance().set_map_irq_hook(nullptr);
    }

    /// The board's public Init symbol (kept by the migration).
    void init_board() {
        clear_engine_hooks();
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = 168;
        info.mirror = 0;
        info.battery = 0;
        Mapper168_Init(&info);
        info_ = info;
        has_info_ = true;
    }

    void power() {
        if (has_info_ && info_.Power) info_.Power();
    }

    /// A CPU write through the installed write handler at addr.
    void write(uint32_t addr, uint8_t value) {
        writefunc w = GetWriteHandler(static_cast<int32>(addr));
        if (w) w(addr, value);
    }

    /// A CPU read through the installed read handler at addr.
    uint8_t read(uint32_t addr) {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    /// The savestate-restore hook (StateRestore / the Rust thunk).
    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    /// Hook installation flags recorded right after Init.
    std::string hooks_flags() const {
        std::string out = "power=";
        out += (has_info_ && info_.Power) ? '1' : '0';
        out += ";reset=";
        out += (has_info_ && info_.Reset) ? '1' : '0';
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

    /// Pointer to the first byte of PPU 1 KiB page \p i via VPage.
    uint8_t* chr_page_start(int i) const {
        uint8_t* vp = fceu11::g_bus.vpage()[i];
        if (!vp) return nullptr;
        return vp + (static_cast<uint32_t>(i) << 10);
    }

    /// The savestate bytes (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// REGS (1 byte) then CRAM (64 KiB, hashed) in registration order.
    std::string chunk_summary() const {
        const std::vector<uint8_t> st = save_state();
        if (st.empty()) return "NOSTATE";
        std::string out;
        size_t pos = 0;
        for (const ChunkSpec& spec : state_chunks()) {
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
                if (size <= 4) {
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
    std::string snapshot(bool with_chunks = true) const {
        std::string out;
        out.reserve(400);
        out += "p=";
        for (int i = 16; i < 32; ++i) {          // $8000-$FFFF
            if (i > 16) out += ',';
            const uint8_t* p = nullptr;
            uint8_t* page = fceu11::g_bus.page()[i];
            if (page) p = page + (static_cast<uint32_t>(i) << 11);
            if (in_range(p, prg_.data(), kPrgSize)) out += hex_byte(*p);
            else out += "----";
        }
        uint8_t* cram = fceu11::g_bus.chr_ptr()[0x10];
        const uint32_t cram_size = fceu11::g_bus.chr_size()[0x10];
        out += ";c=";
        for (int i = 0; i < 8; ++i) {            // $0000-$1FFF
            if (i > 0) out += ',';
            uint8_t* p = chr_page_start(i);
            if (in_range(p, cram, cram_size)) {
                out += 'c';
                out += hex4(static_cast<uint32_t>(p - cram));
            } else if (in_range(p, chr_.data(), kChrSize)) {
                out += 'u';
                out += hex4(static_cast<uint32_t>(p - chr_.data()));
            } else {
                out += "----";
            }
        }
        out += ";x=";
        {
            char buf[64];
            std::snprintf(buf, sizeof(buf), "%x:%x:%x:%d",
                          static_cast<unsigned>(cram_size),
                          static_cast<unsigned>(fceu11::g_bus.chr_ram()[0x10]),
                          static_cast<unsigned>(fceu11::g_bus.chr_mask4()[0x10]),
                          cram ? 1 : 0);
            out += buf;
        }
        out += ";m=";
        for (int i = 0; i < 4; ++i) {
            const uint8_t* vp = ::vnapage[i];
            if (vp == ::NTARAM) out += '0';
            else if (vp == ::NTARAM + 0x400) out += '1';
            else out += 'x';
        }
        out += hex_byte(::PPUNTARAM);
        out += ";h=";
        {
            const uint32_t kW[] = {
                0x4000, 0x401F, 0x4020, 0x4021, 0x7FFE, 0x7FFF, 0xAFFF, 0xB000,
                0xB001, 0xEFFF, 0xF000, 0xF001, 0xF07F, 0xF080, 0xF081, 0xFFFF,
            };
            writefunc dref = GetWriteHandler(0x4000);
            writefunc dmy = GetWriteHandler(0x4020);
            writefunc wr = GetWriteHandler(0xB000);
            for (uint32_t addr : kW) {
                writefunc fn = GetWriteHandler(static_cast<int32>(addr));
                char ch = 'o';
                if (fn == dref) ch = 'd';
                else if (fn == dmy) ch = 'u';
                else if (fn == wr) ch = 'w';
                out += ch;
            }
        }
        out += ";hr=";
        {
            const uint32_t kR[] = {0x6000, 0x7FFF, 0x8000, 0xFFFF};
            for (uint32_t addr : kR) {
                readfunc fn = GetReadHandler(static_cast<int32>(addr));
                out += (fn == CartBR) ? 'c' : 'n';
            }
        }
        out += ";v=";
        {
            const struct { int page; uint32_t off; } kV[] = {
                {0, 0x000}, {0, 0x005}, {0, 0x00F},
                {4, 0x000}, {4, 0x005}, {7, 0x3FF},
            };
            for (int i = 0; i < 6; ++i) {
                if (i > 0) out += ',';
                out += page_byte(kV[i].page, kV[i].off, cram, cram_size);
            }
        }
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
        }
        return out;
    }

private:
    static bool in_range(const void* p, const void* base, size_t len) {
        if (!p || !base || len == 0) return false;
        const uintptr_t v = reinterpret_cast<uintptr_t>(p);
        const uintptr_t b = reinterpret_cast<uintptr_t>(base);
        return v >= b && v < b + len;
    }

    std::string page_byte(int page_i, uint32_t off, uint8_t* cram,
                          uint32_t cram_size) const {
        uint8_t* start = chr_page_start(page_i);
        if (!start) return "--";
        uint8_t* p = start + off;
        if (!in_range(p, cram, cram_size) && !in_range(p, chr_.data(), kChrSize)) {
            return "--";
        }
        return hex_byte(*p);
    }

    CartInfo info_{};
    bool has_info_ = false;
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace mapper_f47_probe

#endif  // FCEUX11_MAPPER_F47_PROBE_H
