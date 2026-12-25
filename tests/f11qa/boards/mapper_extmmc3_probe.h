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
// mapper_extmmc3_probe.h — the external MMC3-derived boards' fingerprint probe.
//
// The external boards (the 28 files that still call the legacy MMC3 kernel)
// have almost no anchors: six of them have a golden_mapper/*.bin, seven
// have a mapper_byte_diff case, and the rest have nothing but a load
// assertion.  The plan (docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md,
// section 4 P0) therefore requires an anchor to be captured from the legacy
// implementation before any of them is migrated.
//
// This probe is that capture.  It drives a board the way the loader does —
// the board's own *_Init symbol, then its Power, then a fixed write
// sequence, then its Reset — and records the resulting bus state.
//
// What the probe records per step:
//   * the 16 CPU pages of $8000-$FFFF (2 KiB each) as the CONTENT the page
//     maps to (not a pointer — a pointer leaks the heap layout),
//   * the 8 PPU CHR pages ($0000-$1FFF, 1 KiB each) the same way,
//   * the CHR-RAM flag of every chip, as a 32-bit mask.
//
// The content is made identifiable by the fill pattern: the probe's own PRG
// buffer has one distinct byte per 8 KiB bank and its CHR buffer one distinct
// byte per 1 KiB page.  A page that does not point into the probe's buffer
// (the board mapped its own CHR-RAM, or the window is unmapped) is recorded
// as "----".  That makes the fingerprint independent of the engine's pointer
// arithmetic and of the board's own buffer addresses — it pins the mapping
// decision, which is exactly what a migration has to preserve.
//
// The probe calls the board's public Init symbol, which the migration keeps
// (the plan's constraint 7: the board-level Init symbols are kept): a
// fingerprint captured here therefore stays comparable after the board moves
// to Rust.

#ifndef FCEUX11_MAPPER_EXTMMC3_PROBE_H
#define FCEUX11_MAPPER_EXTMMC3_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler
#include "bus.h"       // fceu11::g_bus
#include "cart.h"      // CartInfo
#include "ines.h"      // the iNES-side Init prototypes
#include "unif.h"      // the UNIF-side Init prototypes

// The legacy MMC3 kernel's file-scope registers (src/boards/mmc3.cpp).
//
// The legacy boards share EXPREGS / DRegBuf / MMC3_cmd / ... across carts,
// so a board whose Power does NOT clear them inherits whatever the
// previous board left behind.  A real run loads one board per process,
// where those registers start zeroed; the probe drives 32 boards in one
// process, so it has to reproduce that or the capture freezes the
// previous board's leftovers as this board's initial state.
//
// The Rust side keeps the same values in per-context cells (fresh, zeroed
// at every Init), so zeroing them here makes both sides start from the
// same state.  The two PROCESS-level cells (mmc3opts / isRevB) are
// deliberately NOT reset: they are shared by both sides by design
// (plan Q5 = a), so both accumulate identically.
extern uint8 MMC3_cmd;
extern uint8 A000B;
extern uint8 A001B;
extern uint8 EXPREGS[8];
extern uint8 DRegBuf[8];
extern uint8 kt_extra;
extern uint8 IRQCount, IRQLatch, IRQa, IRQReload;

namespace extmmc3_probe {

/// The low-area read handler the probe installs: a defined value for boards
/// whose read handler peeks at the bus.
inline uint8 read_lo(uint32 A) {
    // A defined, address-dependent value: BMW8544 latches $6a / $ff through
    // this handler into EXPREGS[1] / EXPREGS[2], so a constant 0 would hide
    // the read side effect.  Only BMW8544 reads these pages.
    return static_cast<uint8>((A & 0xFF) ^ 0xA5);
}

/// Zero the legacy kernel's file-scope registers (see above).
inline void reset_legacy_registers() {
    std::memset(EXPREGS, 0, sizeof(EXPREGS));
    std::memset(DRegBuf, 0, sizeof(DRegBuf));
    MMC3_cmd = 0;
    A000B = 0;
    A001B = 0;
    kt_extra = 0;
    IRQCount = 0;
    IRQLatch = 0;
    IRQa = 0;
    IRQReload = 0;
}

/// One board under test.
struct BoardCase {
    const char* mapper;         // the iNES mapper number as text, "-" when none
    int         mapper_number;  // the same number as an int (0 when there is none)
    const char* unif;           // the UNIF board name (nullptr when it has none)
    const char* name;           // a human-readable label
    void      (*init)(CartInfo*);  // the board's Init symbol
    const char* writes;         // the board-specific writes ("addr:value;...")
};

/// The boards the external MMC3 family is made of.
///
/// The list is the 22 board files that had no golden_mapper/*.bin at all
/// (the plan's section 2.4 list), with the multi-Init files expanded
/// (8237 x2, bs4xxxr x2, coolboy x3, fk23c x2) => 28 Init entries, plus
/// the six Init entries whose only anchor was the 16-byte **cart** body
/// (189 / 121 / 187 / H2288 / FK23C / FK23CA): that body pins the cart, not
/// the board's mapping decisions, so those boards get a mapping-level
/// anchor here as well => 32 Init entries.
///
/// 116 (UNLSL12_Init) is deliberately not here: it is not one of the 28
/// legacy-kernel callers, it has its own VRC2/MMC3/MMC1 implementation, and
/// it already has both a golden and two byte-diff cases.
inline const std::vector<BoardCase>& boards() {
    static const std::vector<BoardCase> kBoards = {
        // --- group 1: no wrap override (P1) --------------------------------
        {"238", 238, "603-5052", "603-5052", UNL6035052_Init, "4020:01"},
        {"219", 219, nullptr,   "a9746",     UNLA9746_Init,   "8000:01"},
        {"-",   0,   "KOF97",   "KOF97",     UNLKOF97_Init,   "8000:01;C000:01"},
        // --- group 2: one wrap override (P2) -------------------------------
        {"258", 258, "158B",    "158B",      UNL158B_Init,    "5000:01"},
        {"189", 189, nullptr,   "mapper 189", Mapper189_Init,  "5000:01"},
        {"208", 208, nullptr,   "mapper 208", Mapper208_Init,  "4800:01;6800:01;5000:01"},
        {"259", 259, "F-15",    "F-15",      BMCF15_Init,     "6000:01"},
        {"123", 123, "H2288",   "H2288",     UNLH2288_Init,   "5000:01"},
        {"-",   0,   "SA-9602B", "SA-9602B", SA9602B_Init,   "8000:01"},
        {"-",   0,   "SHERO",   "SHERO",     UNLSHeroes_Init, "4100:01"},
        {"14",  14,  "SL1632",  "SL1632",    UNLSL1632_Init,  "4100:01"},
        // --- group 3: two or three wrap overrides (P3) ---------------------
        {"121", 121, nullptr,   "mapper 121", Mapper121_Init, "5000:01"},
        {"187", 187, nullptr,   "mapper 187", Mapper187_Init, "5000:01;8000:02"},
        {"199", 199, nullptr,   "mapper 199", Mapper199_Init, "8000:01"},
        {"-",   0,   "411120-C", "411120-C", BMC411120C_Init, "6000:01"},
        {"215", 215, "8237",    "8237",      UNL8237_Init,    "5000:01"},
        {"215", 215, "8237A",   "8237A",     UNL8237A_Init,   "5000:01"},
        {"-",   0,   "830118C", "830118C",   BMC830118C_Init, "6800:01"},
        {"-",   0,   "8-IN-1",  "8-IN-1",    BMC8IN1_Init,    "8000:01"},
        {"-",   0,   "DRAGONFIGHTER", "DRAGONFIGHTER", UNLBMW8544_Init, "6000:01"},
        {"-",   0,   "BS-400R", "BS-400R",   BS400R_Init,     "6000:01;8000:01"},
        {"-",   0,   "BS-4040R", "BS-4040R", BS4040R_Init,   "6000:01;8000:01"},
        {"-",   0,   "COOLBOY", "COOLBOY",   COOLBOY_Init,    "5000:01;6000:01"},
        {"-",   0,   "MINDKIDS", "MINDKIDS", MINDKIDS_Init,  "5000:01;6000:01"},
        {"268", 268, nullptr,   "mapper 268 (AA6023)", AA6023_Init, "5000:01;6000:01"},
        {"-",   0,   "10-24-C-A1", "10-24-C-A1", BMC1024CA1_Init, "6000:01"},
        {"-",   0,   "81-01-31-C", "81-01-31-C", BMC810131C_Init, "6000:01"},
        {"176", 176, "FK23C",   "FK23C",     BMCFK23C_Init,   "5000:01"},
        {"176", 176, "FK23CA",  "FK23CA",    BMCFK23CA_Init,  "5000:01"},
        {"260", 260, "HPxx",    "HPxx",      BMCHPxx_Init,    "5000:01"},
        {"-",   0,   "Super24in1SC03", "Super24in1SC03", Super24_Init, "5000:01"},
        {"-",   0,   "T-227-1", "T-227-1",   BMCT2271_Init,  "6040:01"},
    };
    return kBoards;
}

/// One CPU write.
struct Write {
    uint32_t addr;
    uint8_t  value;
};

/// The write every board gets, on top of its own writes.
///
/// These are the MMC3 register writes: the command register, three data
/// registers and the two IRQ registers.  A board that installs its own
/// handler over one of these windows gets its own handler called instead —
/// which is the point: the probe must observe what the board actually does.
inline const std::vector<Write>& base_writes() {
    static const std::vector<Write> kWrites = {
        {0x8000, 0x46},   // CMD: PRG mode 1, CHR mode 0, IRQ disable
        {0x8001, 0x0A},   // PRG bank 10
        {0x8002, 0x01},   // CHR bank 1
        {0x8003, 0x02},   // CHR bank 2
        {0xC000, 0x06},   // IRQ latch
        {0xC001, 0x00},   // IRQ reload
    };
    return kWrites;
}

/// One hex digit, or -1 when the character is not a hex digit.
inline int hex_value(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

/// The board-specific writes, parsed from the board's `writes` string.
///
/// The addresses and the values are HEX ("4020:01" means $4020 <- 1),
/// like every other address in this family.  P0's first version parsed
/// them as DECIMAL, which turned "4020" into $0FB4 and dropped every
/// write whose address contained a hex letter (KOF97's "C000:01").  The
/// extra writes then landed outside the board's own window, so the anchor
/// did not exercise the handler it was written for -- and 603-5052's
/// protection register was never touched at all.
inline std::vector<Write> extra_writes(const BoardCase& board) {
    std::vector<Write> out;
    const char* p = board.writes;
    while (p && *p) {
        uint32_t addr = 0;
        int digits = 0;
        while (hex_value(*p) >= 0) {
            addr = addr * 16 + static_cast<uint32_t>(hex_value(*p));
            ++p;
            ++digits;
        }
        if (digits == 0 || *p != ':') break;
        ++p;
        uint32_t value = 0;
        digits = 0;
        while (hex_value(*p) >= 0) {
            value = value * 16 + static_cast<uint32_t>(hex_value(*p));
            ++p;
            ++digits;
        }
        if (digits == 0) break;
        out.push_back(Write{addr, static_cast<uint8_t>(value)});
        if (*p == ';') ++p;
    }
    return out;
}

/// The address the probe reads back through the board's OWN read handler,
/// or 0 when the board has no read path the mapping snapshot cannot see.
///
/// 603-5052 answers reads in $4020-$7FFF with its protection register
/// (EXPREGS[0]).  That register is invisible in the page/CHR snapshot, so
/// without this read the board's only behaviour would stay unanchored.
inline uint32_t read_probe_addr(const BoardCase& board) {
    if (board.unif && std::strcmp(board.unif, "603-5052") == 0) return 0x4020u;
    if (board.unif && std::strcmp(board.unif, "158B") == 0) return 0x5000u;
    // SHERO answers a read at $4100 with its DIPSW byte, which the board's
    // Reset toggles -- so the read-back has to happen AFTER the reset.
    if (board.unif && std::strcmp(board.unif, "SHERO") == 0) return 0x4100u;
    // External plan P3 (group 3): the remaining boards with a read handler
    // the mapping snapshot cannot see.  Matched by name, because 121 / 187
    // have no UNIF board name.
    if (std::strcmp(board.name, "mapper 121") == 0) return 0x5000u;
    if (std::strcmp(board.name, "mapper 187") == 0) return 0x5000u;
    if (std::strcmp(board.name, "DRAGONFIGHTER") == 0) return 0x6000u;
    if (std::strcmp(board.name, "HPxx") == 0) return 0x5000u;
    if (std::strcmp(board.name, "T-227-1") == 0) return 0x8000u;
    return 0u;
}

/// One byte as two hex digits.
inline std::string hex_byte(uint8_t value) {
    static const char kDigits[] = "0123456789abcdef";
    std::string out(2, '0');
    out[0] = kDigits[(value >> 4) & 0x0F];
    out[1] = kDigits[value & 0x0F];
    return out;
}

/// The bus state after one step, as a compact string.
struct Snapshot {
    std::string text;
};

/// Drives one board over the fixed sequence and records the bus state.
class Driver {
public:
    /// The PRG buffer: one distinct byte per 8 KiB bank.
    ///
    /// 512 KiB (64 banks) is enough for every board in the family: the
    /// largest one asks the kernel for 2 MiB, but the kernel's own mask
    /// (PRGmask8[0] &= (prg >> 13) - 1) never lets a board reach past
    /// 64 banks of an 8 KiB-granular window.
    static constexpr size_t kPrgSize = 512 * 1024;
    /// The CHR buffer: one distinct byte per 1 KiB page (256 pages).
    static constexpr size_t kChrSize = 256 * 1024;

    explicit Driver(const BoardCase& board)
        : board_(board), prg_(kPrgSize, 0), chr_(kChrSize, 0) {
        // T-227-1's read handler redirects the low four address bits to its
        // reset flag, so a bank-constant fill cannot tell the redirected read
        // from the plain one.  XOR the low nibble into the byte: the snapshot
        // reads each 2 KiB page at offset 0, where the low nibble is 0, so
        // every page-start value (all other boards included) is unchanged,
        // while a read at $8008 returns a different byte from one at $8000.
        const bool fine_fill = board_.name && std::strcmp(board_.name, "T-227-1") == 0;
        for (size_t i = 0; i < kPrgSize / 0x2000; ++i) {
            const int bank = 0x40 + static_cast<int>(i & 0x3F);
            if (fine_fill) {
                for (size_t j = 0; j < 0x2000; ++j) {
                    prg_[i * 0x2000 + j] = static_cast<uint8_t>(bank ^ (j & 0x0F));
                }
            } else {
                std::memset(prg_.data() + i * 0x2000, bank, 0x2000);
            }
        }
        for (size_t i = 0; i < kChrSize / 0x400; ++i) {
            std::memset(chr_.data() + i * 0x400, static_cast<int>(i & 0xFF), 0x400);
        }
    }

    /// Prepare the bus the way the loader does before a board Init runs.
    void setup_bus() {
        SetupCartPRGMapping(0, prg_.data(), static_cast<int>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr_.data(), static_cast<int>(kChrSize), 0);
        // A board's read handler may read the low bus itself (BMW8544 reads
        // $6a / $ff): give those pages a defined handler so the read-back
        // probe gets a deterministic value instead of calling a null one.
        SetReadHandler(0x0000, 0x1FFF, read_lo);
    }

    /// The board's Init — the symbol the migration keeps.
    void init_board() {
        // A fresh process starts with the kernel's registers zeroed; the
        // probe runs many boards in one process, so it has to say so.
        reset_legacy_registers();
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mapper_number = board_.mapper_number;
        info.mirror = 0;
        // A board whose battery flag is on calls info.addSaveGameBuf, which
        // is a CartInfo member and therefore always callable.
        info.battery = (board_.mapper_number == 199) ? 1 : 0;
        board_.init(&info);
        info_ = info;
        has_info_ = true;
    }

    void power() {
        if (has_info_ && info_.Power) info_.Power();
    }

    /// Simulate a CPU write: the board's own handler if it installed one at
    /// that address, the engine's CartBW otherwise.
    void cpu_write(uint32_t addr, uint8_t value) {
        writefunc w = GetWriteHandler(addr);
        if (w) w(addr, value);
    }

    void reset() {
        if (has_info_ && info_.Reset) info_.Reset();
    }

    /// The bus state right now.
    ///
    /// The CPU pages are read through the engine's own addressing rule
    /// (page[A >> 11][A], see CartBR), the CHR pages through the PPU's
    /// (vpage[A >> 10][A]).  What is recorded is the CONTENT the page maps
    /// to, not its address.
    Snapshot snapshot() const {
        Snapshot s;
        s.text.reserve(16 * 4 + 8 * 4 + 8);
        for (int i = 16; i < 32; ++i) {           // $8000-$FFFF
            const uint32_t a = static_cast<uint32_t>(i) << 11;
            append_content(s.text, fceu11::g_bus.page()[i], a, prg_.data(), kPrgSize);
        }
        for (int i = 0; i < 8; ++i) {            // $0000-$1FFF
            const uint32_t a = static_cast<uint32_t>(i) << 10;
            append_content(s.text, fceu11::g_bus.vpage()[i], a, chr_.data(), kChrSize);
        }
        // The CHR-RAM flags of every chip: a board that maps its own CHR-RAM
        // (199, et-100, et-4320, sheroes, super24, FK23CA) shows up here.
        uint32_t mask = 0;
        for (int i = 0; i < 32; ++i) {
            if (fceu11::g_bus.chr_ram()[i]) mask |= (1u << i);
        }
        append_hex(s.text, mask, 8);
        return s;
    }

    const BoardCase& board() const { return board_; }

private:
    static char hex(uint32_t v) {
        return static_cast<char>(v < 10 ? ('0' + v) : ('a' + (v - 10)));
    }

    /// Append the content the page maps to, or "----" when the page does
    /// not point into the probe's buffer.
    static void append_content(std::string& out, const uint8_t* page, uint32_t addr,
                               const uint8_t* base, size_t size) {
        if (!page) {
            out.append("----");
            return;
        }
        const uint8_t* p = page + addr;
        if (p < base || p >= base + size) {
            out.append("----");
            return;
        }
        append_hex(out, *p, 2);
    }

    static void append_hex(std::string& out, uint32_t value, int digits) {
        for (int i = digits - 1; i >= 0; --i) {
            out.push_back(hex((value >> (i * 4)) & 0xF));
        }
    }

    BoardCase board_;
    CartInfo  info_{};
    bool      has_info_ = false;
    std::vector<uint8_t> prg_;
    std::vector<uint8_t> chr_;
};

}  // namespace extmmc3_probe

#endif  // FCEUX11_MAPPER_EXTMMC3_PROBE_H
