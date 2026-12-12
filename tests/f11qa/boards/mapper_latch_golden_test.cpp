// FCEUX11 — datalatch family (mapper 2 / 3 / 7 / 13) behavioural golden.
//
// Plan: docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md, P0.
//
// Purpose
// -------
// Freeze the LEGACY C++ behaviour of the four latch mappers BEFORE any Rust
// code exists.  P4 deletes the legacy implementation, so this frozen
// fingerprint is the only parity oracle that survives deletion — the same
// trick the mapper-0 port used (tests/fixtures/golden_mapper0_fingerprint.json).
//
// The harness is deliberately backend-agnostic: it runs whatever the engine
// does and compares the result against the frozen numbers.  P2 adds a backend
// switch; from then on the SAME binary compares the legacy path and the Rust
// path against the SAME fingerprint, which is exactly the A/B the plan wants.
// No test code has to change between the two backends.
//
// Capture mode
// ------------
//   FCEUX11_LATCH_GOLDEN_CAPTURE=1  writes a CANDIDATE fingerprint to
//   fixtures/golden_mapper_latch_fingerprint.captured.json
//
// The candidate goes to a SEPARATE file on purpose: an env var that
// overwrites the committed baseline in place can silently destroy the parity
// oracle (and a CI config that ever set it would do exactly that).  Review
// the candidate, then copy it over the baseline by hand.
//
// Never regenerate the fingerprint against a modified implementation: a drift
// is a regression, not a new baseline.  The capture was taken on 2026-12-08
// from the untouched legacy C++ code.
//
// Why synthetic ROMs
// ------------------
// The repo's tests/fixtures/mapper_{uxrom,cnrom,axrom,cprom}.nes are 16 KiB
// NOP sleds: they never write the latch, so a fingerprint built on them would
// only cover the power-on mapping and would have no teeth against the write
// path, bus conflict or the iNES 2.0 branches.  Each case here therefore
// builds its own ROM with a real program that writes 0x00..0x1F to $8000.
//
// ROM shapes (see layout_info()):
//   UNROM  4x16K PRG, CHR-RAM      program in the LAST 16K bank ($C000 is fixed)
//   CNROM  2x16K PRG (fixed 32K), 4x8K CHR-ROM
//   ANROM  2x32K PRG (whole $8000-$FFFF switches!), CHR-RAM
//   CPROM  2x16K PRG (fixed 32K), 4x8K CHR-ROM
// ANROM switches the whole 32 KiB, so the program is duplicated into BOTH
// 32 KiB banks at the same offset; otherwise a latch write would replace the
// running code.
//
// Harness rules carried over from the mapper-0 golden test (both were real
// false reds there):
//   * Every case gets its own Initialize()/Kill().
//   * The PRNG is seeded explicitly before each load, and battery loading is
//     disabled, so RAMInitOption 3 is reproducible.
//
// The savestate hash masks the ROM path before hashing: the ROM lives in the
// system temp directory, and a path embedded in the savestate would make the
// fingerprint machine-specific.
//
// Probes (all of them read what the CPU sees, not backend internals):
//   1. frame stream hash  — every emulated frame's 256x240 buffer
//   2. last frame hash
//   3. PRG window hash     — $8000-$FFFF through ARead, at power and at the end
//   4. CHR window hash     — $0000-$1FFF through ARead, at power and at the end
//   5. $6000 window hash    — $6000-$7FFF through ARead (cases that have a
//                             WRAM window).  NOTE: on the non-NES-2 path this
//                             window is NOT the cart WRAM (the mapper never
//                             maps it there) — it is whatever the engine's
//                             page table holds.  The cart WRAM is pinned by
//                             the savestate hash instead.
//   6. mapper state body   — Cart::save_mapper_state(), 17 bytes
//   7. savestate hash      — FCEUSS_SaveMS to memory
//   8. nametable layout    — the PPU-visible vnapage[] mirror mode
//
// Mutation map (each one-line revert must turn the named leg red):
//   M1  bus conflict: always mask (or never mask)  -> U3 / C4 PRG window red
//   M2  resync reuses power (resets latche)         -> savestate roundtrip red
//   M3  the iNES 2.0 branch also registers "WRAM"   -> C3/C4 savestate length red
//   M4  UNROM's state mirror byte is hardcoded      -> U1 state body red
//   M5  power misses one handler install             -> the case's window red
//   M6  the WRAM fill (FCEU_MemoryRand) is dropped  -> WRAM red on options 1/3

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "driver.h"
#include "cart.h"
#include "cart_class.h"
#include "ines.h"
#include "sound.h"
#include "state.h"        // FCEUSS_SaveMS
#include "emufile.h"      // EMUFILE_MEMORY
#include "bus.h"          // ARead / BWrite dispatch tables
#include "ppu.h"          // NTARAM + vnapage aliases (bound to g_ppu members)
#include "driver_callbacks.h"  // fceu11::register_driver (error / message sinks)
#include "drivers/common/nes_shm.h"

// The harness pieces shared with the mapper-0 golden test: fnv1a, read_file,
// field_after, the assertion printers, diff_bytes, mask_in_place, hex8 and the
// headless setup. P1 moved them here so a fix cannot land in one copy and miss
// the other.
#include "golden_common.h"

using namespace fceu11_golden;

namespace {

constexpr const char* kGoldenPath = "fixtures/golden_mapper_latch_fingerprint.json";
// The capture writes a CANDIDATE, never the committed baseline.  See the
// "Capture mode" note at the top of this file.
constexpr const char* kCapturePath =
    "fixtures/golden_mapper_latch_fingerprint.captured.json";
constexpr const char* kCaptureEnv = "FCEUX11_LATCH_GOLDEN_CAPTURE";
constexpr int kRamInitSeed = 0x1234;

// ---------------------------------------------------------------------------
// Case table
// ---------------------------------------------------------------------------

enum class Layout {
    Unrom, Cnrom, Axrom, Cprom,
    // P3: generic shapes for the rest of the family. The program and its
    // vectors are duplicated into every 16 KiB bank (`dup_program`), so these
    // only carry the bank counts.
    Gen64Chr,   // 64 KiB PRG, 16 KiB CHR-ROM
    Gen64Ram,   // 64 KiB PRG, CHR-RAM
};

struct CaseSpec {
    const char* id;
    Layout      layout;
    uint32_t    mapper;
    bool        nes2;
    int         submapper;
    uint8_t     ram_byte;     // NES 2.0 byte 10: low nibble = PRG-RAM shift,
                               // high nibble = PRG-NVRAM (battery) shift
    bool        battery;      // header byte 6 bit 1
    bool        vertical;     // header byte 6 bit 0 (1 = vertical mirroring)
    bool        wram;         // the case is expected to have a WRAM window
    int         option;       // RAMInitOption
    int         frames;
    // P2: use the program variant that also writes $6000, which is what makes
    // the CartBW write window observable. Defaults to false, so the 15
    // original cases are untouched.
    bool        writes_6000 = false;
    // P3: the address the program latches through. The 26 P3 boards use eight
    // different write windows, so a case whose program writes $8000 would
    // never reach the latch on most of them (and the case would be toothless).
    uint16_t    write_addr = 0x8000;
    // P3: build a position-independent program and copy it — plus its vectors
    // — into EVERY 16 KiB bank, so whichever bank the board maps at $8000 the
    // program runs. The 16 pre-P3 cases keep the hand-placed program, so their
    // ROMs stay byte-identical.
    bool        dup_program = false;
};

// 15 cases:
//   U1 UNROM iNES 1.0 baseline
//   U2 UNROM iNES 2.0 with PRG-RAM declared -> the iNES 2.0 rule forces WRAM
//   U3 UNROM iNES 2.0 submapper 2           -> bus conflict
//   U4 UNROM iNES 1.0, VERTICAL mirroring   -> the only case whose header
//                                             mirror bit is 1, i.e. the only
//                                             case that exercises the
//                                             "mirror_raw == 1" INPUT of
//                                             UNROM's derivation.  The
//                                             OUTPUT byte is 0x00 for every
//                                             header: legacy's derivation is
//                                             dead code (R20) and the port
//                                             reproduces that.
//   C1 CNROM iNES 1.0 baseline
//   C2 CNROM iNES 1.0, RAMInitOption 1       -> 0xFF WRAM fill
//   C3 CNROM iNES 2.0                         -> the iNES 2.0 branch (no "WRAM" tag)
//   C4 CNROM iNES 2.0 submapper 2             -> bus conflict + iNES 2.0 branch
//   C5 CNROM iNES 1.0 + battery               -> the non-iNES 2.0 battery branch
//   C6 CNROM iNES 2.0 + battery PRG-NVRAM     -> the iNES 2.0 battery branch
//   A1 ANROM iNES 1.0 baseline
//   A2 ANROM iNES 1.0, RAMInitOption 1       -> 0xFF WRAM fill
//   A3 ANROM iNES 2.0                         -> the iNES 2.0 branch
//   A4 ANROM iNES 1.0, RAMInitOption 3       -> xoroshiro128+ WRAM fill
//   P1 CPROM iNES 1.0 baseline
//
// ⚠️ There is deliberately NO UNIF case here, although the UNIF loader routes
// UNROM / CNROM / ANROM / CPROM to the very same Init functions.  A UNIF case
// was built and measured on 2026-12-10 and it cannot work today, for three
// reasons that are all loader defects rather than latch-family behaviour
// (registered as R21 / R22 / R23 in the migration plan):
//   * the Rust UNIF parser reads the chunk id's 4th byte as a BINARY chip
//     index, so a standard file's "PRG0" / "CHR0" chunks are dropped and the
//     cartridge ends up with no ROM at all;
//   * the UNIF loader builds the cart for mapper 0 and never initialises it,
//     so its power routine fails with "power without a context";
//   * the shared mapper-init-failure flag is only cleared by NROM_Init, so
//     one failed UNIF load poisons every load after it.
// Fixing those is a behaviour change for every UNIF ROM and belongs to its
// own batch — see the plan's R16 entry.
const CaseSpec kCases[] = {
    {"U1", Layout::Unrom, 2,  false, 0, 0x00, false, false, false, 0, 60},
    {"U2", Layout::Unrom, 2,  true,  0, 0x01, false, false, true,  0, 60},
    {"U3", Layout::Unrom, 2,  true,  2, 0x00, false, false, false, 0, 60},
    {"U4", Layout::Unrom, 2,  false, 0, 0x00, false, true,  false, 0, 60},
    {"C1", Layout::Cnrom, 3,  false, 0, 0x00, false, false, true,  0, 60},
    {"C2", Layout::Cnrom, 3,  false, 0, 0x00, false, false, true,  1, 60},
    {"C3", Layout::Cnrom, 3,  true,  0, 0x00, false, false, true,  0, 60},
    {"C4", Layout::Cnrom, 3,  true,  2, 0x00, false, false, true,  0, 60},
    {"C5", Layout::Cnrom, 3,  false, 0, 0x00, true,  false, true,  0, 60},
    {"C6", Layout::Cnrom, 3,  true,  0, 0x71, true,  false, true,  0, 60},
    {"A1", Layout::Axrom, 7,  false, 0, 0x00, false, false, true,  0, 60},
    {"A2", Layout::Axrom, 7,  false, 0, 0x00, false, false, true,  1, 60},
    {"A3", Layout::Axrom, 7,  true,  0, 0x00, false, false, true,  0, 60},
    {"A4", Layout::Axrom, 7,  false, 0, 0x00, false, false, true,  3, 60},
    {"P1", Layout::Cprom, 13, false, 0, 0x00, false, false, false, 0, 60},
    // P2: CNROM iNES 1.0 with a WRAM window, running the program variant that
    // also writes $6000.  It is the only case that can tell whether `power()`
    // installed the `CartBW` write window on `$6000-$7FFF`; the other 15 never
    // write there, so deleting that op left them all green (plan §8.8).
    {"W1", Layout::Cnrom, 3,  false, 0, 0x00, false, false, true,  0, 60, true},
    // ---- P3: one case per P3 board -------------------------------------
    //
    // Each row names the board's own latch write address, because the family
    // uses eight different windows; a program writing $8000 would never reach
    // the latch on most of these boards.
    //
    // The 11 below are the A class — registered with carts and, for nine of
    // them, pinned by `mapper_byte_diff` goldens.  The B class (13) follows in
    // P3-3, the two UNIF-only boards in `unif_load_test` (P3-4).
    {"M11", Layout::Gen64Chr, 11, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M38", Layout::Gen64Chr, 38, false, 0, 0x00, false, false, false, 0, 60, false, 0x7000, true},
    {"M66", Layout::Gen64Chr, 66, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M70", Layout::Gen64Chr, 70, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M78", Layout::Gen64Chr, 78, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M86", Layout::Gen64Chr, 86, false, 0, 0x00, false, false, false, 0, 60, false, 0x6000, true},
    {"M87", Layout::Gen64Ram, 87, false, 0, 0x00, false, false, false, 0, 60, false, 0x6000, true},
    {"M89", Layout::Gen64Chr, 89, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M93", Layout::Gen64Ram, 93, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M94", Layout::Gen64Ram, 94, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"M97", Layout::Gen64Ram, 97, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    // The 13 B-class boards: unregistered until P3, no cart and no state body
    // before, so these goldens are a new baseline. They cover the remaining
    // windows, the three WRAM boards and both `setchr4` / `setchr8r` users.
    {"B08", Layout::Gen64Ram, 8,   false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"B29", Layout::Gen64Chr, 29,  false, 0, 0x00, false, false, true,  0, 60, false, 0x8000, true},
    {"B101", Layout::Gen64Chr, 101, false, 0, 0x00, false, false, false, 0, 60, false, 0x6000, true},
    {"B107", Layout::Gen64Chr, 107, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"B113", Layout::Gen64Chr, 113, false, 0, 0x00, false, false, false, 0, 60, false, 0x4100, true},
    {"B140", Layout::Gen64Chr, 140, false, 0, 0x00, false, false, false, 0, 60, false, 0x6000, true},
    {"B144", Layout::Gen64Chr, 144, false, 0, 0x00, false, false, false, 0, 60, false, 0x8001, true},
    {"B152", Layout::Gen64Chr, 152, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"B180", Layout::Gen64Ram, 180, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"B184", Layout::Gen64Chr, 184, false, 0, 0x00, false, false, false, 0, 60, false, 0x6000, true},
    {"B203", Layout::Gen64Ram, 203, false, 0, 0x00, false, false, false, 0, 60, false, 0x8000, true},
    {"B240", Layout::Gen64Chr, 240, false, 0, 0x00, false, false, true,  0, 60, false, 0x4020, true},
    {"B241", Layout::Gen64Chr, 241, false, 0, 0x00, false, false, true,  0, 60, false, 0x8000, true},
};
constexpr size_t kCaseCount = sizeof(kCases) / sizeof(kCases[0]);

// ---------------------------------------------------------------------------
// Synthetic ROM builder
// ---------------------------------------------------------------------------

struct RomLayout {
    int prg_banks_16k = 0;
    int chr_banks_8k = 0;                 // 0 => CHR-RAM
    std::vector<size_t> program_offsets;  // PRG offsets the program is written to
    std::vector<size_t> vector_offsets;   // PRG offsets the reset vector is written to
};

RomLayout layout_info(Layout l) {
    RomLayout r;
    switch (l) {
        case Layout::Unrom:
            // 64 KiB PRG; $C000-$FFFF is fixed (setprg16(0xc000, ~0)), so the
            // program lives in the LAST 16 KiB bank.
            r.prg_banks_16k = 4;
            r.chr_banks_8k = 0;
            r.program_offsets = {0xC000};
            r.vector_offsets = {0xFFFA};
            break;
        case Layout::Cnrom:
            // 32 KiB PRG mapped whole at $8000 (setprg32(0x8000, 0)).
            r.prg_banks_16k = 2;
            r.chr_banks_8k = 4;
            r.program_offsets = {0x4000};
            r.vector_offsets = {0x7FFA};
            break;
        case Layout::Axrom:
            // 64 KiB PRG = 2 x 32 KiB; setprg32(0x8000, latche & 0xF) switches
            // the WHOLE $8000-$FFFF, so the program is duplicated into both
            // 32 KiB banks at the same offset.
            r.prg_banks_16k = 4;
            r.chr_banks_8k = 0;
            r.program_offsets = {0x4000, 0xC000};
            r.vector_offsets = {0x7FFA, 0xFFFA};
            break;
        case Layout::Cprom:
            r.prg_banks_16k = 2;
            r.chr_banks_8k = 4;
            r.program_offsets = {0x4000};
            r.vector_offsets = {0x7FFA};
            break;
        // P3 generic shapes: the `dup_program` path fills every bank itself,
        // so the offsets here are unused.
        case Layout::Gen64Chr:
            r.prg_banks_16k = 4;
            r.chr_banks_8k = 2;
            break;
        case Layout::Gen64Ram:
            r.prg_banks_16k = 4;
            r.chr_banks_8k = 0;
            break;
    }
    return r;
}

// The 6502 program, assembled at $C000 in every layout:
//
//   C000  A2 00       LDX #$00
//   C002  8A          TXA
//   C003  8D 00 80    STA $8000        ; latch write
//   C006  E8          INX
//   C007  E0 20       CPX #$20
//   C009  D0 F7       BNE $C002
//   C00B  A9 A5       LDA #$A5
//   C00D  8D 00 80    STA $8000        ; one distinctive write
//   C010  4C 10 C0    JMP $C010
//
// 32 writes of 0x00..0x1F plus a final 0xA5.  For ANROM that is what drives
// the mirror bit (latche >> 4) and for the conflict cases it drives the
// V & CartBR(A) chain.
const uint8_t kProgram[] = {
    0xA2, 0x00,             // LDX #$00
    0x8A,                   // TXA
    0x8D, 0x00, 0x80,       // STA $8000
    0xE8,                   // INX
    0xE0, 0x20,             // CPX #$20
    0xD0, 0xF7,             // BNE $C002
    0xA9, 0xA5,             // LDA #$A5
    0x8D, 0x00, 0x80,       // STA $8000
    0x4C, 0x10, 0xC0,       // JMP $C010
};
constexpr uint16_t kProgramBase = 0xC000;

// The same program, plus a write to $6000 on every iteration (P2).
//
// The 15 original cases never write $6000, so the `CartBW` write window
// `power()` installs on `$6000-$7FFF` had no assertion pinning it: deleting
// that op left every case green (datalatch plan §8.8). This variant is what
// makes the op observable — without the window the writes go nowhere and the
// `win6000` probe hashes different bytes.
//
//   C000  A2 00       LDX #$00
//   C002  8A          TXA
//   C003  8D 00 80    STA $8000        ; latch write
//   C006  8D 00 60    STA $6000        ; WRAM write (the op under test)
//   C009  E8          INX
//   C00A  E0 20       CPX #$20
//   C00C  D0 F4       BNE $C002
//   C00E  A9 A5       LDA #$A5
//   C010  8D 00 80    STA $8000
//   C013  8D 00 60    STA $6000
//   C016  4C 16 C0    JMP $C016
const uint8_t kProgramWrites6000[] = {
    0xA2, 0x00,             // LDX #$00
    0x8A,                   // TXA
    0x8D, 0x00, 0x80,       // STA $8000
    0x8D, 0x00, 0x60,       // STA $6000
    0xE8,                   // INX
    0xE0, 0x20,             // CPX #$20
    0xD0, 0xF4,             // BNE $C002
    0xA9, 0xA5,             // LDA #$A5
    0x8D, 0x00, 0x80,       // STA $8000
    0x8D, 0x00, 0x60,       // STA $6000
    0x4C, 0x16, 0xC0,       // JMP $C016
};

// P3: the position-independent program used by the 26 P3 boards.
//
// It has to run from ANY bank mapping, so it ends with a taken branch instead
// of an absolute `JMP`, and the vectors in every bank point at $8000 where the
// program's first bytes sit.
//
//   0000  A2 00       LDX #$00
//   0002  8A          TXA
//   0003  8D lo hi    STA <addr>     ; latch write
//   0006  E8          INX
//   0007  E0 20       CPX #$20
//   0009  D0 F7       BNE $0002
//   000B  A9 A5       LDA #$A5       ; a distinctive final value
//   000D  8D lo hi    STA <addr>
//   0010  A9 00       LDA #$00       ; Z=1
//   0012  F0 FE       BEQ $0012      ; spin (position independent)
std::vector<uint8_t> make_program(uint16_t addr) {
    const uint8_t lo = static_cast<uint8_t>(addr & 0xFF);
    const uint8_t hi = static_cast<uint8_t>(addr >> 8);
    return {
        0xA2, 0x00,             // LDX #$00
        0x8A,                   // TXA
        0x8D, lo, hi,           // STA addr
        0xE8,                   // INX
        0xE0, 0x20,             // CPX #$20
        0xD0, 0xF7,             // BNE
        0xA9, 0xA5,             // LDA #$A5
        0x8D, lo, hi,           // STA addr
        0xA9, 0x00,             // LDA #$00
        0xF0, 0xFE,             // BEQ *-0
    };
}

// Distinct fill per 16 KiB PRG bank.  The low bits matter: with bus conflict
// on, latche = V & CartBR($8000), so the fill byte of the currently mapped
// bank is what the CPU actually ANDs against.  0x03 / 0x0C / 0x30 / 0xC0 give
// a chain that is clearly different from the no-conflict chain.
const uint8_t kBankFill[8] = {0x03, 0x0C, 0x30, 0xC0, 0x21, 0x42, 0x84, 0x18};

bool write_case_rom(const CaseSpec& s, const std::filesystem::path& path) {
    const RomLayout rl = layout_info(s.layout);

    // ---- header ----------------------------------------------------------
    uint8_t hdr[16] = {0};
    hdr[0] = 'N';
    hdr[1] = 'E';
    hdr[2] = 'S';
    hdr[3] = 0x1A;
    hdr[4] = static_cast<uint8_t>(rl.prg_banks_16k);
    hdr[5] = static_cast<uint8_t>(rl.chr_banks_8k);
    hdr[6] = static_cast<uint8_t>(((s.mapper & 0x0F) << 4) |
                                   (s.battery ? 0x02 : 0x00) |
                                   (s.vertical ? 0x01 : 0x00));
    if (s.nes2) {
        // NES 2.0: byte 7 bits 2-3 = 0b10; byte 8 low nibble = mapper bits
        // 8-11, high nibble = submapper.
        hdr[7] = static_cast<uint8_t>((((s.mapper >> 4) & 0x0F) << 4) | 0x08);
        hdr[8] = static_cast<uint8_t>(((s.mapper >> 8) & 0x0F) | ((s.submapper & 0x0F) << 4));
        // NES 2.0 header byte 10 = PRG-(NV)RAM size (NESdev "NES 2.0" page:
        // low nibble = PRG-RAM shift count, high nibble = PRG-NVRAM shift
        // count, "64 << shift count" bytes).  Byte 11 = CHR-(NV)RAM size, and
        // byte 9 = the upper PRG-ROM size nibble (byte 9 must be 0 for a
        // 4-bank PRG).
        hdr[9] = 0x00;
        hdr[10] = static_cast<uint8_t>(s.ram_byte & 0xFF);
        hdr[11] = 0x01;   // CHR-RAM: 64 << 1 = 128 bytes, padded to 8 KiB
    } else {
        hdr[7] = static_cast<uint8_t>(s.mapper & 0xF0);
    }

    // ---- PRG -------------------------------------------------------------
    const size_t prg_bytes = static_cast<size_t>(rl.prg_banks_16k) * 16384;
    std::vector<uint8_t> prg(prg_bytes);
    for (int b = 0; b < rl.prg_banks_16k; ++b) {
        const uint8_t fill = kBankFill[b & 7];
        std::memset(prg.data() + b * 16384, fill, 16384);
    }
    if (s.dup_program) {
        // P3 generic path: the same position-independent program and the same
        // vectors in every 16 KiB bank, so whichever bank the board maps at
        // $8000 the program runs. The vectors all point at $8000, which is
        // offset 0 of whatever bank is mapped there.
        const std::vector<uint8_t> prog = make_program(s.write_addr);
        if (prog.size() + 6 > 16384) return false;
        for (int b = 0; b < rl.prg_banks_16k; ++b) {
            uint8_t* bank = prg.data() + b * 16384;
            std::memcpy(bank, prog.data(), prog.size());
            // P3 fix (2026-12-13): the padding used to be a constant 0xEA in
            // every bank, which made all four 16 KiB banks **byte-identical**
            // and therefore made the PRG mapping unobservable: mutating
            // mapper 86's latch_init from 0xFF to 0x00 (bank 1 -> bank 0 at
            // power) left the whole fingerprint green. The program ends with
            // `BEQ *-0` — a self-loop inside its own 20 bytes — so nothing
            // past `prog.size()` ever executes and the padding is free to
            // carry the bank's identity. Same helper as the non-dup layouts.
            std::memset(bank + prog.size(), kBankFill[b & 7],
                        16384 - prog.size() - 6);
            bank[0x3FFA] = 0x00; bank[0x3FFB] = 0x80;  // NMI   -> $8000
            bank[0x3FFC] = 0x00; bank[0x3FFD] = 0x80;  // RESET -> $8000
            bank[0x3FFE] = 0x00; bank[0x3FFF] = 0x80;  // IRQ   -> $8000
        }
    } else {
    for (size_t off : rl.program_offsets) {
        // P2: the $6000-writing variant is what makes the CartBW write window
        // observable; every other case keeps the original program byte for
        // byte.
        const uint8_t* prog = s.writes_6000 ? kProgramWrites6000 : kProgram;
        const size_t prog_len =
            s.writes_6000 ? sizeof(kProgramWrites6000) : sizeof(kProgram);
        if (off + prog_len > prg_bytes) return false;
        std::memcpy(prg.data() + off, prog, prog_len);
        // Pad the rest of the bank with 0xEA so a stray execution cannot run
        // into the fill pattern.
        const size_t bank_end = ((off / 16384) + 1) * 16384;
        std::memset(prg.data() + off + prog_len, 0xEA,
                    bank_end - (off + prog_len));
    }
    for (size_t off : rl.vector_offsets) {
        if (off + 6 > prg_bytes) return false;
        prg[off + 0] = 0x00; prg[off + 1] = 0xC0;  // NMI   -> $C000
        prg[off + 2] = 0x00; prg[off + 3] = 0xC0;  // RESET -> $C000
        prg[off + 4] = 0x00; prg[off + 5] = 0xC0;  // IRQ   -> $C000
    }
    }

    // ---- CHR -------------------------------------------------------------
    // Fill per 4 KiB slot so that both setchr8 (8 KiB banks) and setchr4
    // (4 KiB banks) select observably different content.
    std::vector<uint8_t> chr;
    if (rl.chr_banks_8k > 0) {
        chr.assign(static_cast<size_t>(rl.chr_banks_8k) * 8192, 0);
        const size_t slots = chr.size() / 4096;
        for (size_t i = 0; i < slots; ++i) {
            std::memset(chr.data() + i * 4096, static_cast<uint8_t>(0x40 + (i & 0x3F)), 4096);
        }
    }

    // ---- assemble --------------------------------------------------------
    std::vector<uint8_t> file(hdr, hdr + sizeof(hdr));
    file.insert(file.end(), prg.begin(), prg.end());
    file.insert(file.end(), chr.begin(), chr.end());

    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(file.data()),
            static_cast<std::streamsize>(file.size()));
    return static_cast<bool>(f);
}

// ---------------------------------------------------------------------------
// PPU-visible nametable layout probe (same classification as the mapper-210
// mirror test): turns the current vnapage[0..3] pointer table into one of the
// four layouts Ppu::set_mirror_mode produces.
// ---------------------------------------------------------------------------
const char* layout_name() {
    uint8_t* nt  = &NTARAM[0];
    uint8_t* nth = &NTARAM[0x400];
    uint8_t* p0 = vnapage[0];
    uint8_t* p1 = vnapage[1];
    uint8_t* p2 = vnapage[2];
    uint8_t* p3 = vnapage[3];
    if (p0 == nt && p1 == nt && p2 == nt && p3 == nt) return "MI_0";
    if (p0 == nth && p1 == nth && p2 == nth && p3 == nth) return "MI_1";
    if (p0 == nt && p1 == nt && p2 == nth && p3 == nth) return "MI_H";
    if (p0 == nt && p1 == nth && p2 == nt && p3 == nth) return "MI_V";
    return "UNRECOGNIZED";
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

struct Capture {
    std::string id;          // the case id this capture belongs to
    bool loaded = false;
    uint32_t frame_stream = 0;
    uint32_t last_frame = 0;
    uint32_t prg_power = 0;
    uint32_t prg_window = 0;
    uint32_t chr_window = 0;
    uint32_t chr_ppu = 0;
    uint32_t win6000 = 0;
    uint32_t state_body = 0;
    size_t   state_body_len = 0;
    uint32_t savestate = 0;
    size_t   savestate_len = 0;
    uint32_t roundtrip = 0;      // hash of the mapper state after a save->load round trip
    uint32_t battery_cartinfo = 0;   // currCartInfo->SaveGame.size()
    uint32_t battery_cart = 0;       // g_cart->save_games().size()
    std::string mirror_power;
    std::string mirror_final;
    std::vector<uint8_t> state;
    std::vector<uint8_t> prg;
    std::vector<uint8_t> chr;
};

// The gate's counters, plus the id of the case the comparison loop is
// currently in.  A failure line without it cannot be attributed to a case by
// anything but guesswork, and the mutation legs are read exactly by their red
// points.
Gate g_gate;

Capture run_once(const CaseSpec& spec, const std::string& rom_path, bool probe_wram) {
    Capture c;
    c.id = spec.id;

    fceu11::Kill();
    if (!fceu11::Initialize()) {
        printf("      FAIL: Initialize() failed (option=%d)\n", spec.option);
        return c;
    }
    // This test DOES install the engine's error / message sinks: the UNIF
    // loader defects were pinned by reading them, and a silent load failure
    // would only say "did not load".
    headless_setup(true);

    RAMInitOption = spec.option;
    RAMInitSeed = kRamInitSeed;
    disableBatteryLoading = 1;   // keep PowerNES from re-randomising the seed
    xoroshiro128plus_seed(static_cast<unsigned int>(RAMInitSeed));

    FCEUGI* gi = fceu11::LoadGame(rom_path.c_str(), 1, true);
    if (!gi) {
        printf("      FAIL: %s did not load (option=%d)\n", spec.id, spec.option);
        fceu11::Kill();
        return c;
    }
    if (static_cast<uint32_t>(gi->mappernum) != spec.mapper) {
        // Doubles as the "no ROM-correction table collision" assertion: a CRC
        // that the loader rewrites would change the mapper number.
        printf("      FAIL: %s loaded as mapper %d, expected %u\n", spec.id,
               gi->mappernum, spec.mapper);
        fceu11::CloseGame();
        fceu11::Kill();
        return c;
    }
    c.loaded = true;

    // --- power-on state -------------------------------------------------
    c.mirror_power = layout_name();
    {
        std::vector<uint8_t> prg(0x10000 - 0x8000);
        for (uint32_t a = 0x8000; a <= 0xFFFF; ++a) prg[a - 0x8000] = ARead[a](a);
        c.prg_power = fnv1a(prg.data(), prg.size());
    }

    // --- run the program -------------------------------------------------
    uint32_t running = 2166136261u;
    for (int i = 0; i < spec.frames; ++i) {
        uint8* xbuf = nullptr;
        int32* sbuf = nullptr;
        int ssize = 0;
        fceu11::Emulate(&xbuf, &sbuf, &ssize, 0);
        if (xbuf) {
            const uint32_t fh = fnv1a(xbuf, kFrameW * kFrameH);
            running = fnv1a(reinterpret_cast<const uint8_t*>(&fh), sizeof(fh), running);
            c.last_frame = fh;
        }
    }
    c.frame_stream = running;

    // --- final state -----------------------------------------------------
    c.mirror_final = layout_name();
    c.prg.resize(0x10000 - 0x8000);
    for (uint32_t a = 0x8000; a <= 0xFFFF; ++a) c.prg[a - 0x8000] = ARead[a](a);
    c.prg_window = fnv1a(c.prg.data(), c.prg.size());

    {
        std::vector<uint8_t> chr(0x2000);
        for (uint32_t a = 0x0000; a <= 0x1FFF; ++a) chr[a] = ARead[a](a);
        c.chr_window = fnv1a(chr.data(), chr.size());
    }

    if (probe_wram) {
        // NOTE: this is the **$6000-$7FFF window**, not necessarily the cart's
        // WRAM.  Only the boards whose sync emits
        // `setprg8r(0x10, 0x6000, 0)` (CNROM) map the WRAM there; on the
        // non-NES-2 path `SetupCartPRGMapping` only registers the chip, so
        // the window keeps whatever `Bus::reset_mapping` put there (the
        // open-bus `nothing` neighbourhood, src/bus.cpp:320-331).
        // Measured 2026-12-08: CNROM option 1 reads all-0xFF at $6000
        // (the WRAM), ANROM option 1 reads all-0x00 (NOT the WRAM).
        // The cart WRAM itself is pinned by the savestate hash, which
        // carries the "WRAM" ex-state.
        std::vector<uint8_t> wram(0x8000 - 0x6000);
        for (uint32_t a = 0x6000; a <= 0x7FFF; ++a) wram[a - 0x6000] = ARead[a](a);
        c.win6000 = fnv1a(wram.data(), wram.size());
    }

    if (fceu11::g_cart) {
        c.state = fceu11::g_cart->save_mapper_state();
        c.state_body_len = c.state.size();
        c.state_body = fnv1a(c.state.data(), c.state.size());
    }

    // Battery registration, and WHICH container saw it.  The legacy latch
    // boards register the battery buffer in Latch_Init (the init phase),
    // where cart_obj is still null -- so the entry lands in
    // CartInfo::SaveGame only, never in Cart::save_games_.  That distinction
    // is exactly the one mapper0_phase_test locks for mapper 0, and it is the
    // thing a Rust port gets wrong most easily (registering it in power
    // instead of init dual-writes and changes both counts).
    c.battery_cartinfo = currCartInfo ? static_cast<uint32_t>(currCartInfo->SaveGame.size()) : 0;
    c.battery_cart = fceu11::g_cart ? static_cast<uint32_t>(fceu11::g_cart->save_games().size()) : 0;

    EMUFILE_MEMORY ms;
    if (FCEUSS_SaveMS(&ms, 0)) {
        const std::vector<std::byte>* v = ms.get_vec();
        c.savestate_len = v->size();
        std::vector<uint8_t> ss(reinterpret_cast<const uint8_t*>(v->data()),
                                reinterpret_cast<const uint8_t*>(v->data()) + v->size());
        // The ROM lives in the system temp directory.  If the savestate ever
        // embeds the path (or just the file name), the fingerprint would be
        // machine-specific, so both are masked out before hashing.
        mask_in_place(ss, rom_path);
        const size_t slash = rom_path.find_last_of("/\\");
        if (slash != std::string::npos) mask_in_place(ss, rom_path.substr(slash + 1));
        c.savestate = fnv1a(ss.data(), ss.size());

        // --- savestate round trip ----------------------------------------
        //
        // Saving a state proves nothing about the RESTORE path: a broken
        // restore (e.g. a resync that resets the latch byte instead of
        // re-applying the mapping for the restored value) would still save
        // fine.  So load the state back and re-probe: the observable mapper
        // state must come back unchanged.
        EMUFILE_MEMORY reloaded(ss.data(), ss.size());
        if (!FCEUSS_LoadFP(&reloaded, SSLOADPARAM_NOBACKUP)) {
            printf("      FAIL: savestate reload failed\n");
        } else {
            std::vector<uint8_t> prg2(0x10000 - 0x8000);
            for (uint32_t a = 0x8000; a <= 0xFFFF; ++a) prg2[a - 0x8000] = ARead[a](a);
            std::vector<uint8_t> st2;
            if (fceu11::g_cart) st2 = fceu11::g_cart->save_mapper_state();
            const std::string mir = layout_name();
            uint32_t h = fnv1a(prg2.data(), prg2.size());
            h = fnv1a(st2.data(), st2.size(), h);
            h = fnv1a(reinterpret_cast<const uint8_t*>(mir.data()), mir.size(), h);
            c.roundtrip = h;
        }
    } else {
        printf("      FAIL: savestate to memory failed\n");
        c.savestate = 0xDEADBEEF;
    }

    // --- CHR through the PPU --------------------------------------------
    // ARead[$0000-$1FFF] is the CPU-side window and has nothing to do with
    // the CHR bank the mapper selects: setchr8/setchr4 rewrite the PPU's
    // VPageR table, which only the PPU can see.  So the CHR probe has to go
    // through $2006/$2007 — the only path a CPU has to CHR.
    //
    // This runs AFTER the savestate capture on purpose: reading $2007 moves
    // the PPU's VRAM address, and the savestate must describe the state the
    // program left behind, not the state this probe left behind.
    {
        BWrite[0x2006](0x2006, 0x00);
        BWrite[0x2006](0x2006, 0x00);
        std::vector<uint8_t> chr(0x2000);
        for (uint32_t i = 0; i < chr.size(); ++i) chr[i] = ARead[0x2007](0x2007);
        c.chr_ppu = fnv1a(chr.data(), chr.size());
    }

    fceu11::CloseGame();
    fceu11::Kill();
    return c;
}

// ---------------------------------------------------------------------------
// Golden file: a deliberately small JSON reader/writer.  The file is ours,
// flat, and needs one string/number extraction per case; pulling in a JSON
// library for it would add a dependency to the test target for no benefit.
// `read_file` and `field_after` come from golden_common.h; the parsing and the
// capture writer below are this test's own.
// ---------------------------------------------------------------------------

struct GoldenCase {
    std::string id;
    uint32_t frame_stream = 0;
    uint32_t last_frame = 0;
    uint32_t prg_power = 0;
    uint32_t prg_window = 0;
    uint32_t chr_window = 0;
    uint32_t chr_ppu = 0;
    uint32_t win6000 = 0;
    uint32_t state_body = 0;
    size_t   state_body_len = 0;
    uint32_t savestate = 0;
    size_t   savestate_len = 0;
    uint32_t roundtrip = 0;      // hash of the mapper state after a save->load round trip
    uint32_t battery_cartinfo = 0;
    uint32_t battery_cart = 0;
    std::string mirror_power;
    std::string mirror_final;
};

bool parse_golden(const std::string& json, std::vector<GoldenCase>& out,
                  std::string& err) {
    const size_t pos = json.find("\"cases\"");
    if (pos == std::string::npos) {
        err = "no \"cases\" array";
        return false;
    }
    size_t p = pos;
    while (true) {
        const size_t key = json.find("\"case_id\"", p);
        if (key == std::string::npos) break;
        GoldenCase c;
        c.id = field_after(json, key, "case_id");
        c.frame_stream = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "frame_stream").c_str(), nullptr, 16));
        c.last_frame = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "last_frame").c_str(), nullptr, 16));
        c.prg_power = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "prg_power").c_str(), nullptr, 16));
        c.prg_window = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "prg_window").c_str(), nullptr, 16));
        c.chr_window = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "chr_window").c_str(), nullptr, 16));
        c.chr_ppu = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "chr_ppu").c_str(), nullptr, 16));
        c.win6000 = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "win6000").c_str(), nullptr, 16));
        c.state_body = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "state_body").c_str(), nullptr, 16));
        c.state_body_len = static_cast<size_t>(
            std::strtoul(field_after(json, key, "state_body_len").c_str(), nullptr, 10));
        c.savestate = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "savestate").c_str(), nullptr, 16));
        c.savestate_len = static_cast<size_t>(
            std::strtoul(field_after(json, key, "savestate_len").c_str(), nullptr, 10));
        c.roundtrip = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "roundtrip").c_str(), nullptr, 16));
        c.battery_cartinfo = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "battery_cartinfo").c_str(), nullptr, 10));
        c.battery_cart = static_cast<uint32_t>(
            std::strtoul(field_after(json, key, "battery_cart").c_str(), nullptr, 10));
        c.mirror_power = field_after(json, key, "mirror_power");
        c.mirror_final = field_after(json, key, "mirror_final");
        if (c.id.empty()) {
            err = "malformed case entry";
            return false;
        }
        out.push_back(c);
        p = key + 1;
    }
    if (out.empty()) {
        err = "no cases parsed";
        return false;
    }
    return true;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    const char* capture_env = std::getenv(kCaptureEnv);
    const bool capture = capture_env && capture_env[0] == '1';

    printf("=== datalatch family (mapper 2/3/7/13) behavioural golden ===\n");
    printf("mode: %s\n\n", capture ? "CAPTURE" : "compare");

    const std::filesystem::path dir =
        std::filesystem::temp_directory_path() / "f11qa_mapper_latch";
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir, ec);
    if (ec) {
        printf("FAIL: cannot create the fixture directory\n");
        return 1;
    }

    std::vector<Capture> caps;
    std::vector<std::string> rom_paths;

    for (size_t i = 0; i < kCaseCount; ++i) {
        const CaseSpec& spec = kCases[i];
        const std::string filename = std::string("latch_") + spec.id + ".nes";
        const std::filesystem::path path = dir / filename;
        if (!write_case_rom(spec, path)) {
            printf("[%s] FAIL: cannot build the ROM\n", spec.id);
            ++g_gate.fail;
            return 1;
        }
        const std::string rom_path = path.string();
        printf("[%s | mapper %u | %s | submapper %d | RAMInitOption=%d | %d frames]\n",
               spec.id, spec.mapper, spec.nes2 ? "NES 2.0" : "iNES 1.0",
               spec.submapper, spec.option, spec.frames);

        Capture c = run_once(spec, rom_path, spec.wram);
        if (!c.loaded) {
            ++g_gate.fail;
            printf("      FAIL: cartridge did not load\n");
            continue;
        }
        // Informational: the state body's byte 8 is the live latch byte.  If
        // it is still zero, the program never reached the latch and the
        // fingerprint would be toothless for that case.
        if (c.state.size() >= 9 && c.state[8] == 0) {
            printf("      NOTE: latche is still 0 — the latch was never written "
                   "by this case\n");
        }
        caps.push_back(c);
        rom_paths.push_back(rom_path);
    }

    std::filesystem::remove_all(dir, ec);

    // ---------------------------------------------------------------------
    // Capture mode: write the fingerprint.
    // ---------------------------------------------------------------------
    if (capture) {
        std::string out;
        out += "{\n";
        out += "  \"_comment\": [\n";
        out += "    \"FCEUX11 datalatch family (mapper 2/3/7/13) behavioural fingerprint.\",\n";
        out += "    \"Captured 2026-12-08 from the LEGACY C++ implementation\",\n";
        out += "    \"(src/boards/datalatch.cpp), before any Rust code existed.\",\n";
        out += "    \"Do NOT regenerate this against a modified implementation:\",\n";
        out += "    \"a drift is a regression, not a new baseline.\",\n";
        out += "    \"\",\n";
        out += "    \"Each case builds its own ROM (a real program that writes\",\n";
        out += "    \"0x00..0x1F to $8000) and runs N frames after load, with\",\n";
        out += "    \"RAMInitOption = the listed value and a pinned RAMInitSeed of 0x1234\",\n";
        out += "    \"(option 3 draws from xoroshiro128+).\",\n";
        out += "    \"\",\n";
        out += "    \"The PRG / CHR / WRAM hashes are content hashes read through ARead,\",\n";
        out += "    \"i.e. exactly what the CPU sees. The savestate hash is FCEUSS_SaveMS\",\n";
        out += "    \"to memory, with the ROM path masked out so the fingerprint stays\",\n";
        out += "    \"machine-independent.\",\n";
        out += "    \"\",\n";
        out += "    \"See docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md\",\n";
        out += "    \"for the case list and the mutation map.\"\n";
        out += "  ],\n";
        out += "  \"ram_init_seed\": ";
        out += std::to_string(kRamInitSeed);
        out += ",\n";
        out += "  \"cases\": [\n";
        for (size_t i = 0; i < caps.size(); ++i) {
            const Capture& c = caps[i];
            out += "    {\n";
            out += "      \"case_id\": \"" + c.id + "\",\n";
            out += "      \"mapper\": " + std::to_string(kCases[i].mapper) + ",\n";
            out += "      \"nes2\": " + std::to_string(kCases[i].nes2 ? 1 : 0) + ",\n";
            out += "      \"submapper\": " + std::to_string(kCases[i].submapper) + ",\n";
            out += "      \"option\": " + std::to_string(kCases[i].option) + ",\n";
            out += "      \"frames\": " + std::to_string(kCases[i].frames) + ",\n";
            out += "      \"frame_stream\": \"" + hex8(c.frame_stream) + "\",\n";
            out += "      \"last_frame\": \"" + hex8(c.last_frame) + "\",\n";
            out += "      \"prg_power\": \"" + hex8(c.prg_power) + "\",\n";
            out += "      \"prg_window\": \"" + hex8(c.prg_window) + "\",\n";
            out += "      \"chr_window\": \"" + hex8(c.chr_window) + "\",\n";
            out += "      \"chr_ppu\": \"" + hex8(c.chr_ppu) + "\",\n";
            out += "      \"win6000\": \"" + hex8(c.win6000) + "\",\n";
            out += "      \"state_body\": \"" + hex8(c.state_body) + "\",\n";
            out += "      \"state_body_len\": " + std::to_string(c.state_body_len) + ",\n";
            out += "      \"savestate\": \"" + hex8(c.savestate) + "\",\n";
            out += "      \"savestate_len\": " + std::to_string(c.savestate_len) + ",\n";
            out += "      \"roundtrip\": \"" + hex8(c.roundtrip) + "\",\n";
            out += "      \"battery_cartinfo\": " + std::to_string(c.battery_cartinfo) + ",\n";
            out += "      \"battery_cart\": " + std::to_string(c.battery_cart) + ",\n";
            out += "      \"mirror_power\": \"" + c.mirror_power + "\",\n";
            out += "      \"mirror_final\": \"" + c.mirror_final + "\"\n";
            out += (i + 1 == caps.size()) ? "    }\n" : "    },\n";
        }
        out += "  ]\n";
        out += "}\n";

        std::ofstream f(kCapturePath, std::ios::binary | std::ios::trunc);
        if (!f) {
            printf("FAIL: cannot write %s\n", kCapturePath);
            return 1;
        }
        f.write(out.data(), static_cast<std::streamsize>(out.size()));
        f.close();
        printf("\nCAPTURED %s (%zu cases)\n", kCapturePath, caps.size());
        printf("  (candidate only -- the committed baseline %s is untouched;\n"
               "   review it, then copy it over by hand)\n", kGoldenPath);
        for (size_t i = 0; i < caps.size(); ++i) {
            const Capture& c = caps[i];
            printf("  %-3s frame=%s prg=%s chrppu=%s win6000=%s ss=%s/%zu batt=%u/%u mirror=%s->%s\n",
                   c.id.c_str(), hex8(c.frame_stream).c_str(),
                   hex8(c.prg_window).c_str(), hex8(c.chr_ppu).c_str(),
                   hex8(c.win6000).c_str(), hex8(c.savestate).c_str(),
                   c.savestate_len, c.battery_cartinfo, c.battery_cart,
                   c.mirror_power.c_str(), c.mirror_final.c_str());
            printf("       state(%zu) =", c.state_body_len);
            for (size_t k = 0; k < c.state.size(); ++k) {
                printf(" %02X", c.state[k]);
            }
            printf("   (byte 8 = latche)\n");
        }
        return 0;
    }

    // ---------------------------------------------------------------------
    // Compare mode.
    // ---------------------------------------------------------------------
    const std::string json = read_file(kGoldenPath);
    if (json.empty()) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        return 1;
    }
    std::vector<GoldenCase> golden;
    std::string err;
    if (!parse_golden(json, golden, err)) {
        printf("FAIL: cannot parse %s (%s)\n", kGoldenPath, err.c_str());
        return 1;
    }
    printf("golden: %s (%zu cases)\n\n", kGoldenPath, golden.size());

    for (size_t i = 0; i < caps.size(); ++i) {
        const Capture& c = caps[i];
        const GoldenCase* g = nullptr;
        for (const GoldenCase& gc : golden) {
            if (gc.id == c.id) { g = &gc; break; }
        }
        if (!g) {
            ++g_gate.fail;
            printf("[%s] FAIL: no golden entry for this case\n", c.id.c_str());
            continue;
        }
        if (!c.loaded) {
            ++g_gate.fail;
            continue;
        }
        g_gate.case_id = c.id.c_str();
        expect_eq(g_gate, "frame stream hash", c.frame_stream, g->frame_stream);
        expect_eq(g_gate, "last frame hash", c.last_frame, g->last_frame);
        expect_eq(g_gate, "PRG window @power", c.prg_power, g->prg_power);
        expect_eq(g_gate, "PRG window @final", c.prg_window, g->prg_window);
        if (c.prg_window != g->prg_window) diff_bytes("PRG window", c.prg, c.prg);
        expect_eq(g_gate, "CHR window (CPU side)", c.chr_window, g->chr_window);
        expect_eq(g_gate, "CHR window (PPU side)", c.chr_ppu, g->chr_ppu);
        if (c.win6000 != 0 || g->win6000 != 0) expect_eq(g_gate, "$6000 window hash", c.win6000, g->win6000);
        expect_len(g_gate, "state body length", c.state_body_len, g->state_body_len);
        expect_eq(g_gate, "state body hash", c.state_body, g->state_body);
        expect_len(g_gate, "savestate length", c.savestate_len, g->savestate_len);
        expect_eq(g_gate, "savestate hash", c.savestate, g->savestate);
        expect_eq(g_gate, "save->load round trip", c.roundtrip, g->roundtrip);
        expect_eq(g_gate, "battery (CartInfo)", c.battery_cartinfo, g->battery_cartinfo);
        expect_eq(g_gate, "battery (Cart)", c.battery_cart, g->battery_cart);
        expect_str(g_gate, "nametable @power", c.mirror_power, g->mirror_power);
        expect_str(g_gate, "nametable @final", c.mirror_final, g->mirror_final);
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
