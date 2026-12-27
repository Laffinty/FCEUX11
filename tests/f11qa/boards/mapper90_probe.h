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
// mapper90_probe.h -- the mapper 90 behavioural fingerprint probe.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P2-1).
// The existing mapper 90 anchor (tests/fixtures/golden_mapper/mapper90.bin)
// only captures the 16-byte StrategyA cart metadata, so the P2 migration
// first captures a behavioural fingerprint from the legacy implementation.
//
// The probe drives the board through its public Init symbol the way the
// loader does (setup bus -> Mapper90_Init -> Power -> fixed CPU writes ->
// IRQ hook calls -> Reset -> state restore), and records the resulting
// machine-visible state in one compact text line per step.  Because the
// driver only touches public symbols (Mapper90_Init, CartInfo Power/Reset,
// GetWriteHandler/GetReadHandler, the CPU map-irq hook, GameHBIRQHook2,
// PPU_hook, GameStateRestore, FCEUSS_SaveMS and the bus tables), the same
// fixture stays valid after the board moves to the Rust backend.
//
// What one snapshot records:
//   p=  the 20 CPU 2 KiB pages $6000-$FFFF as the bank-fill byte each page
//       maps to ("----" when the page does not point into the probe PRG);
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF as the two bytes at each page
//       start of the probe CHR (0..=2047 -> two bytes, so every 1 KiB page
//       of the 2 MiB CHR is distinguishable);
//   m=  the 4 nametable pages as 0 (NTARAM+0) / 1 (NTARAM+0x400) / x, plus
//       the PPUNTARAM byte;
//   i=  the FCEU_IQEXT line level;
//   r=  the bytes read back through the installed read handlers at
//       $5800 / $5801 / $5802 / $5803 (M90TekRead) and $8000 / $6000
//       (CartBR);
//   k=  (only on the two state steps) the 18 Tek_StateRegs savestate
//       chunks in registration order as tag:hexpayload -- this pins the
//       chunk order, the chunk lengths and the saved bytes (including the
//       NMS0..3 byte order).
//
// The PRG buffer is 2 MiB (256 8 KiB banks, fill byte = bank index) and
// the CHR buffer is 2 MiB (2048 1 KiB pages, fill = little-endian page
// index at the page start): those are the largest bank values the mapper's
// registers can select (tkcom[3] bank bits shift by 5/6/7/8), so every
// tekvrom / tekprom branch is observable.

#ifndef FCEUX11_MAPPER90_PROBE_H
#define FCEUX11_MAPPER90_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper90_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT
#include "ppu.h"       // PPU_hook / GameHBIRQHook2 / NTARAM / vnapage / PPUNTARAM

namespace mapper90_probe {

/// One expected savestate chunk: tag (4 ASCII bytes) and exposed length.
struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

/// The 18 Tek_StateRegs chunks, in legacy registration order.
inline const std::vector<ChunkSpec>& state_chunks() {
    static const std::vector<ChunkSpec> k = {
        {"IRQM", 1}, {"IRQP", 1}, {"IRQR", 1}, {"IRQC", 1}, {"IRQX", 1},
        {"IRQA", 1}, {"MUL", 2},  {"REGI", 1}, {"TKCO", 4}, {"PRGB", 4},
        {"CLTC", 2}, {"CHRL", 4}, {"CHRH", 8}, {"NMS0", 2}, {"NMS1", 2},
        {"NMS2", 2}, {"NMS3", 2}, {"TEKR", 1},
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

/// Drives mapper 90 through its public entry points.
class Driver {
public:
    static constexpr size_t kPrgSize = 2 * 1024 * 1024;   // 256 x 8 KiB banks
    static constexpr size_t kChrSize = 2 * 1024 * 1024;   // 2048 x 1 KiB pages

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

    /// Prepare the bus the way the loader does before a board Init runs.
    void setup_bus() {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
    }

    /// The board's public Init symbol (kept by the migration).
    void init_board() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = 90;
        info.mirror = 0;
        info.battery = 0;
        Mapper90_Init(&info);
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
    uint8_t read(uint32_t addr) {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    bool has_write_handler(uint32_t addr) {
        return GetWriteHandler(static_cast<int32>(addr)) != nullptr;
    }

    bool has_read_handler(uint32_t addr) {
        return GetReadHandler(static_cast<int32>(addr)) != nullptr;
    }

    /// The mapper's installed CPU map-irq hook (CPUWrap / the Rust thunk).
    void cpu_hook(int cycles) {
        auto h = fceu11::cpu_instance().map_irq_hook();
        if (h) h(cycles);
    }

    bool has_cpu_hook() {
        return fceu11::cpu_instance().map_irq_hook() != nullptr;
    }

    /// The second scanline hook slot (SLWrap / the Rust thunk).
    void hb2() {
        if (GameHBIRQHook2) GameHBIRQHook2();
    }

    bool has_hb2() { return GameHBIRQHook2 != nullptr; }

    /// The full-address PPU hook (M90PPU / the Rust thunk).
    void ppu(uint32_t a) {
        if (PPU_hook) PPU_hook(a);
    }

    bool has_ppu_hook() { return PPU_hook != nullptr; }

    /// The savestate-restore hook (M90Restore / the Rust thunk).
    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    bool has_state_restore() { return GameStateRestore != nullptr; }

    int irq_level() const {
        return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
    }

    /// The savestate bytes (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// The 18 Tek_StateRegs chunks, extracted in the expected order.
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
        out.reserve(256);
        out += "p=";
        for (int i = 12; i < 32; ++i) {          // $6000-$FFFF
            if (i > 12) out += ',';
            append_cpu_page(out, fceu11::g_bus.page()[i],
                            static_cast<uint32_t>(i) << 11);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {            // $0000-$1FFF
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
        const uint32_t reads[6] = {0x5800, 0x5801, 0x5802, 0x5803, 0x8000, 0x6000};
        for (int i = 0; i < 6; ++i) {
            readfunc fn = GetReadHandler(static_cast<int32>(reads[i]));
            out += hex_byte(fn ? fn(reads[i]) : 0xEE);
        }
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
        }
        return out;
    }

private:
    static void append_cpu_page(std::string& out, const uint8_t* page, uint32_t addr) {
        const uint8_t* p = page ? page + addr : nullptr;
        if (!p || p < prg_base_ || p >= prg_base_ + kPrgSize) {
            out += "----";
            return;
        }
        out += hex_byte(*p);
    }

    static void append_chr_page(std::string& out, const uint8_t* page, uint32_t addr) {
        const uint8_t* p = page ? page + addr : nullptr;
        if (!p || p < chr_base_ || p + 1 >= chr_base_ + kChrSize) {
            out += "----";
            return;
        }
        out += hex_byte(p[0]);
        out += hex_byte(p[1]);
    }

    static inline const uint8_t* prg_base_ = nullptr;
    static inline const uint8_t* chr_base_ = nullptr;

    CartInfo info_{};
    bool has_info_ = false;
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace mapper90_probe

#endif  // FCEUX11_MAPPER90_PROBE_H
