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
// mapper_f48_probe.h -- the mapper 188 (karaoke, F48) behavioural probe.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P3).
// The existing anchor for mapper 188 (tests/fixtures/golden_mapper/mapper188.bin)
// only captures the 16-byte StrategyA cart metadata, so the P3 migration first
// captures a behavioural fingerprint from the legacy implementation.
//
// The probe drives the board through its public Init symbol the way the loader
// does (setup bus -> set ROM_size -> Mapper188_Init -> Power -> fixed CPU
// writes -> reads -> GameStateRestore -> savestate inspection), and records
// the resulting machine-visible state in one compact text line per step.
// Because the driver only touches public symbols (Mapper188_Init, CartInfo
// Power, GetWriteHandler/GetReadHandler, GameStateRestore, FCEUSS_SaveMS and
// the bus tables), the same fixture stays valid after the board moves to the
// Rust backend.
//
// What one snapshot records:
//   p=  the 20 CPU 2 KiB pages $6000-$FFFF as the bank-fill byte each page
//       maps to ("----" when the page does not point into the probe PRG);
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF as the two bytes at each page
//       start of the probe CHR;
//   m=  the 4 nametable pages (0/1/x) + PPUNTARAM;
//   r=  read-back bytes at $6000 / $7FFF (ExtDev -> 3) and $8000 / $C000
//       (CartBR -> mapped PRG content);
//   h=  the engine hook flags (info->Power / info->Reset / GameStateRestore /
//       GameHBIRQHook / GameHBIRQHook2 / PPU_hook);
//   k=  (only on the state steps) the "LATC" savestate chunk (tag:hex/len),
//       and kn= the number of "LATC" length-1 chunks found in the state.
//
// The PRG buffer is 1 MiB (64 16 KiB banks, fill byte = bank index) and the
// CHR buffer is 64 KiB (64 1 KiB pages, fill = little-endian page index at
// the page start).  ROM_size is set per scenario (16 KiB bank count) because
// the legacy Sync() uses ROM_size >> 4 for the latche == 0 branch.

#ifndef FCEUX11_MAPPER_F48_PROBE_H
#define FCEUX11_MAPPER_F48_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore / Set*Handler
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper188_Init, ROM_size
#include "state.h"     // FCEUSS_SaveMS, ResetExState
#include "emufile.h"   // EMUFILE_MEMORY
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM / vnapage / PPUNTARAM

namespace mapper_f48_probe {

inline std::string hex_byte(uint8_t v) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(2, '0');
    out[0] = kDigits[(v >> 4) & 0x0F];
    out[1] = kDigits[v & 0x0F];
    return out;
}

/// Drives mapper 188 through its public entry points.
class Driver {
public:
    static constexpr size_t kPrgSize = 1024 * 1024;   // 64 x 16 KiB banks
    static constexpr size_t kChrSize = 64 * 1024;     // 64 x 1 KiB pages

    Driver() : prg_(kPrgSize, 0), chr_(kChrSize, 0) {
        for (size_t b = 0; b < kPrgSize / 0x4000; ++b) {
            std::memset(prg_.data() + b * 0x4000, static_cast<int>(b & 0xFF), 0x4000);
        }
        for (size_t p = 0; p < kChrSize / 0x0400; ++p) {
            uint8_t* q = chr_.data() + p * 0x0400;
            std::memset(q, 0xE7, 0x0400);
            q[0] = static_cast<uint8_t>(p & 0xFF);
            q[1] = static_cast<uint8_t>((p >> 8) & 0xFF);
        }
    }

    /// Prepare the bus the way the loader does before a board Init runs.
    /// ROM_size (a 16 KiB bank count) is set before the board Init so both
    /// the legacy Sync() and the Rust spec see the scenario value.
    void setup_bus(uint32_t rom_size_banks) {
        ResetCartMapping();
        SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
        // Deterministic handler baseline for the two mapper windows.
        SetReadHandler(0x6000, 0x7FFF, nullptr);
        SetReadHandler(0x8000, 0xFFFF, nullptr);
        SetWriteHandler(0x6000, 0x7FFF, nullptr);
        SetWriteHandler(0x8000, 0xFFFF, nullptr);
        // Clear the engine hooks before Init (the board only sets
        // GameStateRestore).
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        ResetExState(nullptr, nullptr);
        ROM_size = rom_size_banks;
    }

    /// The board's public Init symbol (kept by the migration).
    void init_board() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = 188;
        info.mirror = 0;
        info.battery = 0;
        Mapper188_Init(&info);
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
    uint8_t read(uint32_t addr) const {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    /// The savestate-restore hook (StateRestore / the Rust thunk).
    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    /// The hook flags recorded after Init.
    std::string hook_flags() const {
        std::string out = "power=";
        out += (has_info_ && info_.Power) ? '1' : '0';
        out += ";reset=";
        out += (has_info_ && info_.Reset) ? '1' : '0';
        out += ";restore=";
        out += (GameStateRestore != nullptr) ? '1' : '0';
        out += ";hb=";
        out += (GameHBIRQHook != nullptr) ? '1' : '0';
        out += ";hb2=";
        out += (GameHBIRQHook2 != nullptr) ? '1' : '0';
        out += ";ppu=";
        out += (PPU_hook != nullptr) ? '1' : '0';
        return out;
    }

    /// The savestate bytes (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// The "LATC" length-1 savestate chunks, in state order.
    std::vector<uint8_t> latc_chunks() const {
        std::vector<uint8_t> out;
        const std::vector<uint8_t> st = save_state();
        if (st.empty()) return out;
        for (size_t i = 0; i + 8 <= st.size(); ++i) {
            if (std::memcmp(&st[i], "LATC", 4) != 0) continue;
            const uint32_t size = static_cast<uint32_t>(st[i + 4]) |
                                  (static_cast<uint32_t>(st[i + 5]) << 8) |
                                  (static_cast<uint32_t>(st[i + 6]) << 16) |
                                  (static_cast<uint32_t>(st[i + 7]) << 24);
            if (size != 1) continue;
            if (i + 9 > st.size()) continue;
            out.push_back(st[i + 8]);
        }
        return out;
    }

    std::string chunk_summary() const {
        const std::vector<uint8_t> chunks = latc_chunks();
        if (chunks.empty()) return "LATC:MISS";
        std::string out;
        for (size_t k = 0; k < chunks.size(); ++k) {
            if (k > 0) out += ',';
            out += "LATC:";
            out += hex_byte(chunks[k]);
            out += "/1";
        }
        return out;
    }

    uint32_t chunk_count() const {
        return static_cast<uint32_t>(latc_chunks().size());
    }

    /// One compact state line (see the header comment for the fields).
    std::string snapshot(bool with_chunks = false) const {
        std::string out;
        out.reserve(384);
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
        out += ";r=";
        const uint32_t reads[4] = {0x6000, 0x7FFF, 0x8000, 0xC000};
        for (int i = 0; i < 4; ++i) {
            out += hex_byte(read(reads[i]));
        }
        out += ";h=";
        out += hook_flags();
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
            out += ";kn=";
            char buf[16];
            std::snprintf(buf, sizeof(buf), "%u", chunk_count());
            out += buf;
        }
        return out;
    }

private:
    void append_cpu_page(std::string& out, const uint8_t* page, uint32_t addr) const {
        const uint8_t* p = page ? page + addr : nullptr;
        if (!p || p < prg_.data() || p >= prg_.data() + kPrgSize) {
            out += "----";
            return;
        }
        out += hex_byte(*p);
    }

    void append_chr_page(std::string& out, const uint8_t* page, uint32_t addr) const {
        const uint8_t* p = page ? page + addr : nullptr;
        if (!p || p < chr_.data() || p + 1 >= chr_.data() + kChrSize) {
            out += "----";
            return;
        }
        out += hex_byte(p[0]);
        out += hex_byte(p[1]);
    }

    CartInfo info_{};
    bool has_info_ = false;
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace mapper_f48_probe

#endif  // FCEUX11_MAPPER_F48_PROBE_H
