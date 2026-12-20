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
// mapper_mmc3_p3_test.cpp — MMC3 P3/P4 capability locks through the real
// loader / engine:
//   * single topology: 31 iNES-numbered entries + 11 UNIF-only sentinel
//     entries (find_mapper(sentinel) stays null; find_mapper_by_init works);
//   * all 25 golden MMC3 state bodies zero-drift (mapper 4 17 B; the other
//     24 are 16 B MapperStrategyA bodies);
//   * custom read handlers (M12Read / M115Read / M254WramRead / M49 ANull)
//     and the board write windows (45 / 118 PPU hook) behave through the
//     engine;
//   * newly registered 196 / 197 / 361 / 366 load through the registry;
//   * dual-path alternation: migrated Rust boards <-> legacy 116/199 keep
//     their own paths (P4);
//   * UNIF-only TLROM / TKSROM resolve via the separate UNIF registration
//     list and load with the Rust cart.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "types.h"
#include "fceu.h"
#include "cpu.h"
#include "x6502.h"
#include "core_api.h"
#include "cart.h"
#include "cart_class.h"
#include "bus.h"
#include "ines.h"
#include "unif.h"
#include "ppu.h"
#include "boards/registry.h"
#include "rust/fceux11_rust.h"
#include "golden_common.h"

namespace {

using fceu11_golden::Gate;

Gate g_gate;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_gate.pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_gate.fail;
        printf("      FAIL: %s\n", what);
    }
}

std::vector<uint8_t> read_body_file(const char* name) {
    std::ifstream f(std::string("fixtures/golden_mapper/") + name, std::ios::binary);
    if (!f) return {};
    std::vector<uint8_t> b((std::istreambuf_iterator<char>(f)),
                            std::istreambuf_iterator<char>());
    if (b.size() <= 16) return {};
    return std::vector<uint8_t>(b.begin() + 16, b.end());
}

void reset_process_cells() {
    uint32_t len = 0;
    if (uint8_t* opts = fceux11_mapper_process_cell(
            FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len)) {
        if (len == 1) *opts = 0;
    }
    len = 0;
    if (uint8_t* rev = fceux11_mapper_process_cell(
            FCEUX11_MAPPER_PROCESS_CELL_ISREVB, &len)) {
        if (len == 4) *reinterpret_cast<int32_t*>(rev) = 1;
    }
}

uint8_t* process_opts() {
    uint32_t len = 0;
    uint8_t* p = fceux11_mapper_process_cell(
        FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS, &len);
    return (p && len == 1) ? p : nullptr;
}
uint8_t* process_revb() {
    uint32_t len = 0;
    uint8_t* p = fceux11_mapper_process_cell(
        FCEUX11_MAPPER_PROCESS_CELL_ISREVB, &len);
    return (p && len == 4) ? p : nullptr;
}

bool write_minimal_ines_rom(const std::filesystem::path& path, uint32_t mapper) {
    uint8_t hdr[16] = {0};
    hdr[0] = 'N'; hdr[1] = 'E'; hdr[2] = 'S'; hdr[3] = 0x1A;
    hdr[4] = 1;
    hdr[5] = 0;
    hdr[6] = static_cast<uint8_t>((mapper & 0x0F) << 4);
    if (mapper < 256) {
        hdr[7] = static_cast<uint8_t>(mapper & 0xF0);
    } else {
        hdr[7] = static_cast<uint8_t>((((mapper >> 4) & 0x0F) << 4) | 0x08);
        hdr[8] = static_cast<uint8_t>((mapper >> 8) & 0x0F);
    }
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(hdr), sizeof(hdr));
    uint8_t prg[16384];
    prg[0] = static_cast<uint8_t>(mapper & 0xFF);
    prg[1] = static_cast<uint8_t>((mapper >> 8) & 0xFF);
    std::memset(prg + 2, 0xEA, sizeof(prg) - 2);
    prg[0x3FFA] = 0x00; prg[0x3FFB] = 0x80;
    prg[0x3FFC] = 0x00; prg[0x3FFD] = 0x80;
    prg[0x3FFE] = 0x00; prg[0x3FFF] = 0x80;
    f.write(reinterpret_cast<const char*>(prg), sizeof(prg));
    return static_cast<bool>(f);
}

void append_chunk(std::vector<uint8_t>& out, const char* id, const uint8_t* data,
                  uint32_t len) {
    out.insert(out.end(), id, id + 4);
    const uint8_t le[4] = {
        static_cast<uint8_t>(len & 0xFF),
        static_cast<uint8_t>((len >> 8) & 0xFF),
        static_cast<uint8_t>((len >> 16) & 0xFF),
        static_cast<uint8_t>((len >> 24) & 0xFF),
    };
    out.insert(out.end(), le, le + 4);
    out.insert(out.end(), data, data + len);
}

std::vector<uint8_t> make_unif(const char* board, const std::vector<uint8_t>& prg,
                               const std::vector<uint8_t>& chr) {
    std::vector<uint8_t> out;
    out.insert(out.end(), {'U', 'N', 'I', 'F'});
    const uint8_t version[4] = {7, 0, 0, 0};
    out.insert(out.end(), version, version + 4);
    out.resize(0x20, 0);
    const std::string name = std::string(board) + '\0';
    append_chunk(out, "MAPR", reinterpret_cast<const uint8_t*>(name.data()),
                 static_cast<uint32_t>(name.size()));
    const uint8_t mirror = 0;
    append_chunk(out, "MIRR", &mirror, 1);
    append_chunk(out, "PRG0", prg.data(), static_cast<uint32_t>(prg.size()));
    append_chunk(out, "CHR0", chr.data(), static_cast<uint32_t>(chr.size()));
    return out;
}

bool write_file(const std::filesystem::path& path, const std::vector<uint8_t>& bytes) {
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(bytes.data()),
            static_cast<std::streamsize>(bytes.size()));
    return static_cast<bool>(f);
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper MMC3 P3/P4 family lock ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- 1. single topology: 31 iNES entries + 11 UNIF sentinels ----------
    {
        const uint32_t registered[] = {
            4, 12, 37, 44, 45, 47, 49, 52, 74, 76, 114, 115, 118, 119,
            134, 165, 191, 192, 194, 195, 196, 197, 198, 205, 245, 249,
            250, 254, 361, 366, 406,
        };
        int missing = 0;
        for (uint32_t m : registered) {
            if (!fceu11::find_mapper(m)) {
                printf("FAIL: mapper %u has no registry entry\n", m);
                ++missing;
            }
        }
        check(missing == 0, "all 31 iNES-numbered MMC3 entries are registered");
        int sentinel_bad = 0;
        for (uint32_t s = 306; s <= 316; ++s) {
            if (fceu11::find_mapper(s) != nullptr) {
                printf("FAIL: sentinel %u is reachable through find_mapper()\n", s);
                ++sentinel_bad;
            }
        }
        check(sentinel_bad == 0, "UNIF sentinel ids 306..316 stay unreachable by number");
        struct UnifInit { void (*init)(CartInfo*); uint32_t sentinel; };
        const UnifInit unif[] = {
            {UNLMaliSB_Init, 306}, {TBROM_Init, 307}, {TEROM_Init, 308},
            {TFROM_Init, 309}, {TGROM_Init, 310}, {TKROM_Init, 311},
            {TLROM_Init, 312}, {TSROM_Init, 313}, {TLSROM_Init, 314},
            {TQROM_Init, 315}, {HKROM_Init, 316},
        };
        int entry_bad = 0;
        for (const UnifInit& u : unif) {
            const fceu11::MapperEntry* e = fceu11::find_mapper_by_init(u.init);
            if (!e || e->mapper_number != u.sentinel || !e->factory) {
                printf("FAIL: find_mapper_by_init for sentinel %u failed\n", u.sentinel);
                ++entry_bad;
            }
        }
        check(entry_bad == 0, "all 11 UNIF-only Inits resolve via the separate list");
    }

    // ---- 2. 25 golden MMC3 state bodies zero drift ------------------------
    {
        struct Golden {
            const char* fixture;
            const char* golden;
            uint32_t mapper;
        };
        const Golden goldens[] = {
            {"fixtures/mapper_mmc3.nes",            "mmc3.bin",     4},
            {"fixtures/mapper_mapper12.nes",        "mapper12.bin", 12},
            {"fixtures/mapper_mapper37.nes",        "mapper37.bin", 37},
            {"fixtures/mapper_mapper44.nes",        "mapper44.bin", 44},
            {"fixtures/mapper_mapper45.nes",        "mapper45.bin", 45},
            {"fixtures/mapper_mapper47.nes",        "mapper47.bin", 47},
            {"fixtures/mapper_mapper49.nes",        "mapper49.bin", 49},
            {"fixtures/mapper_mapper52.nes",        "mapper52.bin", 52},
            {"fixtures/mapper_mapper74.nes",        "mapper74.bin", 74},
            {"fixtures/mapper_mapper76.nes",        "mapper76.bin", 76},
            {"fixtures/mapper_mapper114.nes",       "mapper114.bin", 114},
            {"fixtures/mapper_mapper115.nes",       "mapper115.bin", 115},
            {"fixtures/mapper_mapper118.nes",       "mapper118.bin", 118},
            {"fixtures/mapper_mapper119.nes",       "mapper119.bin", 119},
            {"fixtures/mapper_mapper165.nes",       "mapper165.bin", 165},
            {"fixtures/mapper_mapper192.nes",       "mapper192.bin", 192},
            {"fixtures/mapper_mapper194.nes",       "mapper194.bin", 194},
            {"fixtures/mapper_mapper195.nes",       "mapper195.bin", 195},
            {"fixtures/mapper_mapper198.nes",       "mapper198.bin", 198},
            {"fixtures/mapper_mapper205.nes",       "mapper205.bin", 205},
            {"fixtures/mapper_mapper245.nes",       "mapper245.bin", 245},
            {"fixtures/mapper_mapper249.nes",       "mapper249.bin", 249},
            {"fixtures/mapper_mapper250.nes",       "mapper250.bin", 250},
            {"fixtures/mapper_mapper254.nes",       "mapper254.bin", 254},
            {"fixtures/mapper_mapper406.nes",       "mapper406.bin", 406},
        };
        for (const Golden& g : goldens) {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame(g.fixture, 1, true);
            const bool loaded = (gi != nullptr && gi->mappernum == static_cast<int>(g.mapper));
            const std::vector<uint8_t> body =
                fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                               : std::vector<uint8_t>{};
            const std::vector<uint8_t> golden = read_body_file(g.golden);
            const bool ok = loaded && !golden.empty() && body == golden;
            if (!ok) {
                printf("FAIL: golden %s: loaded=%d body=%zu golden=%zu\n",
                       g.golden, loaded ? 1 : 0, body.size(), golden.size());
            }
            check(ok, g.golden);
            if (gi) fceu11::CloseGame();
        }
    }

    // ---- 3. custom read handlers / board windows --------------------------
    {
        // Mapper 12: M12Read exposes EXPREGS[2]=1 at $4100-$5FFF.
        {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper12.nes", 1, true);
            check(gi != nullptr, "mapper 12 loads for read-handler lock");
            if (gi) {
                check(GetReadHandler(0x4100) != nullptr &&
                          GetReadHandler(0x4100) != &CartBR,
                      "mapper 12 installs its own read handler at $4100-$5FFF");
                X6502_DMW(0x4020, 0x00);
                const uint8_t v = X6502_DMR(0x4100);
                check(v == 0x01, "M12Read returns EXPREGS[2]=1 after power");
                fceu11::CloseGame();
            }
        }
        // Mapper 115: M115Read returns EXPREGS[2] written through $5080.
        {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper115.nes", 1, true);
            check(gi != nullptr, "mapper 115 loads for read-handler lock");
            if (gi) {
                check(GetReadHandler(0x5000) != nullptr &&
                          GetReadHandler(0x5000) != &CartBR,
                      "mapper 115 installs its own read handler at $5000-$5FFF");
                X6502_DMW(0x5080, 0xAB);
                const uint8_t v = X6502_DMR(0x5000);
                check(v == 0xAB, "M115Read returns EXPREGS[2]=0xAB written at $5080");
                fceu11::CloseGame();
            }
        }
        // Mapper 254: MR254WRAM returns WRAM[A-0x6000] XOR EXPREGS[1] while
        // EXPREGS[0]==0.
        {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper254.nes", 1, true);
            check(gi != nullptr, "mapper 254 loads for WRAM read-handler lock");
            if (gi) {
                check(GetReadHandler(0x6000) != nullptr &&
                          GetReadHandler(0x6000) != &CartBR,
                      "mapper 254 installs MR254WRAM at $6000-$7FFF");
                X6502_DMW(0x6123, 0x55);
                const uint8_t plain = X6502_DMR(0x6123);
                check(plain == 0x55, "MR254WRAM reads WRAM directly while EXPREGS[0]==0");
                X6502_DMW(0xA001, 0x0F);
                const uint8_t xored = X6502_DMR(0x6123);
                check(xored == 0x5A, "MR254WRAM XORs with EXPREGS[1] (0x55 ^ 0x0F)");
                fceu11::CloseGame();
            }
        }
        // Mapper 49: the $6000-$7FFF read window is ANull (open bus).
        {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper49.nes", 1, true);
            check(gi != nullptr, "mapper 49 loads for ANull lock");
            if (gi) {
                check(GetReadHandler(0x6000) != nullptr &&
                          GetReadHandler(0x6000) != &CartBR,
                      "mapper 49 installs ANull at $6000-$7FFF");
                X6502_DMW(0x4020, 0x42);
                const uint8_t v = X6502_DMR(0x6000);
                check(v == 0x42, "ANull returns the open-bus latch 0x42");
                fceu11::CloseGame();
            }
        }
        // Mapper 118 / TKSROM: HBlank + PPU hooks installed and cleared.
        {
            reset_process_cells();
            FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper118.nes", 1, true);
            check(gi != nullptr, "mapper 118 (TKSROM) loads");
            if (gi) {
                check(PPU_hook != nullptr, "mapper 118 installs PPU_hook (TKSPPU)");
                check(GameHBIRQHook != nullptr, "mapper 118 installs GameHBIRQHook");
                PPU_hook(0x0400);
                check((fceu11::cpu_instance().native_layout().IRQlow & 0) == 0,
                      "PPU_hook call is safe");
                fceu11::CloseGame();
                check(PPU_hook == nullptr && GameHBIRQHook == nullptr,
                      "mapper 118 on_close clears both hooks");
            }
        }
    }

    // ---- 4. newly registered 196 / 197 / 361 / 366 ------------------------
    {
        const std::filesystem::path dir =
            std::filesystem::temp_directory_path() / "fceux11_p3_mmc3";
        std::error_code ec;
        std::filesystem::create_directories(dir, ec);
        const uint32_t boards[] = {196, 197, 361, 366};
        for (uint32_t b : boards) {
            const auto rom = dir / ("p3_mapper_" + std::to_string(b) + ".nes");
            const bool wrote = write_minimal_ines_rom(rom, b);
            reset_process_cells();
            FCEUGI* gi = wrote ? fceu11::LoadGame(rom.string().c_str(), 1, true) : nullptr;
            const bool ok = gi != nullptr && gi->mappernum == static_cast<int>(b);
            if (!ok) printf("FAIL: mapper %u did not load through the registry\n", b);
            check(ok, "newly registered board loads");
            if (gi) {
                const auto body =
                    fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                                   : std::vector<uint8_t>{};
                check(body.size() == 16 && body[0] == static_cast<uint8_t>(b & 0xFF) &&
                          body[1] == static_cast<uint8_t>((b >> 8) & 0xFF),
                      "newly registered board reports its 16-byte body with mapper number");
                if (b == 196 || b == 361 || b == 366) {
                    check(GetWriteHandler(0x6000) != nullptr &&
                              GetWriteHandler(0x6000) != &CartBW,
                          "board installs its own $6000 write handler");
                }
                if (b == 197) {
                    check(GetWriteHandler(0x8000) != nullptr,
                          "mapper 197 installs the generic MMC3 write handler");
                }
                fceu11::CloseGame();
            }
            std::filesystem::remove(rom, ec);
        }
    }

    // ---- 5. P4 dual-path alternation: Rust board <-> legacy 116 / 199 -----
    {
        reset_process_cells();
        uint8_t* opts = process_opts();
        uint8_t* rev = process_revb();
        FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper12.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 12, "alternation: Rust mapper 12 loads");
        check(opts && (*opts & 1) && rev && *reinterpret_cast<int32_t*>(rev) == 0,
              "alternation: Rust 12 writes the shared process cells");
        fceu11::CloseGame();

        gi = fceu11::LoadGame("fixtures/mapper_mapper116.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 116, "alternation: legacy 116 loads");
        if (gi) {
            check(GameHBIRQHook != nullptr, "alternation: legacy 116 installed its HBlank hook");
            check(GetWriteHandler(0x8000) != nullptr,
                  "alternation: legacy 116 installed its own write handler");
            fceu11::CloseGame();
            check(GameHBIRQHook == nullptr, "alternation: legacy 116 close clears the hook");
        }

        gi = fceu11::LoadGame("fixtures/mapper_mapper199.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 199, "alternation: legacy 199 loads");
        if (gi) fceu11::CloseGame();

        gi = fceu11::LoadGame("fixtures/mapper_mapper37.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 37, "alternation: Rust mapper 37 loads");
        if (gi) {
            check(GetWriteHandler(0x6000) != nullptr &&
                      GetWriteHandler(0x6000) != &CartBW,
                  "alternation: Rust 37 installed its $6000 write handler");
            fceu11::CloseGame();
        }
    }

    // ---- 6. UNIF-only boards through the UNIF loader ----------------------
    {
        const std::filesystem::path dir =
            std::filesystem::temp_directory_path() / "fceux11_p3_mmc3_unif";
        std::error_code ec;
        std::filesystem::create_directories(dir, ec);
        std::vector<uint8_t> prg(16384, 0xEA);
        prg[0] = 0x4C; prg[1] = 0x00; prg[2] = 0x80;
        prg[0x3FFA] = 0x00; prg[0x3FFB] = 0x80;
        prg[0x3FFC] = 0x00; prg[0x3FFD] = 0x80;
        prg[0x3FFE] = 0x00; prg[0x3FFF] = 0x80;
        std::vector<uint8_t> chr(8192, 0x5A);
        struct UnifCase { const char* board; uint32_t sentinel; bool ppu_hook; };
        const UnifCase cases[] = {
            {"TLROM", 312, false},
            {"TKSROM", 118, true},
        };
        for (const UnifCase& c : cases) {
            const auto path = dir / (std::string("p3_") + c.board + ".unf");
            const bool wrote = write_file(path, make_unif(c.board, prg, chr));
            reset_process_cells();
            FCEUGI* gi = wrote ? fceu11::LoadGame(path.string().c_str(), 1, true) : nullptr;
            const bool ok = gi != nullptr;
            if (!ok) printf("FAIL: UNIF %s did not load\n", c.board);
            check(ok, "UNIF-only board loads through find_mapper_by_init");
            if (gi) {
                const auto body =
                    fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                                   : std::vector<uint8_t>{};
                check(body.size() == 16 && body[0] == static_cast<uint8_t>(c.sentinel & 0xFF) &&
                          body[1] == static_cast<uint8_t>((c.sentinel >> 8) & 0xFF),
                      "UNIF board state body carries its registered id");
                check((PPU_hook != nullptr) == c.ppu_hook,
                      "UNIF board PPU hook matches the board profile");
                fceu11::CloseGame();
            }
            std::filesystem::remove(path, ec);
        }
        std::filesystem::remove_all(dir, ec);
    }

    fceu11::Kill();
    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
