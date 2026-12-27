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
 * along with this program; if not, write to the Free Software Foundation,
 * Inc., 51 Franklin Street, Fifth Floor, Boston, MA  02110-1301  USA
 */
// mapper_audio_entry_test.cpp -- P1-2: the six ABI rev-6 expansion-audio
// entries are wired, and the thin C++ adapter forwards to them.
//
// P1-0 froze the six signatures and made them answer "not wired" (-1).
// P1-2 wires the behaviour: a live context returns 0 (the board with no
// audio logic leaves the engine buffers untouched), a null context is a hard
// error, and a null buffer with a non-zero count is a hard error.
//
// The adapter (fceu11::mapper_bridge::RustExpansionAudio) maps the engine's
// ExpansionAudio surface onto the six entries with the engine's frame
// buffers (Wave / WaveHi).  With an idle engine its computed frame end is 0,
// so every call degrades to a no-op; with no live context every method is a
// no-op as well.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "rust/fceux11_rust.h"
#include "mapper_rust_bridge.h"
#include "sound.h"      // Wave, WaveHi

namespace {

int g_fail = 0;

void check(bool ok, const char* what) {
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        ++g_fail;
    }
}

MapperSpec nrom_spec() {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 0;
    s.prg_banks_16k = 2;
    s.chr_banks_8k = 1;
    return s;
}

}  // namespace

int main() {
    std::printf("=== mapper audio entries (P1-2) ===\n");

    const MapperSpec spec = nrom_spec();
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&spec, &init) == 0, "create an NROM context");
    MapperCtx* ctx = init.ctx;
    check(ctx != nullptr, "the context is live");

    // --- the entries are wired: a quiet board returns 0 --------------------
    int32_t buf[4] = {7, 7, 7, 7};
    check(fceux11_mapper_audio_fill(ctx, 4, buf) == 0, "audio_fill is wired");
    check(fceux11_mapper_audio_neo_fill(ctx, 4, buf) == 0, "audio_neo_fill is wired");
    check(fceux11_mapper_audio_hi_fill(ctx, 4, buf) == 0, "audio_hi_fill is wired");
    check(fceux11_mapper_audio_hi_sync(ctx, 0) == 0, "audio_hi_sync is wired");
    check(fceux11_mapper_audio_region_changed(ctx) == 0, "audio_region_changed is wired");
    check(fceux11_mapper_audio_kill(ctx) == 0, "audio_kill is wired");
    // Rev 7 (P2-2): the additive audio clock entry is wired too.
    check(fceux11_mapper_audio_set_clock(ctx, 166223, 264000) == 0,
          "audio_set_clock is wired");
    check(fceux11_mapper_audio_set_clock(ctx, 0, 0) == 0,
          "audio_set_clock accepts zero clock values");
    check(buf[0] == 7 && buf[1] == 7 && buf[2] == 7 && buf[3] == 7,
          "a quiet board leaves the caller's buffer untouched (G14)");

    // --- error paths --------------------------------------------------------
    check(fceux11_mapper_audio_fill(nullptr, 4, buf) < 0, "audio_fill rejects a null context");
    check(fceux11_mapper_audio_hi_fill(nullptr, 4, buf) < 0, "audio_hi_fill rejects a null context");
    check(fceux11_mapper_audio_hi_sync(nullptr, 0) < 0, "audio_hi_sync rejects a null context");
    check(fceux11_mapper_audio_kill(nullptr) < 0, "audio_kill rejects a null context");
    check(fceux11_mapper_audio_set_clock(nullptr, 1, 2) < 0,
          "audio_set_clock rejects a null context");
    check(fceux11_mapper_audio_fill(ctx, 4, nullptr) < 0, "a null buffer with count > 0 is an error");
    check(fceux11_mapper_audio_fill(ctx, 0, nullptr) == 0, "count == 0 is a no-op even with a null buffer");

    // --- the thin C++ adapter ------------------------------------------------
    fceu11::mapper_bridge::BridgeState st;
    st.ctx = ctx;
    fceu11::mapper_bridge::RustExpansionAudio adapter(st);
    int32_t neo[4] = {0, 0, 0, 0};
    adapter.fill(0);
    adapter.hi_fill();
    adapter.hi_sync(0);
    adapter.region_changed();
    adapter.neo_fill(neo, 4);
    adapter.kill();
    check(neo[0] == 0 && neo[1] == 0 && neo[2] == 0 && neo[3] == 0,
          "the adapter leaves the buffer untouched for a quiet board");

    // --- a bridge with no live context is a no-op ---------------------------
    fceu11::mapper_bridge::BridgeState empty;
    empty.ctx = nullptr;
    fceu11::mapper_bridge::RustExpansionAudio idle(empty);
    idle.fill(1);
    idle.hi_fill();
    idle.hi_sync(0);
    idle.region_changed();
    idle.neo_fill(neo, 4);
    idle.kill();
    check(neo[0] == 0, "the no-context adapter leaves the buffer untouched");

    fceux11_mapper_close(ctx);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
