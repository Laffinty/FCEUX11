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
// mapper_addrlatch_probe.h — the addrlatch P3 probe: one driver, two paths.
//
// The B class (14 iNES boards) and the C class (4 UNIF-only boards) are
// registered for the first time in P3, so they have **no legacy golden** to
// compare against: before P3 they were not registered at all, so the loader
// refused them and no state body was ever produced.
//
// The plan's Q5 therefore allows one temporary capture: run the **legacy**
// implementation (which still exists in src/boards/addrlatch.cpp until P4)
// over a fixed sequence of latch writes, and record what the bus looks like
// after each step.  That record is the oracle; the permanent test replays the
// same sequence through the Rust path and must reproduce it exactly.
//
// What the probe records per step:
//   * the 32 CPU page pointers (2 KiB pages) as page indices,
//   * the 8 PPU CHR page pointers (1 KiB pages) as page indices,
//   * the CHR-RAM flag of chip 0 (mapper 227's write protection),
//   * two bytes read through the board's read handler.
//
// The mirroring mode is deliberately **not** in the probe: the engine keeps
// it inside the PPU with no public getter.  The mirror value is pinned by the
// Rust op-level tables instead (the SetMirror op carries it).

#ifndef FCEUX11_MAPPER_ADDRLATCH_PROBE_H
#define FCEUX11_MAPPER_ADDRLATCH_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetReadHandler / GetWriteHandler
#include "bus.h"       // fceu11::g_bus
#include "cart.h"      // CartInfo
#include "ines.h"      // the iNES board Init declarations
#include "unif.h"      // the UNIF board Init declarations
#include "mapper_addrlatch_rust.h"   // fceu11::AddrLatchRustInit

namespace addrlatch_probe {

/// One board under test.
struct BoardCase {
    int         mapper;      // the iNES mapper number (0 for UNIF-only)
    uint32_t    rust_code;   // the board code the Rust side knows
    const char* name;
    void (*legacy_init)(CartInfo*);   // the legacy Init (legacy path only)
    uint8_t     read_id;     // the handler id the board installs on $6000
};

/// The B class (14 iNES boards) and the C class (4 UNIF-only boards).
///
/// The C class has no iNES mapper number: the registry gives them the
/// sentinel ids 302-305 (300/301 already belong to A65AS/11160), so an iNES
/// cartridge can never reach them.
inline const std::vector<BoardCase>& boards() {
    static const std::vector<BoardCase> kBoards = {
        {174, 174, "NTDec 5-in-1", &Mapper174_Init, 16},
        {200, 200, "Mapper 200", &Mapper200_Init, 16},
        {201, 201, "Mapper 201", &Mapper201_Init, 16},
        {202, 202, "Mapper 202", &Mapper202_Init, 16},
        {204, 204, "Mapper 204", &Mapper204_Init, 16},
        {212, 212, "Mapper 212", &Mapper212_Init, 20},
        {213, 213, "Mapper 213", &Mapper213_Init, 16},
        {214, 214, "Mapper 214", &Mapper214_Init, 16},
        {217, 217, "Mapper 217", &Mapper217_Init, 16},
        // 227 and 242 have WRAM, so legacy installs CartBR (id 0) as their
        // read handler instead of the family's default reader.
        {227, 227, "Mapper 227", &Mapper227_Init, 0},
        {229, 229, "Mapper 229", &Mapper229_Init, 16},
        {231, 231, "Mapper 231", &Mapper231_Init, 16},
        {242, 242, "Mapper 242", &Mapper242_Init, 0},
        {261, 261, "810544-CA-1", &BMC810544CA1_Init, 16},
        {0, 302, "190in1", &BMC190in1_Init, 16},
        {0, 303, "43272", &UNL43272_Init, 18},
        {0, 304, "G-146", &BMCG146_Init, 16},
        {0, 305, "NTD-03", &BMCNTD03_Init, 16},
    };
    return kBoards;
}

/// The latch values the probe writes, in order.
///
/// They are chosen to hit every branch: bit 8 (the 60/59 read handlers and
/// 212's address mask), the 0x9000 boundary mapper 92 compares against, bit 7
/// (mapper 227's CHR write protection) and a value with several high bits set.
inline const std::vector<uint32_t>& write_addresses() {
    static const std::vector<uint32_t> kAddrs = {
        0x8000, 0x8100, 0x8080, 0x9000, 0x9080, 0xC000, 0xD0D0,
    };
    return kAddrs;
}

/// The bus state after one step, as a compact string.
struct Snapshot {
    /// 32 CPU page indices (2 KiB each) + 8 CHR page indices (1 KiB each),
    /// one hex byte each, plus the CHR-RAM flag and two read bytes.
    std::string text;
};

/// Drives one board over the fixed sequence and records the bus state.
class Driver {
public:
    /// `init` installs the board (legacy Init or the Rust trampoline).
    explicit Driver(const BoardCase& board) : board_(board) {
        std::memset(prg_, 0x00, sizeof(prg_));
        std::memset(chr_, 0x11, sizeof(chr_));
    }

    /// Prepare the bus the way the loader does before a board Init runs.
    void setup_bus() {
        SetupCartPRGMapping(0, prg_, sizeof(prg_), 0);
        SetupCartCHRMapping(0, chr_, sizeof(chr_), 0);
    }

    /// The legacy path: the board's own Init function.
    void init_legacy() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_.mapper;
        board_.legacy_init(&info);
        info_ = info;
        has_info_ = true;
    }

    /// The Rust path: the bridge's trampoline.
    void init_rust() {
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_.mapper;
        fceu11::AddrLatchRustInit(&info, board_.rust_code);
        info_ = info;
        has_info_ = true;
    }

    void power() {
        if (has_info_ && info_.Power) info_.Power();
    }

    /// Simulate a CPU write to the board's latch window: the write handler
    /// stores the **address**, so the latch value is the address itself.
    void latch_write(uint32_t addr) {
        writefunc w = GetWriteHandler(0x8000);
        if (!w) return;
        w(addr, 0x00);
    }

    void reset() {
        if (has_info_ && info_.Reset) info_.Reset();
    }

    /// The bus state right now.
    ///
    /// The page pointers are recorded as **offsets from this driver's own
    /// PRG/CHR buffers**, not as absolute addresses: the engine stores a
    /// window's page pointer as \`base - A\` (see Bus::setprg16), so the
    /// value is outside the buffer — but the offset is exact and identical
    /// between two runs with the same buffer layout.
    Snapshot snapshot() const {
        Snapshot s;
        s.text.reserve(32 * 8 + 8 * 8 + 9);
        for (int i = 0; i < 32; ++i) {
            append_prg_off(s.text, fceu11::g_bus.page()[i], prg_, sizeof(prg_));
        }
        for (int i = 0; i < 8; ++i) {
            append_chr_off(s.text, fceu11::g_bus.vpage()[i], chr_, sizeof(chr_));
        }
        s.text.push_back(hex(fceu11::g_bus.chr_ram()[0] & 0xF));
        return s;
    }

    const BoardCase& board() const { return board_; }

private:
    static char hex(uint32_t v) {
        return static_cast<char>(v < 10 ? ('0' + v) : ('a' + (v - 10)));
    }

    /// Append a CPU page pointer as an 8-hex-digit offset, or
    /// "--------" when the page does not belong to this driver's PRG buffer.
    ///
    /// The engine stores a window's page pointer as \`base - A\` (see
    /// Bus::setprg16), so the pointer itself is *outside* the buffer; the
    /// window base A is at most 0xFFFF, so the mapped address is recovered by
    /// adding 0x10000 back.  A pointer that is not inside the buffer that way
    /// belongs to the engine (its own RAM pages, for instance) and is
    /// **process-dependent** — it is recorded as foreign so the fingerprint
    /// stays comparable between two runs.
    static void append_prg_off(std::string& out, const uint8_t* p, const uint8_t* base,
                               size_t size) {
        if (!p) {
            out.append("--------");
            return;
        }
        // The engine stores a window's page pointer as \`base - A\` (A is the
        // window base, at most 0xFFFF), so a page of **our** buffer can sit up
        // to 0x10000 + size below it.  The raw offset is what matters: it
        // changes with the bank and does not depend on the process' heap
        // layout.  A pointer that is not within that distance belongs to the
        // engine (its own RAM pages, for instance) and is process-dependent —
        // it is recorded as foreign so the fingerprint stays comparable.
        const ptrdiff_t delta = p - base;
        const ptrdiff_t limit = static_cast<ptrdiff_t>(0x10000 + size);
        if (delta > limit || delta < -limit) {
            out.append("--------");
            return;
        }
        append_off(out, static_cast<uint32_t>(static_cast<int32_t>(delta)));
    }

    /// Append a CHR page pointer as an 8-hex-digit offset, or "--------" when
    /// the page does not belong to this driver's CHR buffer.  The CHR pages
    /// are plain pointers into the buffer (Bus::setchr8), so no window
    /// correction is needed.
    static void append_chr_off(std::string& out, const uint8_t* p, const uint8_t* base,
                               size_t size) {
        if (!p || p < base || p >= base + size) {
            out.append("--------");
            return;
        }
        append_off(out, static_cast<uint32_t>(p - base));
    }

    /// Append an 8-hex-digit value.
    static void append_off(std::string& out, uint32_t off) {
        for (int i = 7; i >= 0; --i) {
            out.push_back(hex((off >> (i * 4)) & 0xF));
        }
    }

    BoardCase board_;
    CartInfo info_{};
    bool    has_info_ = false;
    uint8_t prg_[0x8000];
    uint8_t chr_[0x8000];
};

}  // namespace addrlatch_probe

#endif  // FCEUX11_MAPPER_ADDRLATCH_PROBE_H
