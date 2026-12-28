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
// mapper_f15_probe.h -- the F15 family (33 / 48 / 91 / 116) behavioural
// fingerprint probe.
//
// Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md
// (F15, batch 1).  The existing per-board anchors
// (tests/fixtures/golden_mapper/mapper{33,48,91,116}.bin) only capture the
// 16-byte StrategyA cart body, so the migration first captures a behavioural
// fingerprint from the legacy implementation (HEAD 67e1294) with this probe.
//
// The probe drives one board through its public Init symbol the way the
// loader does (setup bus -> MapperXX_Init / UNLSL12_Init -> Power -> fixed
// CPU writes -> GameHBIRQHook calls -> GameStateRestore -> FCEUSS_SaveMS) and
// records the machine-visible state in one compact text line per step.
// Everything it touches is a public engine entry point, so the same fixture
// stays valid after the boards move to the Rust backend.
//
// Boards 33 and 48 share one legacy translation unit with file-scope statics
// (regs / mirr / IRQCount / IRQLatch / IRQa / is48) and Power does not clear
// them; legacy loads of 33 and 48 in one process would contaminate each
// other while the Rust contexts start fresh.  Each board is therefore driven
// in its own child process (the test binary supports --child <board>), with
// the engine hook globals zeroed and ResetCartMapping() before Init.
//
// What one snapshot records:
//   p=  the 20 CPU 2 KiB pages $6000-$FFFF as the bank-fill byte each page
//       maps to ("----" when the page does not point into the probe PRG);
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF as the two bytes at each page
//       start of the probe CHR;
//   m=  the 4 nametable pages as 0 (NTARAM+0) / 1 (NTARAM+0x400) / x, plus
//       the PPUNTARAM byte;
//   i=  the FCEU_IQEXT line level;
//   r=  the bytes read back through the installed read handlers at
//       $6000 / $7000 / $8000 / $A000 / $C000 / $E000;
//   k=  (only on the state steps) the board's ex-state savestate chunks in
//       registration order as tag:hexpayload -- this pins the chunk order,
//       the chunk lengths and the saved bytes.
// The "hooks" step pins which engine hooks Init installed and the "windows"
// step (after Power) pins which read/write handler windows are installed
// (d = the engine default, c = a board handler, n = null).
//
// The PRG buffer is 2 MiB (256 8 KiB banks, fill byte = bank index; 32K banks
// 64, 16K banks 128) and the CHR buffer is 2 MiB (2048 1 KiB pages, fill =
// little-endian page index at the page start): those cover the full register
// ranges of all four boards (including MMC3 ~3..~0 = $FC..$FF and VRC2 $FF).

#ifndef FCEUX11_MAPPER_F15_PROBE_H
#define FCEUX11_MAPPER_F15_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo
#include "ines.h"      // Mapper33_Init / Mapper48_Init / Mapper91_Init
#include "unif.h"      // UNLSL12_Init
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT / X6502_IRQEnd
#include "ppu.h"       // PPU_hook / GameHBIRQHook / GameHBIRQHook2 / NTARAM / vnapage / PPUNTARAM

namespace mapper_f15_probe {

/// One expected savestate chunk: tag (4 ASCII bytes) and exposed length.
struct ChunkSpec {
    const char* tag;
    uint32_t    len;
};

/// The board's ex-state chunks, in legacy registration order.
inline const std::vector<ChunkSpec>& state_chunks(uint32_t board) {
    static const std::vector<ChunkSpec> k33_48 = {
        {"PREG", 8}, {"MIRR", 1}, {"IRQA", 1}, {"IRQC", 2}, {"IRQL", 2},
    };
    static const std::vector<ChunkSpec> k91 = {
        {"CREG", 4}, {"PREG", 2}, {"IRQA", 1}, {"IRQC", 1},
    };
    static const std::vector<ChunkSpec> k116 = {
        {"MODE", 1}, {"VRCC", 8}, {"VRCP", 2}, {"VRCM", 1}, {"M3RG", 10},
        {"M3CT", 1}, {"M3MR", 1}, {"IRQR", 1}, {"IRQC", 1}, {"IRQL", 1},
        {"IRQA", 1}, {"M1RG", 4}, {"M1BF", 1}, {"M1MR", 1},
    };
    if (board == 91) return k91;
    if (board == 116) return k116;
    return k33_48;
}

inline std::string hex_byte(uint8_t v) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(2, '0');
    out[0] = kDigits[(v >> 4) & 0x0F];
    out[1] = kDigits[v & 0x0F];
    return out;
}

/// Drives one F15 board through its public entry points.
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
    /// Also clears every engine hook global and resets the cart mapping.
    void setup_bus() {
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        fceu11::cpu_instance().set_map_irq_hook(nullptr);
        X6502_IRQEnd(FCEU_IQEXT);
        ResetCartMapping();
        SetupCartPRGMapping(0, prg_.data(), static_cast<uint32_t>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<uint32_t>(kChrSize), 0);
        for (int i = 0; i < kWindowCount; ++i) {
            def_read_[i] = GetReadHandler(kWindows[i]);
            def_write_[i] = GetWriteHandler(kWindows[i]);
        }
    }

    /// The board's public Init symbol (kept by the migration).
    void init_board(uint32_t board) {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = static_cast<int>(board);
        info.mirror = 0;
        info.battery = 0;
        switch (board) {
        case 33: Mapper33_Init(&info); break;
        case 48: Mapper48_Init(&info); break;
        case 91: Mapper91_Init(&info); break;
        case 116: UNLSL12_Init(&info); break;
        default: break;
        }
        info_ = info;
        has_info_ = true;
        board_ = board;
    }

    void power() {
        if (has_info_ && info_.Power) info_.Power();
    }

    /// A CPU write through the installed write handler at addr.
    void write(uint32_t addr, uint8_t value) {
        writefunc w = GetWriteHandler(static_cast<int32>(addr));
        if (w) w(addr, value);
    }

    uint8_t read(uint32_t addr) {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    /// Directly corrupt the visible mapping (to observe StateRestore resync).
    void corrupt_mapping() {
        fceu11::g_bus.setprg32(0x8000, 0x2A);
        fceu11::g_bus.setchr8(0x55);
        fceu11::g_bus.setmirror(0);
    }

    /// The HBlank hook slot (M48IRQ / M91IRQHook / UNLSL12HBIRQ / the thunk).
    void hb() {
        if (GameHBIRQHook) GameHBIRQHook();
    }

    bool has_hb() { return GameHBIRQHook != nullptr; }
    bool has_hb2() { return GameHBIRQHook2 != nullptr; }
    bool has_ppu_hook() { return PPU_hook != nullptr; }
    bool has_cpu_hook() { return fceu11::cpu_instance().map_irq_hook() != nullptr; }
    bool has_state_restore() { return GameStateRestore != nullptr; }

    /// The savestate-restore hook (StateRestore / the Rust thunk).
    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    int irq_level() const {
        return (fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) ? 1 : 0;
    }

    /// Engine hook installation flags (recorded right after Init).
    std::string hook_summary() {
        std::string out = "cpu=";
        out += has_cpu_hook() ? '1' : '0';
        out += ";hb=";
        out += has_hb() ? '1' : '0';
        out += ";hb2=";
        out += has_hb2() ? '1' : '0';
        out += ";ppu=";
        out += has_ppu_hook() ? '1' : '0';
        out += ";restore=";
        out += has_state_restore() ? '1' : '0';
        return out;
    }

    /// Which handler each probe window points at after Power:
    /// d = the pre-Init engine default, c = a board-installed handler, n = null.
    std::string window_summary() const {
        std::string out = "w=";
        for (int i = 0; i < kWindowCount; ++i) {
            writefunc w = GetWriteHandler(kWindows[i]);
            if (!w) out += 'n';
            else if (w == def_write_[i]) out += 'd';
            else out += 'c';
        }
        out += ";r=";
        for (int i = 0; i < kWindowCount; ++i) {
            readfunc r = GetReadHandler(kWindows[i]);
            if (!r) out += 'n';
            else if (r == def_read_[i]) out += 'd';
            else out += 'c';
        }
        return out;
    }

    /// The savestate bytes (uncompressed, level 0).
    std::vector<uint8_t> save_state() const {
        EMUFILE_MEMORY mem;
        if (!FCEUSS_SaveMS(&mem, 0)) return {};
        const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
        return std::vector<uint8_t>(p, p + mem.size());
    }

    /// The board's ex-state chunks, extracted in the expected order.
    std::string chunk_summary() const {
        const std::vector<uint8_t> st = save_state();
        if (st.empty()) return "NOSTATE";
        std::string out;
        size_t pos = 0;
        for (const ChunkSpec& spec : state_chunks(board_)) {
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
        out.reserve(320);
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
        const uint32_t reads[6] = {0x6000, 0x7000, 0x8000, 0xA000, 0xC000, 0xE000};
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
    static constexpr int kWindowCount = 10;
    static constexpr uint32_t kWindows[kWindowCount] = {
        0x4100, 0x5000, 0x6000, 0x7000, 0x8000,
        0x9000, 0xA000, 0xB000, 0xC000, 0xE000,
    };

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
    uint32_t board_ = 0;
    readfunc def_read_[kWindowCount] = {};
    writefunc def_write_[kWindowCount] = {};
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace mapper_f15_probe

#endif  // FCEUX11_MAPPER_F15_PROBE_H
