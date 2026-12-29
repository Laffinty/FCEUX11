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
// mapper_p3d_anchor_probe.h -- legacy anchor probe for P3 batch-2 worker D.
//
// Scope (all UNIF-only boards; legacy source tree at HEAD 72fb9e7):
//   origF03: 80013-B.cpp, ax5705.cpp, bb.cpp, bs-5.cpp, eh8813a.cpp,
//            gs-2004.cpp, gs-2013.cpp, hp898f.cpp
//   origF04: ks7016.cpp, ks7031.cpp, ks7057.cpp, le05.cpp, t-262.cpp
//   origF43: rt-01.cpp                  origF44: dream.cpp
//   origF45: novel.cpp                  origF46: malee.cpp
//   origF49: sb-2000.cpp
//
// These families have no iNES number and the repo has no .unf fixture, so
// every family gets one frozen behavioural fingerprint captured from the
// legacy implementation here (tests/fixtures/golden_origFxx_fingerprint.txt).
// The probe drives each board through its public Init symbol the way the
// UNIF loader does (bus setup -> Init -> hooks -> Power -> fixed CPU writes
// through the installed handlers -> Reset / state restore -> savestate), and
// records machine-visible state.  Every board is driven in its own fresh
// process because the legacy boards keep file-scope statics.
//
// One snapshot records:
//   p=  the 20 CPU 2 KiB pages $6000-$FFFF as "<chip2hex>:<off6hex>" where
//       chip is the PRG chip the page pointer lands in and off is the byte
//       offset inside that chip's buffer, or "----" when the page is null or
//       outside every registered chip.  Offsets (not bytes) are recorded so
//       uninitialised RAM chips (malee WRAM, sb-2000 512 KiB WRAM) stay
//       deterministic; the read-back bytes come from the r= field below.
//   c=  the 8 PPU 1 KiB pages $0000-$1FFF the same way (CHR chip + offset).
//   m=  the 4 nametable pages (0 / 1 / x) and the PPUNTARAM byte.
//   i=  4 hex digits: (IRQlow & (FCEU_IQFCOUNT | FCEU_IQEXT)) big-endian.
//   x=  PRG chip metadata for chips 0 / 1 / 0x10: "<chip>:<sizehex>:<ram>:
//       <mask2>:<mask4>:<mask8>:<mask16>:<mask32>" or "<chip>:-" when the
//       chip has size 0.  This pins SetupCartPRGMapping calls (malee chip
//       0x10 = 2048 bytes RAM, sb-2000 chip 0x10 = 512 KiB RAM).
//   r=  bytes read through the installed read handlers at the scenario's
//       fixed address list ("--" when the handler is the default one).
//   s=  writes captured by the probe's $4011/$4015 spy (sb-2000's $4027
//       handler forwards to those two APU registers); "none" otherwise.
//   k=  (state steps only) the board's AddExState records in registration
//       order, parsed out of the V2 savestate's type-0x10 chunk:
//       tag:len:payload for payloads <= 64 bytes, tag:len:fnv1a64:head16:
//       tail16 for larger ones.  "NONE" when the board registers nothing.
//
// The PRG probe buffers are 2 MiB each for chips 0 and 1 (1024 x 2 KiB
// pages) and the CHR chip 0 buffer is 512 KiB (512 x 1 KiB pages); bytes
// vary per offset (page index * 0x1D + offset low byte) so CartBR read-back
// values distinguish both the mapped page and the byte offset inside it
// (needed for eh8813a's $40-latched read redirect, which shifts the address
// within a 16-byte block by hw_mode).

#ifndef FCEUX11_MAPPER_P3D_ANCHOR_PROBE_H
#define FCEUX11_MAPPER_P3D_ANCHOR_PROBE_H

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"      // GetWriteHandler / GetReadHandler / GameStateRestore
#include "bus.h"       // fceu11::g_bus, SetupCart*, ResetCartMapping
#include "cart.h"      // CartInfo, setprg*r
#include "unif.h"      // the UNIF-side Init prototypes
#include "state.h"     // FCEUSS_SaveMS
#include "emufile.h"   // EMUFILE_MEMORY
#include "cpu.h"       // fceu11::cpu_instance
#include "x6502.h"     // FCEU_IQEXT / FCEU_IQFCOUNT
#include "ppu.h"       // PPU_hook / GameHBIRQHook* / NTARAM / vnapage / PPUNTARAM

// fceu.cpp (shared engine PRNG, used by rt-01's weak-bit read).
extern void xoroshiro128plus_seed(u32 input);

namespace mapper_p3d_anchor_probe {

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

enum ScenarioId {
    SC_80013B = 0,
    SC_AX5705,
    SC_BB,
    SC_BS5,
    SC_EH8813A,
    SC_GS2004,
    SC_GS2013,
    SC_HP898F,
    SC_KS7016,
    SC_KS7031,
    SC_KS7057,
    SC_LE05,
    SC_T262,
    SC_RT01,
    SC_DREAM,
    SC_NOVEL,
    SC_MALEE,
    SC_SB2000,
    SC_COUNT
};

struct ScenarioInfo {
    int         id;
    const char* key;          // step-label prefix
    const char* family;       // stable key: origF03 / origF04 / origF43 ... origF49
    const char* unif;         // UNIF MAPR board name
    const char* init_symbol;  // public Init symbol the loader calls
    void      (*init)(CartInfo*);
};

inline const std::vector<ScenarioInfo>& scenarios() {
    static const std::vector<ScenarioInfo> k = {
        {SC_80013B,  "80013B",  "origF03", "80013-B",                "BMC80013B_Init",  BMC80013B_Init},
        {SC_AX5705,  "ax5705",  "origF03", "AX5705",                 "UNLAX5705_Init",  UNLAX5705_Init},
        {SC_BB,      "bb",      "origF03", "BB",                     "UNLBB_Init",      UNLBB_Init},
        {SC_BS5,     "bs5",     "origF03", "BS-5",                   "BMCBS5_Init",     BMCBS5_Init},
        {SC_EH8813A, "eh8813a", "origF03", "EH8813A",                "UNLEH8813A_Init", UNLEH8813A_Init},
        {SC_GS2004,  "gs2004",  "origF03", "GS-2004",                "BMCGS2004_Init",  BMCGS2004_Init},
        {SC_GS2013,  "gs2013",  "origF03", "GS-2013",                "BMCGS2013_Init",  BMCGS2013_Init},
        {SC_HP898F,  "hp898f",  "origF03", "HP898F",                 "BMCHP898F_Init",  BMCHP898F_Init},
        {SC_KS7016,  "ks7016",  "origF04", "KS7016",                 "UNLKS7016_Init",  UNLKS7016_Init},
        {SC_KS7031,  "ks7031",  "origF04", "KS7031",                 "UNLKS7031_Init",  UNLKS7031_Init},
        {SC_KS7057,  "ks7057",  "origF04", "KS7057",                 "UNLKS7057_Init",  UNLKS7057_Init},
        {SC_LE05,    "le05",    "origF04", "LE05",                   "LE05_Init",       LE05_Init},
        {SC_T262,    "t262",    "origF04", "T-262",                  "BMCT262_Init",    BMCT262_Init},
        {SC_RT01,    "rt01",    "origF43", "RT-01",                  "UNLRT01_Init",    UNLRT01_Init},
        {SC_DREAM,   "dream",   "origF44", "DREAMTECH01",            "DreamTech01_Init", DreamTech01_Init},
        {SC_NOVEL,   "novel",   "origF45", "NovelDiamond9999999in1", "Novel_Init",      Novel_Init},
        {SC_MALEE,   "malee",   "origF46", "MARIO1-MALEE2",          "MALEE_Init",      MALEE_Init},
        {SC_SB2000,  "sb2000",  "origF49", "SB-2000",                "UNLSB2000_Init",  UNLSB2000_Init},
    };
    return k;
}

/// The AddExState records of one scenario, in legacy registration order.
inline const std::vector<ChunkSpec>& state_chunks(int scenario) {
    static const std::vector<ChunkSpec> kNone = {};
    static const std::vector<ChunkSpec> k80013b = {{"BREG", 1}, {"RREG", 1}, {"RMODE", 1}};
    static const std::vector<ChunkSpec> kAx5705 = {{"IRQC", 1}, {"IRQA", 1}, {"PRG", 2}, {"CHR", 8}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kBb = {{"REG", 1}, {"CHR", 1}};
    static const std::vector<ChunkSpec> kBs5 = {{"PREG", 4}, {"CREG", 4}};
    static const std::vector<ChunkSpec> kEh8813a = {{"ADRL", 2}, {"DATL", 1}, {"HWMO", 1}};
    static const std::vector<ChunkSpec> kGs = {{"REGS", 1}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kHp898f = {{"REGS", 2}};
    static const std::vector<ChunkSpec> kKs7016 = {{"PREG", 1}};
    static const std::vector<ChunkSpec> kKs7031 = {{"REGS", 4}};
    static const std::vector<ChunkSpec> kKs7057 = {{"PRG", 8}, {"MIRR", 1}};
    static const std::vector<ChunkSpec> kLe05 = {{"CHR", 1}};
    static const std::vector<ChunkSpec> kT262 = {{"BANK", 1}, {"BASE", 1}, {"LOCK", 1}, {"MIRR", 1}, {"MODE", 1}};
    static const std::vector<ChunkSpec> kDream = {{"LATC", 1}};
    static const std::vector<ChunkSpec> kNovel = {{"L1", 1}};
    static const std::vector<ChunkSpec> kMalee = {{"WRAM", 2048}};
    static const std::vector<ChunkSpec> kSb2000 = {{"WRAM", 524288}, {"PREG", 8}, {"IRQA", 1}, {"IRQC", 2}, {"IRQL", 2}};
    switch (scenario) {
    case SC_80013B: return k80013b;
    case SC_AX5705: return kAx5705;
    case SC_BB: return kBb;
    case SC_BS5: return kBs5;
    case SC_EH8813A: return kEh8813a;
    case SC_GS2004:
    case SC_GS2013: return kGs;
    case SC_HP898F: return kHp898f;
    case SC_KS7016: return kKs7016;
    case SC_KS7031: return kKs7031;
    case SC_KS7057: return kKs7057;
    case SC_LE05: return kLe05;
    case SC_T262: return kT262;
    case SC_DREAM: return kDream;
    case SC_NOVEL: return kNovel;
    case SC_MALEE: return kMalee;
    case SC_SB2000: return kSb2000;
    default: return kNone;
    }
}

/// Read-back addresses sampled through the installed read handlers.  Every
/// address here is side-effect free (the $4020-$5FFF handler of sb-2000 and
/// the weak-bit ranges of rt-01 are exercised by dedicated steps instead).
inline const std::vector<uint32_t>& read_addrs(int scenario) {
    static const std::vector<uint32_t> kDefault = {0x6000, 0x8000, 0xA000, 0xC000, 0xE000, 0xFFFF};
    static const std::vector<uint32_t> kBB = {0x5FFF, 0x6000, 0x7FFF, 0x8000, 0xC000, 0xFFFF};
    static const std::vector<uint32_t> kEh = {0x6000, 0x8000, 0x8010, 0xC000, 0xE000, 0xFFFF};
    static const std::vector<uint32_t> kGs = {0x6000, 0x8000, 0xC000, 0xFFFF};
    static const std::vector<uint32_t> kHp = {0x6000, 0x8000, 0xC000, 0xE000, 0xF000, 0xFFFF};
    static const std::vector<uint32_t> kKs7031 = {0x6000, 0x6800, 0x7000, 0x7800, 0x8000, 0xF800};
    static const std::vector<uint32_t> kKs7057 = {0x6000, 0x6800, 0x7000, 0x7800, 0x8000, 0xC000};
    static const std::vector<uint32_t> kRt01 = {0x8000, 0xC000, 0xCE7F, 0xCF00, 0xFE7F, 0xFF00};
    static const std::vector<uint32_t> kMalee = {0x6000, 0x6400, 0x6800, 0x7000, 0x7001, 0x77FF, 0x8000};
    static const std::vector<uint32_t> kSb2000 = {0x6000, 0x7001, 0x8000, 0x9000, 0xA000, 0xC000};
    switch (scenario) {
    case SC_BB: return kBB;
    case SC_EH8813A: return kEh;
    case SC_GS2004:
    case SC_GS2013: return kGs;
    case SC_HP898F: return kHp;
    case SC_KS7031: return kKs7031;
    case SC_KS7057: return kKs7057;
    case SC_RT01: return kRt01;
    case SC_MALEE: return kMalee;
    case SC_SB2000: return kSb2000;
    default: return kDefault;
    }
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
inline std::string hex4(uint32_t v) { return hex_digits(v, 4); }
inline std::string hex2(uint32_t v) { return hex_digits(v, 2); }
inline std::string hex_u32(uint32_t v) {
    char buf[16];
    std::snprintf(buf, sizeof(buf), "%x", static_cast<unsigned>(v));
    return std::string(buf);
}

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

/// Writes forwarded through the bus while the probe's $4011/$4015 spy is
/// installed (only sb-2000's $4027 handler does this).
struct SpyWrite {
    uint32_t addr;
    uint8_t  value;
};

inline std::vector<SpyWrite>& spy_writes() {
    static std::vector<SpyWrite> v;
    return v;
}

inline void spy_write(uint32 A, uint8 V) {
    spy_writes().push_back(SpyWrite{A, V});
}

/// Drives one board through its public entry points.
class Driver {
public:
    static constexpr size_t kPrgSize = 2 * 1024 * 1024;   // 1024 x 2 KiB pages
    static constexpr size_t kChrSize = 512 * 1024;         // 512 x 1 KiB pages

    Driver() : prg0_(kPrgSize, 0), prg1_(kPrgSize, 0), chr0_(kChrSize, 0) {
        for (size_t b = 0; b < kPrgSize; ++b) {
            const uint32_t v = static_cast<uint32_t>((b >> 11) * 0x1D + (b & 0xFF));
            prg0_[b] = static_cast<uint8_t>(v & 0xFF);
            prg1_[b] = static_cast<uint8_t>((v + 0x40) & 0xFF);
        }
        for (size_t c = 0; c < kChrSize; ++c) {
            const uint32_t v = static_cast<uint32_t>((c >> 10) * 0x1D + (c & 0xFF) + 0x20);
            chr0_[c] = static_cast<uint8_t>(v & 0xFF);
        }
    }

    /// Prepare the bus and run the board Init, exactly like the UNIF loader.
    void setup_and_init(int scenario) {
        scenario_ = scenario;
        GameHBIRQHook = nullptr;
        GameHBIRQHook2 = nullptr;
        PPU_hook = nullptr;
        GameStateRestore = nullptr;
        fceu11::cpu_instance().set_map_irq_hook(nullptr);
        ResetCartMapping();
        SetupCartPRGMapping(0, prg0_.data(), static_cast<uint32>(kPrgSize), 0);
        SetupCartPRGMapping(1, prg1_.data(), static_cast<uint32>(kPrgSize), 0);
        SetupCartCHRMapping(0, chr0_.data(), static_cast<uint32>(kChrSize), 0);
        const ScenarioInfo& sc = scenarios()[static_cast<size_t>(scenario)];
        CartInfo info;
        std::memset(&info, 0, sizeof(info));
        info.mirror = 0;
        info.battery = 0;
        sc.init(&info);
        info_ = info;
        has_info_ = true;
        if (scenario_ == SC_SB2000) {
            // sb-2000's $4027 handler forwards to the APU registers $4015
            // and $4011 through g_bus.write.  No NES power has run in this
            // probe, so those slots still hold the default handlers; install
            // a pure spy on exactly those two addresses so the forwarding is
            // observable without depending on APU internals.
            SetWriteHandler(0x4011, 0x4011, spy_write);
            SetWriteHandler(0x4015, 0x4015, spy_write);
        }
    }

    void power() {
        if (has_info_ && info_.Power) info_.Power();
    }

    void reset() {
        if (has_info_ && info_.Reset) info_.Reset();
    }

    void state_restore() {
        if (GameStateRestore) GameStateRestore(0);
    }

    void write(uint32_t addr, uint8_t value) {
        writefunc w = GetWriteHandler(static_cast<int32>(addr));
        if (w) w(addr, value);
    }

    uint8_t read(uint32_t addr) {
        readfunc r = GetReadHandler(static_cast<int32>(addr));
        return r ? r(addr) : 0xEE;
    }

    bool installed_write(uint32_t addr) const {
        return GetWriteHandler(static_cast<int32>(addr)) != GetWriteHandler(0);
    }

    bool installed_read(uint32_t addr) const {
        return GetReadHandler(static_cast<int32>(addr)) != GetReadHandler(0);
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

    /// Non-default write / read windows at representative boundary addresses.
    std::string window_summary() const {
        static const uint32_t kW[] = {
            0x4000, 0x4020, 0x4021, 0x4032, 0x4033, 0x4040, 0x4047, 0x4800,
            0x4FFF, 0x5020, 0x5021, 0x5FFF, 0x6000, 0x6004, 0x6800, 0x7000,
            0x77FF, 0x7800, 0x7FFF, 0x8000, 0x8FFF, 0x9000, 0xA000, 0xB000,
            0xBFFF, 0xC000, 0xE000, 0xE004, 0xF000, 0xFFFF
        };
        static const uint32_t kR[] = {
            0x4020, 0x4033, 0x5000, 0x5FFF, 0x6000, 0x67FF, 0x6800, 0x7000,
            0x77FF, 0x7800, 0x7FFF, 0x8000, 0xFFFF
        };
        std::string out = "w=";
        for (uint32_t a : kW) out += installed_write(a) ? '1' : '0';
        out += ";r=";
        for (uint32_t a : kR) out += installed_read(a) ? '1' : '0';
        return out;
    }

    /// PRG chip metadata for chips 0 / 1 / 0x10 (pins SetupCartPRGMapping).
    std::string chip_summary() const {
        static const uint32_t kChips[] = {0u, 1u, 0x10u};
        std::string out;
        for (int i = 0; i < 3; ++i) {
            const uint32_t c = kChips[i];
            if (i) out += ',';
            out += hex2(c);
            out += ':';
            if (fceu11::g_bus.prg_size()[c] == 0) {
                out += '-';
                continue;
            }
            out += hex_u32(fceu11::g_bus.prg_size()[c]);
            out += ':';
            out += fceu11::g_bus.prg_ram()[c] ? '1' : '0';
            out += ':';
            out += hex_u32(fceu11::g_bus.prg_mask2()[c]); out += ':';
            out += hex_u32(fceu11::g_bus.prg_mask4()[c]); out += ':';
            out += hex_u32(fceu11::g_bus.prg_mask8()[c]); out += ':';
            out += hex_u32(fceu11::g_bus.prg_mask16()[c]); out += ':';
            out += hex_u32(fceu11::g_bus.prg_mask32()[c]);
        }
        return out;
    }

    /// Force every mapping away from the board's current state so a state
    /// restore hook has something visible to undo.
    void corrupt() {
        fceu11::g_bus.setprg32(0x8000, 0x20);
        fceu11::g_bus.setprg8(0x6000, 0x30);
        fceu11::g_bus.setprg8(0xC000, 0x31);
        fceu11::g_bus.setprg8(0xE000, 0x32);
        fceu11::g_bus.setchr8(0x10);
        fceu11::g_bus.setmirror(2);
    }

    /// One compact state line (see the header comment for the fields).
    std::string snapshot(bool with_chunks = false, const std::string& extra = std::string()) const {
        std::string out;
        out.reserve(512);
        out += "p=";
        for (int i = 12; i < 32; ++i) {
            if (i > 12) out += ',';
            append_prg_page(out, i);
        }
        out += ";c=";
        for (int i = 0; i < 8; ++i) {
            if (i > 0) out += ',';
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
        out += ";i=";
        {
            const uint32_t irq = fceu11::cpu_instance().native_layout().IRQlow &
                                 (FCEU_IQEXT | FCEU_IQFCOUNT);
            out += hex_byte(static_cast<uint8_t>((irq >> 8) & 0xFF));
            out += hex_byte(static_cast<uint8_t>(irq & 0xFF));
        }
        out += ";x=";
        out += chip_summary();
        out += ";r=";
        const std::vector<uint32_t>& reads = read_addrs(scenario_);
        for (size_t k = 0; k < reads.size(); ++k) {
            if (k) out += ',';
            const uint32_t a = reads[k];
            if (!installed_read(a)) {
                out += "--";
                continue;
            }
            readfunc fn = GetReadHandler(static_cast<int32>(a));
            out += hex_byte(fn ? fn(a) : 0xEE);
        }
        out += ";s=";
        {
            const std::vector<SpyWrite>& sp = spy_writes();
            if (sp.empty()) {
                out += "none";
            } else {
                for (size_t k = 0; k < sp.size(); ++k) {
                    if (k) out += ',';
                    out += hex4(sp[k].addr);
                    out += ':';
                    out += hex_byte(sp[k].value);
                }
            }
        }
        if (with_chunks) {
            out += ";k=";
            out += chunk_summary();
        }
        if (!extra.empty()) {
            out += ';';
            out += extra;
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
        const std::vector<ChunkSpec>& specs = state_chunks(scenario_);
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
                    // Short tags (novel's "L1"): AddExState allocates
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

    CartInfo info_{};
    bool has_info_ = false;
    int scenario_ = 0;
    std::vector<uint8_t> prg0_;
    std::vector<uint8_t> prg1_;
    std::vector<uint8_t> chr0_;
};

/// The fixed write / reset / state sequence over one board's behaviour.
inline std::vector<Step> drive(int scenario) {
    std::vector<Step> steps;
    Driver d;
    d.setup_and_init(scenario);
    steps.push_back({"hooks_init",
                     d.hooks_flags() + ";" + d.window_summary() + ";x=" + d.chip_summary()});
    d.power();
    steps.push_back({"hooks_power", d.window_summary()});
    auto snap = [&](const std::string& label, bool chunks = false,
                    const std::string& extra = std::string()) {
        steps.push_back({label, d.snapshot(chunks, extra)});
    };
    auto w = [&](uint32_t a, uint8_t v) { d.write(a, v); };
    auto restore = [&](const std::string& prefix) {
        d.corrupt();
        snap(prefix + "_corrupt");
        d.state_restore();
        snap(prefix + "_after");
    };

    switch (scenario) {
    case SC_80013B: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x03); snap("w_8000_bios03");
        w(0x8000, 0x35); snap("w_8000_bios35");
        w(0xA000, 0x12); snap("w_a000_rom12_mode1");
        w(0xC000, 0x5A); snap("w_c000_rom5a_mode2");
        w(0xE000, 0xF7); snap("w_e000_romf7_mode3");
        w(0xBFFF, 0x00); snap("w_bfff_rom00_mode1");
        w(0x9FFF, 0x08); snap("w_9fff_bios08_mode1");
        w(0xFFFF, 0x7F); snap("w_ffff_rom7f_mode3");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1");
        w(0x8000, 0x05); snap("after_reset_write");
        d.reset(); snap("reset2");
        snap("state_after_reset", true);
        break;
    }
    case SC_AX5705: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_00");
        w(0x8000, 0x02); snap("w_8000_02");
        w(0x8000, 0x08); snap("w_8000_08");
        w(0x8000, 0x0F); snap("w_8000_0f");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0x8000, 0x12); snap("w_8000_12");
        w(0x8008, 0x01); snap("w_8008_mir1");
        w(0x8008, 0xFE); snap("w_8008_mir0");
        w(0xA000, 0x3C); snap("w_a000_3c");
        w(0xA000, 0xFF); snap("w_a000_ff");
        w(0xA008, 0x0A); snap("w_a008_chr0_lo");
        w(0xA009, 0x03); snap("w_a009_chr0_hi");
        w(0xA00A, 0x07); snap("w_a00a_chr1_lo");
        w(0xA00B, 0x0C); snap("w_a00b_chr1_hi");
        w(0xC000, 0x11); snap("w_c000_chr2_lo");
        w(0xC001, 0x0F); snap("w_c001_chr2_hi");
        w(0xC002, 0x22); snap("w_c002_chr3_lo");
        w(0xC003, 0x0A); snap("w_c003_chr3_hi");
        w(0xC008, 0x33); snap("w_c008_chr4_lo");
        w(0xC009, 0x00); snap("w_c009_chr4_hi");
        w(0xC00A, 0x44); snap("w_c00a_chr5_lo");
        w(0xC00B, 0xFF); snap("w_c00b_chr5_hi");
        w(0xE000, 0x55); snap("w_e000_chr6_lo");
        w(0xE001, 0x06); snap("w_e001_chr6_hi");
        w(0xE002, 0x66); snap("w_e002_chr7_lo");
        w(0xE003, 0xFF); snap("w_e003_chr7_hi");
        w(0xA018, 0x01); snap("w_a018_alias_chr0_lo");
        w(0x8004, 0x77); snap("w_8004_noop");
        w(0x9000, 0x77); snap("w_9000_noop");
        w(0xF00F, 0x77); snap("w_f00f_noop");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_BB: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x05); snap("w_8000_05");
        w(0x9000, 0x02); snap("w_9000_02");
        w(0x8FFF, 0x07); snap("w_8fff_07");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0x7FFF, 0x11); snap("w_7fff_outside");
        w(0x9FFF, 0x04); snap("w_9fff_04");
        w(0x8001, 0x02); snap("w_8001_02");
        w(0xA000, 0x05); snap("w_a000_05");
        w(0xFFFF, 0x00); snap("w_ffff_00");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_BS5: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_chr0");
        w(0x8401, 0x01); snap("w_8401_chr1");
        w(0x8802, 0x02); snap("w_8802_chr2");
        w(0x8C03, 0x03); snap("w_8c03_chr3");
        w(0x8C1F, 0x1F); snap("w_8c1f_chr3_1f");
        w(0xA000, 0x00); snap("w_a000_gate_closed");
        w(0xA010, 0x00); snap("w_a010_prg0_0");
        w(0xA414, 0x04); snap("w_a414_prg1_4");
        w(0xA802, 0x02); snap("w_a802_gate_closed");
        w(0xA813, 0x03); snap("w_a813_prg2_3");
        w(0xAC0F, 0x0F); snap("w_ac0f_gate_closed");
        w(0xAC1F, 0x0F); snap("w_ac1f_prg3_f");
        w(0x9010, 0x10); snap("w_9010_noop");
        w(0xC010, 0x10); snap("w_c010_noop");
        w(0xE010, 0x10); snap("w_e010_noop");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1_dip1");
        w(0xA040, 0x04); snap("w_a040_dip1_gate_closed");
        w(0xA022, 0x02); snap("w_a022_dip1_prg0_2");
        w(0xA435, 0x05); snap("w_a435_dip1_prg1_5");
        d.reset(); snap("reset2_dip2");
        w(0xA810, 0x10); snap("w_a810_dip2_gate_closed");
        w(0xA041, 0x01); snap("w_a041_dip2_prg0_1");
        w(0xA445, 0x05); snap("w_a445_dip2_prg1_5");
        d.reset(); snap("reset3_dip3");
        w(0xA010, 0x10); snap("w_a010_dip3_gate_closed");
        w(0xA887, 0x07); snap("w_a887_dip3_prg2_7");
        d.reset(); snap("reset4_dip0");
        snap("state_after_reset", true);
        break;
    }
    case SC_EH8813A: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x03); snap("w_8000_chr3");
        w(0x8012, 0x05); snap("w_8012_prg2_chr5");
        w(0x80C1, 0x0F); snap("w_80c1_prg1_16k_chr15");
        w(0x8100, 0x07); snap("w_8100_latch_bit8_chr7");
        w(0x8000, 0x02); snap("w_8000_locked");
        w(0x8181, 0x0A); snap("w_8181_locked");
        d.reset(); snap("reset1_hw1");
        w(0x80C4, 0x09); snap("w_80c4_prg4_redirect1");
        w(0x8182, 0x00); snap("w_8182_relatch_redirect_off");
        w(0x8000, 0x03); snap("w_8000_locked_again");
        d.reset(); snap("reset2_hw2");
        w(0x80C4, 0x01); snap("w_80c4_prg4_redirect2");
        d.reset(); snap("reset3_hw3");
        w(0x80C0, 0x01); snap("w_80c0_redirect3");
        snap("state_after_reset", true);
        break;
    }
    case SC_GS2004: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_00");
        w(0x8000, 0x01); snap("w_8000_01");
        w(0x8000, 0x3F); snap("w_8000_3f");
        w(0x8000, 0x40); snap("w_8000_40");
        w(0x8000, 0x7F); snap("w_8000_7f");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0xFFFF, 0x08); snap("w_ffff_08");
        w(0x7FFF, 0xAA); snap("w_7fff_outside");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1_no_sync");
        w(0x8000, 0x05); snap("w_8000_05_after_reset");
        d.reset(); snap("reset2_no_sync");
        snap("state_after_reset", true);
        break;
    }
    case SC_GS2013: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_00");
        w(0x8000, 0x07); snap("w_8000_07");
        w(0x8000, 0x08); snap("w_8000_08");
        w(0x8000, 0x0F); snap("w_8000_0f");
        w(0x8000, 0x10); snap("w_8000_10");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0xFFFF, 0x41); snap("w_ffff_41");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1_no_sync");
        w(0x8000, 0x02); snap("w_8000_02_after_reset");
        d.reset(); snap("reset2_no_sync");
        snap("state_after_reset", true);
        break;
    }
    case SC_HP898F: {
        snap("power");
        snap("state_power", true);
        w(0x6000, 0x12); snap("w_6000_reg0_12");
        w(0x6004, 0xF8); snap("w_6004_reg1_f8");
        w(0x6000, 0x31); snap("w_6000_reg0_31");
        w(0x6000, 0x05); snap("w_6000_reg0_05");
        w(0x6000, 0x27); snap("w_6000_reg0_27");
        w(0x6000, 0x9F); snap("w_6000_reg0_9f");
        w(0x6004, 0x00); snap("w_6004_reg1_00");
        w(0x6004, 0xE8); snap("w_6004_reg1_e8");
        w(0x8000, 0x77); snap("w_8000_outside");
        w(0xA000, 0x77); snap("w_a000_outside");
        w(0xC000, 0x77); snap("w_c000_outside");
        w(0xE000, 0x55); snap("w_e000_reg0_55");
        w(0xE004, 0xB0); snap("w_e004_reg1_b0");
        w(0x7FFF, 0x12); snap("w_7fff_reg1_12");
        w(0x6000, 0x00); snap("w_6000_reg0_00");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1");
        w(0x6004, 0x0C); snap("w_6004_0c");
        d.reset(); snap("reset2");
        snap("state_after_reset", true);
        break;
    }
    case SC_KS7016: {
        snap("power");
        snap("state_power", true);
        w(0xD943, 0x00); snap("w_d943_mask00");
        w(0xD973, 0x00); snap("w_d973_mask30");
        w(0xD947, 0x00); snap("w_d947_mask00");
        w(0xD957, 0x00); snap("w_d957_mask10");
        w(0xD963, 0x00); snap("w_d963_mask20");
        w(0xD977, 0x00); snap("w_d977_mask30");
        w(0xD97F, 0x00); snap("w_d97f_mask30");
        w(0xD903, 0x00); snap("w_d903_mask00");
        w(0xD933, 0x00); snap("w_d933_mask30");
        w(0xD93B, 0x00); snap("w_d93b_mask30");
        w(0xD93F, 0x00); snap("w_d93f_mask30");
        w(0xD800, 0x00); snap("w_d800_nomatch");
        w(0x8000, 0x00); snap("w_8000_nomatch");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_KS7031: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x2A); snap("w_8000_2a");
        w(0x8800, 0x15); snap("w_8800_15");
        w(0x9000, 0x3F); snap("w_9000_3f");
        w(0x9800, 0xFF); snap("w_9800_ff");
        w(0xA000, 0x01); snap("w_a000_01");
        w(0xA800, 0x02); snap("w_a800_02");
        w(0xB000, 0x03); snap("w_b000_03");
        w(0xB800, 0x04); snap("w_b800_04");
        w(0xC000, 0x05); snap("w_c000_05");
        w(0xE000, 0x06); snap("w_e000_06");
        w(0xFFFF, 0x07); snap("w_ffff_07");
        w(0xE800, 0xAB); snap("w_e800_ab");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_KS7057: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x01); snap("w_8000_mir1");
        w(0x8001, 0x00); snap("w_8001_mir0");
        w(0x8002, 0x01); snap("w_8002_mir1");
        w(0x8003, 0x00); snap("w_8003_mir0");
        w(0x9000, 0x01); snap("w_9000_mir1");
        w(0x9001, 0x00); snap("w_9001_mir0");
        w(0x9002, 0x01); snap("w_9002_mir1");
        w(0x9003, 0x00); snap("w_9003_mir0");
        w(0xB000, 0x0A); snap("w_b000_r0_lo");
        w(0xB001, 0x02); snap("w_b001_r0_hi");
        w(0xB002, 0x0B); snap("w_b002_r1_lo");
        w(0xB003, 0x03); snap("w_b003_r1_hi");
        w(0xC000, 0x0C); snap("w_c000_r2_lo");
        w(0xC001, 0x04); snap("w_c001_r2_hi");
        w(0xC002, 0x0D); snap("w_c002_r3_lo");
        w(0xC003, 0x05); snap("w_c003_r3_hi");
        w(0xD000, 0x0E); snap("w_d000_r4_lo");
        w(0xD001, 0x06); snap("w_d001_r4_hi");
        w(0xD002, 0x0F); snap("w_d002_r5_lo");
        w(0xD003, 0x07); snap("w_d003_r5_hi");
        w(0xE000, 0x01); snap("w_e000_r6_lo");
        w(0xE001, 0x08); snap("w_e001_r6_hi");
        w(0xE002, 0x02); snap("w_e002_r7_lo");
        w(0xE003, 0x09); snap("w_e003_r7_hi");
        w(0xB001, 0xFF); snap("w_b001_r0_hi_ff");
        w(0xA000, 0x77); snap("w_a000_noop");
        w(0xF000, 0x77); snap("w_f000_noop");
        snap("state_writes", true);
        d.reset(); snap("reset1_sync_only");
        snap("state_after_reset", true);
        break;
    }
    case SC_LE05: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x01); snap("w_8000_chr1");
        w(0x8000, 0x02); snap("w_8000_chr2");
        w(0x8000, 0xFF); snap("w_8000_ff");
        w(0xFFFF, 0x00); snap("w_ffff_00");
        w(0x8000, 0x03); snap("w_8000_03");
        w(0x6000, 0x11); snap("w_6000_outside");
        snap("state_writes", true);
        break;
    }
    case SC_T262: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x03); snap("w_8000_03");
        w(0x8060, 0x02); snap("w_8060_02");
        w(0x8100, 0x01); snap("w_8100_01");
        w(0x8082, 0x05); snap("w_8082_05");
        w(0x80FF, 0x07); snap("w_80ff_07");
        w(0x8160, 0x00); snap("w_8160_00");
        w(0xA000, 0x04); snap("w_a000_lock");
        w(0x8060, 0x06); snap("w_8060_locked");
        w(0x80FF, 0x01); snap("w_80ff_locked");
        w(0xA200, 0x02); snap("w_a200_locked");
        snap("state_writes", true);
        restore("restore");
        d.reset(); snap("reset1");
        w(0x8002, 0x05); snap("w_8002_05");
        d.reset(); snap("reset2");
        snap("state_after_reset", true);
        break;
    }
    case SC_RT01: {
        snap("power");
        snap("state_power", true);  // k=NONE (rt-01 registers no ex-state)
        // The two weak-bit ranges return 0xF2 | (xoroshiro128plus_next() & 0x0D).
        // Seed the shared engine PRNG to a fixed value so the returned bytes
        // (and the number of PRNG draws) are pinned deterministically.
        xoroshiro128plus_seed(0x12345678u);
        const uint8_t v0 = d.read(0xCE80);
        const uint8_t v1 = d.read(0xCEFF);
        const uint8_t v2 = d.read(0xFE80);
        const uint8_t v3 = d.read(0xFEFF);
        snap("weak_reads", false,
             std::string("w=") + hex_byte(v0) + hex_byte(v1) + hex_byte(v2) + hex_byte(v3));
        break;
    }
    case SC_DREAM: {
        snap("power");
        snap("state_power", true);
        w(0x5020, 0x05); snap("w_5020_05");
        w(0x5020, 0x07); snap("w_5020_07");
        w(0x5020, 0x0F); snap("w_5020_0f");
        w(0x5020, 0x08); snap("w_5020_08");
        w(0x5020, 0x01); snap("w_5020_01");
        w(0x5021, 0x03); snap("w_5021_outside");
        w(0x5000, 0xFF); snap("w_5000_outside");
        w(0xFFFF, 0x02); snap("w_ffff_outside");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_NOVEL: {
        snap("power");
        snap("state_power", true);
        w(0x8000, 0x00); snap("w_8000_latch0");
        w(0x8001, 0xFF); snap("w_8001_latch1");
        w(0x8002, 0xAA); snap("w_8002_latch2");
        w(0x8003, 0x55); snap("w_8003_latch3");
        w(0x8004, 0x11); snap("w_8004_latch4");
        w(0x8007, 0x22); snap("w_8007_latch7");
        w(0x8008, 0x33); snap("w_8008_latch8");
        w(0x80FF, 0x44); snap("w_80ff_latchff");
        w(0xFFFE, 0x99); snap("w_fffe_latchfe");
        w(0x7FFF, 0x01); snap("w_7fff_outside");
        snap("state_writes", true);
        restore("restore");
        break;
    }
    case SC_MALEE: {
        snap("power");
        snap("state_power", true);
        w(0x7000, 0x5A); snap("w_7000_5a");
        w(0x77FF, 0xA5); snap("w_77ff_a5");
        w(0x6000, 0x99); snap("w_6000_nowrite");
        w(0x6800, 0x77); snap("w_6800_nowrite");
        w(0x7000, 0x11); snap("w_7000_11");
        w(0x7001, 0x22); snap("w_7001_22");
        w(0x7800, 0x33); snap("w_7800_nowrite");
        snap("state_writes", true);
        break;
    }
    case SC_SB2000: {
        snap("power");
        snap("state_power", true);
        w(0x4027, 0xFF); snap("w_4027_ff");
        w(0x4027, 0x03); snap("w_4027_03");
        w(0x4032, 0x01); snap("w_4032_01");
        w(0x4040, 0x85); snap("w_4040_85");
        w(0x4041, 0x02); snap("w_4041_02");
        w(0x4042, 0xFF); snap("w_4042_ff");
        w(0x4043, 0x80); snap("w_4043_80");
        w(0x4044, 0xAA); snap("w_4044_aa");
        w(0x4045, 0x55); snap("w_4045_55");
        w(0x4046, 0x11); snap("w_4046_11");
        w(0x4047, 0x22); snap("w_4047_22");
        w(0x4050, 0x77); snap("w_4050_noop");
        w(0x5000, 0x88); snap("w_5000_noop");
        w(0x6000, 0x12); snap("w_6000_wram");
        w(0x7001, 0x34); snap("w_7001_wram");
        w(0x8000, 0x56); snap("w_8000_rom_ignored");
        w(0xBFFF, 0x57); snap("w_bfff_rom_ignored");
        w(0xC000, 0x99); snap("w_c000_default");
        w(0x4040, 0x00); snap("w_4040_00");
        snap("state_writes", true);
        fceu11::cpu_instance().native_layout().IRQlow |= (FCEU_IQFCOUNT | FCEU_IQEXT);
        snap("irq_before_4033");
        {
            const uint8_t r = d.read(0x4033);
            snap("irq_after_4033", false, std::string("q=") + hex_byte(r));
        }
        fceu11::cpu_instance().native_layout().IRQlow |= FCEU_IQFCOUNT;
        snap("irq_before_4033_again");
        {
            const uint8_t r = d.read(0x4033);
            snap("irq_after_4033_again", false, std::string("q=") + hex_byte(r));
        }
        {
            const uint8_t r = d.read(0x4034);
            snap("read_4034_default", false, std::string("q=") + hex_byte(r));
        }
        restore("restore");
        d.reset(); snap("reset1_no_sync");
        snap("state_after_reset", true);
        w(0x4047, 0x07); snap("w_4047_sync_reset_preg");
        d.reset(); snap("reset2_no_sync");
        break;
    }
    default:
        break;
    }
    return steps;
}

}  // namespace mapper_p3d_anchor_probe

#endif  // FCEUX11_MAPPER_P3D_ANCHOR_PROBE_H
