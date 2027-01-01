/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2026 FCEUX11 Contributors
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

// Security P0 worker A -- regression lock for ApplyIPS() in src/file.cpp.
//
//   S-01  A zero-length RLE record (size == 0) made the old
//         `do { *start=b; start++; } while(--size);` underflow to 0xFFFF
//         and write 65,536 bytes past the end of the heap scratch buffer.
//   S-13  Unchecked fgetc() EOF (-1) was sign-extended into the size field,
//         so a tiny truncated .ips deterministically rewrote the ROM.
//   N-01  buf = FCEU_malloc(fp->size) was never freed after the copying
//         EMUFILE_MEMORY(buf, size) constructor took its own copy.  Leaks are
//         not observable in this non-debug-CRT build -- see SEC-P0-A.md.
//
// Legs:
//   A1  zero-length RLE (13-byte structural IPS: PATCH+offset+0000+0000+fill)
//       -> no crash, ROM bytes unchanged, size unchanged.
//   A2  truncated normal-patch length (EOF at the second length fgetc)
//       -> ROM unchanged, size unchanged.
//   A3  truncated RLE length -> ROM unchanged, size unchanged.
//   A4  truncated RLE fill byte -> ROM unchanged, size unchanged.
//   A5  valid normal patch -> bytes patched at offset, size unchanged.
//   A6  valid non-zero RLE patch -> filled at offset, size unchanged.
//   A7  valid patch extending past the ROM end -> buffer grows, new bytes
//       zero-filled then patched.
//
// Mutation legs (see docs/plans/agent/SEC-P0-A.md):
//   M1  restore `do { ... } while(--size)` on the RLE branch -> A1 goes red.
//   M2  drop the EOF check on the patch-size fgetc pair -> A2 goes red.
//   M3  drop the EOF check on the RLE fill-byte fgetc -> A4 goes red.

#include <cstdio>
#include <cstdint>
#include <cstddef>
#include <cstring>
#include <filesystem>
#include <string>
#include <vector>

#ifdef _WIN32
#include <process.h>
#define FCEUX11_GETPID _getpid
#else
#include <unistd.h>
#define FCEUX11_GETPID getpid
#endif

#include "types.h"
#include "file.h"
#include "emufile.h"

// Defined in src/file.cpp; no public header declares it (it is only called
// from FCEU_fopen there).  Declared here to drive it directly with a tmpfile.
void ApplyIPS(FILE *ips, FCEUFILE* fp);

static int failures = 0;

#define CHECK(cond, msg)                                     \
    do {                                                     \
        if (cond) {                                          \
            std::printf("PASS: %s\n", msg);                  \
        } else {                                             \
            std::printf("FAIL: %s\n", msg);                  \
            failures++;                                      \
        }                                                    \
    } while (0)

struct IpsResult {
    std::vector<uint8_t> rom;
    size_t declared_size = 0;
};

static std::vector<uint8_t> make_rom()
{
    // 64 bytes of a non-trivial pattern so a stray overwrite is visible.
    std::vector<uint8_t> rom(64);
    for (size_t i = 0; i < rom.size(); ++i)
        rom[i] = static_cast<uint8_t>(0x10 + ((i * 7) & 0x3F));
    return rom;
}

static IpsResult run_ips(const std::vector<uint8_t>& ips_bytes,
                         const std::vector<uint8_t>& rom_in)
{
    static int seq = 0;
    const std::filesystem::path p =
        std::filesystem::temp_directory_path() /
        ("fceux11_sec_p0_a_" + std::to_string(FCEUX11_GETPID()) + "_" +
         std::to_string(seq++) + ".ips");

    FILE* wf = std::fopen(p.string().c_str(), "wb");
    if (!wf) {
        std::printf("FAIL: cannot create temp ips %s\n", p.string().c_str());
        failures++;
        return IpsResult();
    }
    if (!ips_bytes.empty())
        std::fwrite(ips_bytes.data(), 1, ips_bytes.size(), wf);
    std::fclose(wf);

    FILE* ips = std::fopen(p.string().c_str(), "rb");

    std::vector<std::byte> backing(rom_in.size());
    for (size_t i = 0; i < rom_in.size(); ++i)
        backing[i] = static_cast<std::byte>(rom_in[i]);

    FCEUFILE* fp = new FCEUFILE();
    fp->stream = new EMUFILE_MEMORY(&backing);  // non-owning of backing
    fp->size = rom_in.size();

    ApplyIPS(ips, fp);  // takes ownership of `ips` and closes it

    IpsResult r;
    r.declared_size = fp->size;
    EMUFILE_MEMORY* ms = dynamic_cast<EMUFILE_MEMORY*>(fp->stream);
    if (ms) {
        std::byte* b = ms->buf();
        const size_t n = ms->size();
        r.rom.resize(n);
        for (size_t i = 0; i < n; ++i)
            r.rom[i] = static_cast<uint8_t>(std::to_integer<unsigned int>(b[i]));
    } else {
        std::printf("FAIL: stream is not EMUFILE_MEMORY after ApplyIPS\n");
        failures++;
    }
    delete fp;

    std::error_code ec;
    std::filesystem::remove(p, ec);
    return r;
}

static std::vector<uint8_t> with_prefix(const char* patch,
                                        const std::vector<uint8_t>& tail)
{
    std::vector<uint8_t> out(patch, patch + 5);
    out.insert(out.end(), tail.begin(), tail.end());
    return out;
}

int main()
{
    const std::vector<uint8_t> base = make_rom();

    // ---- A1: S-01 zero-length RLE record -------------------------------
    // "PATCH" + offset 0x000004 + patch size 0x0000 (RLE) + RLE size
    // 0x0000 + one fill byte 0x41.  Structural length = 13 bytes (the
    // contract prose says 11 but the explicit field list sums to 13).
    {
        const std::vector<uint8_t> ips = {
            'P','A','T','C','H',
            0x00, 0x00, 0x04,      // offset 4 (<= ROM size)
            0x00, 0x00,            // patch size 0 -> RLE record
            0x00, 0x00,            // RLE length 0
            0x41                   // fill byte
        };
        const IpsResult r = run_ips(ips, base);
        CHECK(ips.size() == 13, "A1a fixture is 13 bytes (PATCH+3+2+2+1)");
        CHECK(r.declared_size == base.size(), "A1b zero-length RLE leaves ROM size unchanged");
        CHECK(r.rom == base, "A1c zero-length RLE leaves ROM bytes unchanged");
    }

    // ---- A2: S-13 truncated normal-patch length -------------------------
    // PATCH + offset 2 + one length byte 0x00, then EOF (9 bytes).
    // Old code: second fgetc returns -1 -> size 0xFFFF -> ROM grows to
    // 65537 and is zero-filled.
    {
        const std::vector<uint8_t> ips = {
            'P','A','T','C','H',
            0x00, 0x00, 0x02,
            0x00                   // truncated: low length byte missing
        };
        const IpsResult r = run_ips(ips, base);
        CHECK(r.declared_size == base.size(), "A2a truncated length keeps ROM size");
        CHECK(r.rom == base, "A2b truncated length leaves ROM bytes unchanged");
    }

    // ---- A3: S-13 truncated RLE length ----------------------------------
    // PATCH + offset 2 + 0x0000 (RLE) + one RLE-length byte 0x00, then EOF.
    {
        const std::vector<uint8_t> ips = {
            'P','A','T','C','H',
            0x00, 0x00, 0x02,
            0x00, 0x00,            // patch size 0 -> RLE
            0x00                   // truncated: low RLE length byte missing
        };
        const IpsResult r = run_ips(ips, base);
        CHECK(r.declared_size == base.size(), "A3a truncated RLE length keeps ROM size");
        CHECK(r.rom == base, "A3b truncated RLE length leaves ROM bytes unchanged");
    }

    // ---- A4: S-13 truncated RLE fill byte -------------------------------
    // PATCH + offset 2 + 0x0000 (RLE) + 0x0004 (RLE length) + EOF (no fill).
    // Old code: b = fgetc() = -1 (0xFF) and wrote 4 bytes at offset 2.
    {
        const std::vector<uint8_t> ips = {
            'P','A','T','C','H',
            0x00, 0x00, 0x02,
            0x00, 0x00,            // patch size 0 -> RLE
            0x00, 0x04             // RLE length 4, fill byte missing
        };
        const IpsResult r = run_ips(ips, base);
        CHECK(r.declared_size == base.size(), "A4a truncated fill byte keeps ROM size");
        CHECK(r.rom == base, "A4b truncated fill byte leaves ROM bytes unchanged");
    }

    // ---- A5: valid normal patch -----------------------------------------
    {
        const std::vector<uint8_t> ips = with_prefix("PATCH", {
            0x00, 0x00, 0x02,
            0x00, 0x03,
            0x11, 0x22, 0x33,
            'E','O','F'
        });
        const IpsResult r = run_ips(ips, base);
        std::vector<uint8_t> want = base;
        want[2] = 0x11; want[3] = 0x22; want[4] = 0x33;
        CHECK(r.declared_size == base.size(), "A5a normal patch keeps ROM size");
        CHECK(r.rom == want, "A5b normal patch writes bytes at offset");
    }

    // ---- A6: valid non-zero RLE patch -----------------------------------
    {
        const std::vector<uint8_t> ips = with_prefix("PATCH", {
            0x00, 0x00, 0x04,
            0x00, 0x00,            // patch size 0 -> RLE
            0x00, 0x04,            // RLE length 4
            0x5A,                  // fill byte
            'E','O','F'
        });
        const IpsResult r = run_ips(ips, base);
        std::vector<uint8_t> want = base;
        for (int i = 0; i < 4; ++i) want[4 + i] = 0x5A;
        CHECK(r.declared_size == base.size(), "A6a RLE patch keeps ROM size");
        CHECK(r.rom == want, "A6b RLE patch fills bytes at offset");
    }

    // ---- A7: valid patch extending past the ROM end ---------------------
    {
        const std::vector<uint8_t> ips = with_prefix("PATCH", {
            0x00, 0x00, 0x3E,      // offset 62 of a 64-byte ROM
            0x00, 0x04,            // 4 bytes -> new size 66
            0xDE, 0xAD, 0xBE, 0xEF
        });
        const IpsResult r = run_ips(ips, base);
        std::vector<uint8_t> want = base;
        // The extending patch grows the ROM to 66 bytes; the expectation must
        // be sized to the new end before indexing past the old one (indexing
        // 64/65 on a 64-element vector was an out-of-bounds write in the test).
        want.resize(66, 0x00);
        want[62] = 0xDE; want[63] = 0xAD; want[64] = 0xBE; want[65] = 0xEF;
        CHECK(r.declared_size == 66, "A7a extending patch grows ROM to offset+size");
        CHECK(r.rom == want, "A7b extending patch patches past the old end");
    }

    if (failures == 0)
    {
        std::printf("PASS: security_p0_a_test all legs\n");
        return 0;
    }
    std::printf("FAIL: security_p0_a_test %d leg(s)\n", failures);
    return 1;
}
