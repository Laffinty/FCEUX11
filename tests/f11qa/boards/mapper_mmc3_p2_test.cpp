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
// mapper_mmc3_p2_test.cpp — MMC3 P2 pilot boards (4 / 165 / 134) capability
// locks, driven through the real loader / engine:
//   * golden state bodies for mapper 4 (17 B) and 165 (16 B);
//   * mapper 165's FD power seed drives the CHR mapping and its PPU hook event
//     channel maps CHR chip 0 on a $1FE0 read;
//   * mapper 4's HBlank hook walks the Rust IRQ counter and asserts/releases
//     the CPU IRQ line through the executor's IrqBegin/IrqEnd ops;
//   * mapper 134 is registered (single topology), loads, installs its $6001
//     write handler and reports the 16-byte MapperStrategyA body;
//   * G12 ②③: legacy mmc3.cpp statics alias the Rust process cells (mapper 12
//     load flips isRevB and sets mmc3opts through the shared address), and a
//     same-process second load (mapper 4 -> mapper 134) reproduces legacy's
//     leaked mmc3opts WRAM-window installation.
//   * hook lifetime: on_close nulls GameHBIRQHook / PPU_hook.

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

bool write_minimal_ines_rom(const std::filesystem::path& path, uint32_t mapper) {
    uint8_t hdr[16] = {0};
    hdr[0] = 'N'; hdr[1] = 'E'; hdr[2] = 'S'; hdr[3] = 0x1A;
    hdr[4] = 1;  // 1 x 16 KiB PRG
    hdr[5] = 0;  // CHR-RAM
    hdr[6] = static_cast<uint8_t>((mapper & 0x0F) << 4);
    hdr[7] = static_cast<uint8_t>(mapper & 0xF0);
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(hdr), sizeof(hdr));
    uint8_t prg[16384];
    prg[0] = static_cast<uint8_t>(mapper & 0xFF);
    prg[1] = static_cast<uint8_t>((mapper >> 8) & 0xFF);
    std::memset(prg + 2, 0xEA, sizeof(prg) - 2);
    f.write(reinterpret_cast<const char*>(prg), sizeof(prg));
    return static_cast<bool>(f);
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

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper MMC3 P2 pilot-board lock ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- mapper 4: golden body + hook + IRQ event channel ----------------
    {
        FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mmc3.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 4, "mapper 4 fixture loads");
        if (!gi) return 1;
        check(fceu11::find_mapper(4) != nullptr, "mapper 4 has a registry entry");
        const std::vector<uint8_t> body =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                           : std::vector<uint8_t>{};
        const std::vector<uint8_t> golden = read_body_file("mmc3.bin");
        check(golden.size() == 17, "golden mmc3 body is 17 bytes");
        check(body == golden, "mapper 4 state body matches golden mmc3.bin");
        check(GameHBIRQHook != nullptr, "mapper 4 installs GameHBIRQHook");
        check(PPU_hook == nullptr, "mapper 4 does not install PPU_hook");
        check(GetWriteHandler(0x8000) != nullptr, "$8000 command handler installed");

        // IRQ event channel end to end: latch=1, reload=1, enabled; two HBlank
        // events (reload → count=1, then decrement → 0) assert FCEU_IQEXT.
        X6502_IRQEnd(FCEU_IQEXT);
        X6502_DMW(0xC000, 1);  // IRQLatch
        X6502_DMW(0xC001, 0);  // IRQReload = 1
        X6502_DMW(0xE001, 0);  // IRQa = 1
        GameHBIRQHook();
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
              "first HBlank reload does not assert IRQ yet");
        GameHBIRQHook();
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) != 0,
              "second HBlank asserts FCEU_IQEXT through Rust IrqBegin op");
        X6502_DMW(0xE000, 0);  // ack: IRQEnd + IRQa=0
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
              "$E000 releases the line through Rust IrqEnd op");
        fceu11::CloseGame();
        check(GameHBIRQHook == nullptr, "mapper 4 on_close clears GameHBIRQHook");
    }

    // ---- mapper 165: golden body + 16B + PPU hook event -------------------
    {
        FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper165.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 165, "mapper 165 fixture loads");
        if (!gi) return 1;
        const std::vector<uint8_t> body =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                           : std::vector<uint8_t>{};
        const std::vector<uint8_t> golden = read_body_file("mapper165.bin");
        check(golden.size() == 16, "golden mapper165 body is 16 bytes");
        check(body == golden, "mapper 165 state body matches golden mapper165.bin");
        uint8_t* chrr = fceu11::g_bus.chr_ptr()[0x10];
        check(chrr != nullptr && VPageR[0] == chrr && VPageR[3] == chrr,
              "165 power seeded FD and mapped CHR chip 0x10 at $0000-$0FFF");
        check(PPU_hook != nullptr, "mapper 165 installs PPU_hook");
        // $1FE0 event: EXPREGS[0]=FE; FE body uses DRegBuf[1]=2 → SetChr4(0, 0)
        // mapping chip 0 at $0000.
        PPU_hook(0x1FE0);
        check(fceu11::g_bus.chr_ptr()[0] != nullptr &&
                  VPageR[0] == fceu11::g_bus.chr_ptr()[0],
              "PPU_hook($1FE0) drives the Rust PpuChrRead event into CHR chip 0");
        fceu11::CloseGame();
        check(PPU_hook == nullptr, "mapper 165 on_close clears PPU_hook");
        check(GameHBIRQHook == nullptr, "mapper 165 on_close clears GameHBIRQHook");
    }

    // ---- mapper 134: registration + load + 16-byte default body + $6001 ---
    const std::filesystem::path tmp_rom =
        std::filesystem::temp_directory_path() / "fceux11_p2_mapper134.nes";
    {
        check(fceu11::find_mapper(134) != nullptr,
              "mapper 134 is registered (single topology)");
        check(write_minimal_ines_rom(tmp_rom, 134),
              "wrote the synthetic mapper 134 ROM");
        if (uint8_t* opts = process_opts()) *opts = 0;
        if (uint8_t* rev = process_revb()) {
            *reinterpret_cast<int32_t*>(rev) = 1;
        }
        FCEUGI* gi = fceu11::LoadGame(tmp_rom.string().c_str(), 1, true);
        check(gi != nullptr && gi->mappernum == 134,
              "mapper 134 loads through the registry");
        if (!gi) return 1;
        const std::vector<uint8_t> body =
            fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                           : std::vector<uint8_t>{};
        check(body.size() == 16, "mapper 134 state body is 16 bytes");
        check(body.size() >= 4 && body[0] == 0x86 && body[1] == 0 &&
                  body[2] == 0 && body[3] == 0,
              "mapper 134 body starts with mapper_number 134 (LE)");
        check(GetWriteHandler(0x6001) != nullptr,
              "mapper 134 installed its $6001 write handler");
        check(GameHBIRQHook != nullptr, "mapper 134 installs GameHBIRQHook");
        check(PPU_hook == nullptr, "mapper 134 does not install PPU_hook");
        fceu11::CloseGame();
    }

    // ---- G12 ②③: process cells shared with legacy + second-load leak ------
    {
        uint8_t* opts = process_opts();
        uint8_t* rev = process_revb();
        check(opts != nullptr && rev != nullptr,
              "process cells are ABI-accessible");
        if (!opts || !rev) return 1;

        // Legacy mapper 12 writes the shared statics: mmc3opts |= 1 and isRevB=0.
        *opts = 0;
        *reinterpret_cast<int32_t*>(rev) = 1;
        FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_mapper12.nes", 1, true);
        check(gi != nullptr && gi->mappernum == 12, "legacy mapper 12 loads");
        check((*opts & 1) != 0,
              "legacy GenMMC3_Init OR-ed the shared mmc3opts cell (G12 ②)");
        check(*reinterpret_cast<int32_t*>(rev) == 0,
              "legacy Mapper12_Init wrote the shared isRevB cell (G12 ②)");
        fceu11::CloseGame();

        // Rust mapper 165 writes the same mmc3opts cell (bit1) and leaves revB.
        *opts = 0;
        *reinterpret_cast<int32_t*>(rev) = 1;
        gi = fceu11::LoadGame("fixtures/mapper_mapper165.nes", 1, true);
        check(gi != nullptr, "Rust mapper 165 loads");
        check((*opts & 1) != 0,
              "Rust Mmc3 init OR-ed the shared mmc3opts cell");
        check(*reinterpret_cast<int32_t*>(rev) == 1,
              "Rust mapper 165 leaves isRevB untouched");
        fceu11::CloseGame();

        // Same-process second load: mapper 4 leaves mmc3opts bit1 set; a
        // subsequent mapper 134 (wram=0) therefore installs the $6000 window
        // handlers from the leaked bit, exactly like legacy GenMMC3Power.
        gi = fceu11::LoadGame("fixtures/mapper_mmc3.nes", 1, true);
        check(gi != nullptr && (*opts & 1) != 0,
              "mapper 4 sets mmc3opts bit1");
        fceu11::CloseGame();
        gi = fceu11::LoadGame(tmp_rom.string().c_str(), 1, true);
        check(gi != nullptr, "mapper 134 reloads after mapper 4");
        check(GetReadHandler(0x6000) == &CartBR &&
                  GetWriteHandler(0x6000) == &CartBW,
              "leaked mmc3opts bit1 installs the $6000 WRAM window on mapper 134 (G12 ③)");
        check((*opts & 1) != 0, "mmc3opts bit1 survives the second load");
        fceu11::CloseGame();

        // Control: a clean mapper 134 load (mmc3opts=0) does NOT install the
        // window.
        *opts = 0;
        gi = fceu11::LoadGame(tmp_rom.string().c_str(), 1, true);
        check(gi != nullptr, "clean mapper 134 load");
        check(GetWriteHandler(0x6000) != &CartBW,
              "fresh mapper 134 (mmc3opts=0) has no $6000 CartBW window");
        fceu11::CloseGame();
    }

    std::error_code ec;
    std::filesystem::remove(tmp_rom, ec);
    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_gate.pass, g_gate.fail);
    printf("RESULT: %s\n", g_gate.fail == 0 ? "PASSED" : "FAILED");
    return g_gate.fail == 0 ? 0 : 1;
}
