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
// mapper_vrc6_rust_test.cpp -- P2-2: vrc6 (mapper 24) on the Rust backend.
//
// What this test pins:
//
//   * mapper 24 loads with the Rust cart (Vrc6RustCart), mapper_number 24,
//     and its 28-byte save_mapper_state body is byte-identical to the legacy
//     golden tests/fixtures/golden_mapper/vrc6.bin (all zero on the NOP
//     sled fixture);
//   * the 11 ex-state chunks are registered in legacy order: PSG1(8),
//     PSG2(4) (from VRC6_ESI -> region_changed, BEFORE StateRegs), then
//     PRG(2), CHR(8), MIRR(1), IRQA(1), IRQD(1), IRQL(1), IRQC(4), CYCC(4),
//     IRQM(1);
//   * the write handler ($8000-$FFFF, id 112) is installed: bank / mirror /
//     IRQ register writes land in the Rust cells and are visible in the
//     28-byte body;
//   * the per-instruction CPU tick hook is installed: IRQMode != 0 counts
//     cycles and asserts FCEU_IQEXT at the 0x100 wrap;
//   * the Rust expansion-audio adapter is installed into the APU EXPSOUND;
//   * mapper 26 (fixtures/mapper_vrc6var26.nes) still loads on the legacy
//     Vrc6Cart path (smoke; its byte-diff golden covers the rest).

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "types.h"
#include "emufile.h"
#include "state.h"       // FCEUSS_SaveMS
#include "fceu.h"        // GetReadHandler / GetWriteHandler
#include "core_api.h"    // fceu11::Initialize / LoadGame / CloseGame
#include "cart_class.h"  // fceu11::g_cart, Mapper
#include "cart.h"        // currCartInfo
#include "apu.h"         // fceu11::g_apu
#include "cpu.h"         // fceu11::cpu_instance()
#include "x6502.h"       // FCEU_IQEXT / X6502_IRQEnd
#include "expansion_audio.h"
#include "mapper_rust_exec.h"   // mapper_exec::init_failed
#include "rust/fceux11_rust.h"  // fceux11_mapper_audio_set_clock

namespace {

int g_pass = 0;
int g_fail = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_pass;
        printf("      ok: %s\n", what);
    } else {
        ++g_fail;
        printf("      FAIL: %s\n", what);
    }
}

bool read_file(const char* path, std::vector<uint8_t>& out) {
    FILE* f = std::fopen(path, "rb");
    if (!f) return false;
    std::fseek(f, 0, SEEK_END);
    const long size = std::ftell(f);
    std::fseek(f, 0, SEEK_SET);
    out.resize(size > 0 ? static_cast<size_t>(size) : 0);
    const size_t got = out.empty() ? 0 : std::fread(out.data(), 1, out.size(), f);
    std::fclose(f);
    return got == out.size();
}

std::vector<uint8_t> save_state() {
    EMUFILE_MEMORY mem;
    if (!FCEUSS_SaveMS(&mem, 0)) return {};
    const uint8_t* p = reinterpret_cast<const uint8_t*>(mem.buf());
    return std::vector<uint8_t>(p, p + mem.size());
}

// Search for a savestate chunk <tag><size:u32 LE><data> at or after pos.
long find_chunk_from(const std::vector<uint8_t>& buf, size_t pos,
                     const char* tag, uint32_t want_size) {
    for (size_t i = pos; i + 8 + want_size <= buf.size(); ++i) {
        if (std::memcmp(&buf[i], tag, 4) != 0) continue;
        const uint32_t size = static_cast<uint32_t>(buf[i + 4]) |
                              (static_cast<uint32_t>(buf[i + 5]) << 8) |
                              (static_cast<uint32_t>(buf[i + 6]) << 16) |
                              (static_cast<uint32_t>(buf[i + 7]) << 24);
        if (size == want_size) return static_cast<long>(i);
    }
    return -1;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== vrc6 (mapper 24) Rust backend lock (P2-2) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    // ---- mapper 24 -------------------------------------------------------
    FCEUGI* gi = fceu11::LoadGame("fixtures/mapper_vrc6.nes", 1, true);
    if (!gi) {
        printf("FAIL: fixtures/mapper_vrc6.nes did not load\n");
        fceu11::Kill();
        return 1;
    }
    check(gi->mappernum == 24, "mapper_vrc6.nes loads as mapper 24");
    check(fceu11::g_cart != nullptr, "a cart object is installed");
    if (fceu11::g_cart) {
        check(fceu11::g_cart->mapper_number() == 24, "the cart reports mapper 24");
    }
    check(!fceu11::mapper_exec::init_failed(), "the Rust vrc6 init did not fail");

    // The 28-byte state body is the legacy golden body (all zero here).
    std::vector<uint8_t> golden;
    check(read_file("fixtures/golden_mapper/vrc6.bin", golden),
          "the legacy vrc6 golden exists");
    check(golden.size() == 16 + 28, "the vrc6 golden is 16-byte header + 28-byte body");
    std::vector<uint8_t> body = fceu11::g_cart ? fceu11::g_cart->save_mapper_state()
                                               : std::vector<uint8_t>{};
    check(body.size() == 28, "the state body is 28 bytes");
    if (golden.size() == 16 + 28 && body.size() == 28) {
        check(std::memcmp(body.data(), golden.data() + 16, 28) == 0,
              "the state body is byte-identical to the legacy golden");
    }

    // The 11 ex-state chunks, in legacy registration order.
    const std::vector<uint8_t> state = save_state();
    check(!state.empty(), "the engine writes a savestate");
    {
        struct Chunk { const char* tag; uint32_t len; };
        const Chunk kOrder[] = {
            {"PSG1", 8}, {"PSG2", 4}, {"PRG", 2}, {"CHR", 8},
            {"MIRR", 1}, {"IRQA", 1}, {"IRQD", 1}, {"IRQL", 1},
            {"IRQC", 4}, {"CYCC", 4}, {"IRQM", 1},
        };
        size_t pos = 0;
        for (const Chunk& c : kOrder) {
            const long at = find_chunk_from(state, pos, c.tag, c.len);
            char msg[96];
            std::snprintf(msg, sizeof(msg), "chunk %s(%u) present in order",
                          c.tag, static_cast<unsigned>(c.len));
            check(at >= 0, msg);
            if (at < 0) break;
            pos = static_cast<size_t>(at) + 8 + c.len;
        }
    }

    // Expansion audio: the Rust adapter is the EXPSOUND backend.
    check(fceu11::g_apu.exp_sound().expansion != nullptr,
          "the expansion-audio adapter is installed into the APU");
    // Rev-7 clock entry: null context is a hard error (live-context legs
    // live in mapper_audio_entry_test / the crate unit tests).
    check(fceux11_mapper_audio_set_clock(nullptr, 166223, 264000) < 0,
          "rev-7 audio clock entry rejects a null context");

    // Handler installation and register writes through the installed writer.
    writefunc w = GetWriteHandler(0x8000);
    readfunc r = GetReadHandler(0x6000);
    check(w != nullptr, "mapper 24 installs a write handler on $8000-$FFFF");
    check(r != nullptr, "mapper 24 installs a read handler on $6000-$FFFF");

    if (w && fceu11::g_cart) {
        w(0x8000, 3);   // prg[0]
        w(0xC000, 5);   // prg[1]
        w(0xB003, 0x04);  // mirr = (V >> 2) & 3 = 1
        w(0xD000, 0x11);  // chr[0]
        w(0xE003, 0x22);  // chr[7]
        w(0xF000, 0xFE);  // IRQLatch
        w(0xF001, 0x07);  // IRQMode=4, IRQa=2, IRQd=1, IRQCount=IRQLatch
        body = fceu11::g_cart->save_mapper_state();
        check(body.size() == 28, "post-write state body is 28 bytes");
        if (body.size() == 28) {
            check(body[0] == 3, "write $8000 stores prg[0]");
            check(body[1] == 5, "write $C000 stores prg[1]");
            check(body[10] == 1, "write $B003 stores mirr = (V >> 2) & 3");
            check(body[2] == 0x11 && body[9] == 0x22,
                  "writes $D000 / $E003 store chr[0] / chr[7]");
            check(body[11] == 2 && body[12] == 1 && body[22] == 4,
                  "write $F001 stores IRQA / IRQD / IRQMode");
            check(body[13] == 0xFE, "write $F000 stores IRQLatch");
            check(static_cast<int32_t>(
                      body[14] | (body[15] << 8) | (body[16] << 16) |
                      (body[17] << 24)) == 0xFE,
                  "write $F001 reloads IRQCount from IRQLatch");
        }
        w(0xF002, 0x00);  // IRQa = IRQd = 1
        body = fceu11::g_cart->save_mapper_state();
        check(body.size() == 28 && body[11] == 1, "write $F002 copies IRQd to IRQa");
    }

    // CPU tick hook: installed and asserts FCEU_IQEXT at the 0x100 wrap.
    fceu11::MapIRQHook hook = fceu11::cpu_instance().map_irq_hook();
    check(hook != nullptr, "mapper 24 installs the per-instruction IRQ hook");
    if (hook && w) {
        X6502_IRQEnd(FCEU_IQEXT);
        w(0xF000, 0xFE);  // latch
        w(0xF001, 0x06);  // mode=4, enable=2 -> count=0xFE, cycle=0
        hook(1);  // FE -> FF
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
              "tick below the wrap leaves the IRQ line low");
        hook(1);  // FF -> 0x100: assert + reload 0xFE
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) != 0,
              "the 0x100 wrap asserts FCEU_IQEXT");
        X6502_IRQEnd(FCEU_IQEXT);
        w(0xF002, 0x00);  // IRQa = IRQd = 0 -> tick gated off
        hook(100000);
        check((fceu11::cpu_instance().native_layout().IRQlow & FCEU_IQEXT) == 0,
              "IRQa = 0 gates the tick hook");
    }

    fceu11::CloseGame();

    // ---- mapper 26 stays legacy -----------------------------------------
    gi = fceu11::LoadGame("fixtures/mapper_vrc6var26.nes", 1, true);
    if (!gi) {
        printf("FAIL: fixtures/mapper_vrc6var26.nes did not load\n");
        ++g_fail;
    } else {
        check(gi->mappernum == 26, "mapper_vrc6var26.nes loads as mapper 26");
        check(fceu11::g_cart != nullptr && fceu11::g_cart->mapper_number() == 26,
              "mapper 26 keeps its legacy cart");
        std::vector<uint8_t> body26 = fceu11::g_cart
                                          ? fceu11::g_cart->save_mapper_state()
                                          : std::vector<uint8_t>{};
        check(body26.size() == 28, "mapper 26 state body is 28 bytes");
        if (body26.size() == 28) {
            check(body26[23] == 1, "mapper 26 body carries is26 = 1");
        }
        // The legacy VRC6_ESI still registers PSG1/PSG2 for mapper 26
        // (the Rust mapper 24 no longer touches the legacy one-shot flag).
        const std::vector<uint8_t> state26 = save_state();
        check(find_chunk_from(state26, 0, "PSG1", 8) >= 0,
              "mapper 26 still registers the PSG1 chunk (legacy VRC6_ESI)");
        fceu11::CloseGame();
    }

    fceu11::Kill();
    printf("RESULT: %s (%d passed, %d failed)\n",
           g_fail == 0 ? "PASSED" : "FAILED", g_pass, g_fail);
    return g_fail == 0 ? 0 : 1;
}
