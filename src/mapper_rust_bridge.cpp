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
// mapper_rust_bridge.cpp — shared bridge template (MMC3 framework expansion P1).
//
// ABI layout locks for rev 5 live here so every bridge translation unit sees
// the same static_asserts at compile time.

#include "mapper_rust_bridge.h"

#include <cstddef>
#include <cstring>

#include "boards/mapinc_bus.h"    // types, cart.h, fceu.h, state.h, cheat.h
#include "ppu.h"                  // PPU_hook / GameHBIRQHook
#include "x6502.h"                // X6502_IRQBegin, FCEU_IQEXT (rev 6 tick)
#include "sound.h"                // Wave / WaveHi / SOUNDTS / soundtsinc (rev 6 audio)
#include "cpu.h"                  // g_cpu (SOUNDTS macro)

namespace fceu11 {
namespace mapper_bridge {

// ---------------------------------------------------------------------------
// ABI rev 5 layout locks (Rust side pins the same numbers in #[test]s)
// ---------------------------------------------------------------------------

static_assert(sizeof(MapperCell) == 24, "MapperCell layout changed");
static_assert(alignof(MapperCell) == 8, "MapperCell alignment changed");
static_assert(offsetof(MapperCell, ptr) == 0, "MapperCell::ptr offset changed");
static_assert(offsetof(MapperCell, len) == 8, "MapperCell::len offset changed");
static_assert(offsetof(MapperCell, tag) == 16, "MapperCell::tag offset changed");

static_assert(sizeof(MapperSpec) == 52, "MapperSpec layout changed (ABI rev 5)");
static_assert(alignof(MapperSpec) == 4, "MapperSpec alignment changed");
static_assert(offsetof(MapperSpec, board) == 0, "MapperSpec::board offset changed");
static_assert(offsetof(MapperSpec, mapper_number) == 4, "MapperSpec::mapper_number offset changed");
static_assert(offsetof(MapperSpec, mirror) == 16, "MapperSpec::mirror offset changed");
static_assert(offsetof(MapperSpec, battery) == 20, "MapperSpec::battery offset changed");
static_assert(offsetof(MapperSpec, ines2) == 21, "MapperSpec::ines2 offset changed");
static_assert(offsetof(MapperSpec, submapper) == 22, "MapperSpec::submapper offset changed");
static_assert(offsetof(MapperSpec, wram_size_hdr) == 24, "MapperSpec::wram_size_hdr offset changed");
static_assert(offsetof(MapperSpec, bat_wram_hdr) == 28, "MapperSpec::bat_wram_hdr offset changed");
static_assert(offsetof(MapperSpec, crc32) == 32, "MapperSpec::crc32 offset changed");
static_assert(offsetof(MapperSpec, prg_kb) == 36, "MapperSpec::prg_kb offset changed");
static_assert(offsetof(MapperSpec, chr_kb) == 40, "MapperSpec::chr_kb offset changed");
static_assert(offsetof(MapperSpec, wram_kb) == 44, "MapperSpec::wram_kb offset changed");
static_assert(offsetof(MapperSpec, unif_chrram) == 48, "MapperSpec::unif_chrram offset changed");
static_assert(offsetof(MapperSpec, split_prg_chip) == 49, "MapperSpec::split_prg_chip offset changed");
static_assert(offsetof(MapperSpec, split_chr_chip) == 50, "MapperSpec::split_chr_chip offset changed");

static_assert(sizeof(MapperInit) == 64, "MapperInit layout changed (ABI rev 5)");
static_assert(alignof(MapperInit) == 8, "MapperInit alignment changed");
static_assert(offsetof(MapperInit, wram) == 8, "MapperInit::wram offset changed");
static_assert(offsetof(MapperInit, wram_len) == 16, "MapperInit::wram_len offset changed");
static_assert(offsetof(MapperInit, latche_len) == 20, "MapperInit::latche_len offset changed");
static_assert(offsetof(MapperInit, latche_ptr) == 24, "MapperInit::latche_ptr offset changed");
static_assert(offsetof(MapperInit, dipswitch_ptr) == 32, "MapperInit::dipswitch_ptr offset changed");
static_assert(offsetof(MapperInit, bus_conflict) == 40, "MapperInit::bus_conflict offset changed");
static_assert(offsetof(MapperInit, mapper_number) == 44, "MapperInit::mapper_number offset changed");
static_assert(offsetof(MapperInit, cells) == 48, "MapperInit::cells offset changed");
static_assert(offsetof(MapperInit, cell_count) == 56, "MapperInit::cell_count offset changed");

// ---------------------------------------------------------------------------
// Spec / context lifetime
// ---------------------------------------------------------------------------

MapperSpec make_spec(uint32_t board, const CartInfo* info) noexcept {
    MapperSpec spec;
    std::memset(&spec, 0, sizeof(spec));
    spec.board = board;
    if (!info) return spec;
    spec.mapper_number = static_cast<uint32_t>(info->mapper_number);
    spec.mirror = static_cast<uint32_t>(info->mirror);
    spec.battery = info->battery ? 1 : 0;
    spec.ines2 = info->ines2 ? 1 : 0;
    spec.submapper = static_cast<uint8_t>(info->submapper);
    spec.wram_size_hdr = info->wram_size;
    spec.bat_wram_hdr = info->battery_wram_size;
    // Rev 5 fields (crc32 / prg_kb / chr_kb / wram_kb / unif_chrram /
    // split_prg_chip / split_chr_chip) stay zero here: the three existing
    // families do not read them; the MMC3 bridge fills them in P2.
    return spec;
}

void release(BridgeState& s) noexcept {
    if (s.ctx) {
        fceux11_mapper_close(s.ctx);
    }
    s.ctx = nullptr;
    s.wram = nullptr;
    s.wram_len = 0;
    s.latche = nullptr;
    s.latche_len = 0;
    s.dipswitch = nullptr;
    s.cells = nullptr;
    s.cell_count = 0;
    s.bus_conflict = false;
}

bool create_context(BridgeState& s, const MapperSpec& spec, const char* log_name,
                    MapperInit* out_init) noexcept {
    if (!out_init) return false;
    std::memset(out_init, 0, sizeof(*out_init));
    if (mapper_exec::test_inject_init_failure(spec.board)) {
        FCEU_PrintError("%s: injected init failure (test probe)", log_name);
        mapper_exec::set_init_failed();
        return false;
    }
    const int rc = fceux11_mapper_create(&spec, out_init);
    if (rc != 0) {
        FCEU_PrintError("%s: create failed (%d)", log_name, rc);
        mapper_exec::set_init_failed();
        return false;
    }
    s.ctx = out_init->ctx;
    s.wram = out_init->wram;
    s.wram_len = out_init->wram_len;
    s.latche = out_init->latche_ptr;
    s.latche_len = out_init->latche_len;
    s.dipswitch = out_init->dipswitch_ptr;
    // P1-4: borrow the cell table so the executor can resolve memory source
    // ids 1+k (the table lives in the context for the context's lifetime).
    s.cells = out_init->cells;
    s.cell_count = out_init->cell_count;
    s.bus_conflict = out_init->bus_conflict != 0;
    return true;
}

mapper_exec::Env make_env(BridgeState& s, const char* tag,
                          const mapper_exec::ReadHandlerEntry* reads, size_t n_reads,
                          const mapper_exec::WriteHandlerEntry* writes,
                          size_t n_writes) noexcept {
    mapper_exec::Env env;
    env.tag = tag;
    env.wram = s.wram;
    env.cells = s.cells;
    env.cell_count = s.cell_count;
    env.reads = reads;
    env.n_reads = n_reads;
    env.writes = writes;
    env.n_writes = n_writes;
    env.last_plan_len = &s.last_plan_len;
    env.last_plan_errors = &s.last_plan_errors;
    return env;
}

// ---------------------------------------------------------------------------
// Phase thunks
// ---------------------------------------------------------------------------

void apply_power(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept {
    if (!s.ctx) {
        FCEU_PrintError("%s: power without a context", log_name);
        mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper_power(s.ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("%s: power failed (%d)", log_name, rc);
        mapper_exec::set_init_failed();
        return;
    }
    mapper_exec::apply_plan(plan, env);
}

void apply_reset(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept {
    if (!s.ctx) {
        FCEU_PrintError("%s: reset without a context", log_name);
        mapper_exec::set_init_failed();
        return;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper_reset(s.ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("%s: reset failed (%d)", log_name, rc);
        mapper_exec::set_init_failed();
        return;
    }
    mapper_exec::apply_plan(plan, env);
}

void apply_resync(BridgeState& s, const char* log_name,
                  const mapper_exec::Env& env) noexcept {
    if (!s.ctx) return;
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper_resync(s.ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("%s: resync failed (%d)", log_name, rc);
        mapper_exec::set_init_failed();
        return;
    }
    mapper_exec::apply_plan(plan, env);
}

bool apply_begin(BridgeState& s, const char* log_name,
                 const mapper_exec::Env& env) noexcept {
    if (!s.ctx) {
        FCEU_PrintError("%s: begin without a context", log_name);
        mapper_exec::set_init_failed();
        return false;
    }
    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    const int rc = fceux11_mapper_begin(s.ctx, &plan);
    if (rc != 0) {
        FCEU_PrintError("%s: begin failed (%d)", log_name, rc);
        mapper_exec::set_init_failed();
        return false;
    }
    mapper_exec::apply_plan(plan, env);
    return true;
}

// ---------------------------------------------------------------------------
// Snapshot wrappers
// ---------------------------------------------------------------------------

std::vector<uint8_t> snapshot_exact(BridgeState& s, const char* log_name,
                                    uint32_t len) noexcept {
    std::vector<uint8_t> out;
    if (!s.ctx) return out;
    out.resize(len);
    const uint32_t n = fceux11_mapper_snapshot(s.ctx, out.data(), len);
    if (n != len) {
        FCEU_PrintError("%s: snapshot failed (%u)", log_name,
                        static_cast<unsigned>(n));
        out.clear();
    }
    return out;
}

std::vector<uint8_t> snapshot_up_to(BridgeState& s, const char* log_name,
                                    uint32_t cap) noexcept {
    std::vector<uint8_t> out;
    if (!s.ctx) return out;
    out.resize(cap);
    const uint32_t n = fceux11_mapper_snapshot(s.ctx, out.data(), cap);
    if (n == 0 || n > out.size()) {
        FCEU_PrintError("%s: snapshot failed (%u)", log_name,
                        static_cast<unsigned>(n));
        out.clear();
    } else {
        out.resize(n);
    }
    return out;
}

// ---------------------------------------------------------------------------
// Ex-state cells (P1-b)
// ---------------------------------------------------------------------------

void register_cells(const MapperInit& init) noexcept {
    if (!init.cells || init.cell_count == 0) return;
    if (init.cell_count > FCEUX11_MAPPER_MAX_CELLS) {
        FCEU_PrintError("mapper bridge: cell_count %u exceeds MAX_CELLS %u",
                        static_cast<unsigned>(init.cell_count),
                        static_cast<unsigned>(FCEUX11_MAPPER_MAX_CELLS));
        mapper_exec::set_init_failed();
        return;
    }
    for (uint32_t i = 0; i < init.cell_count; ++i) {
        const MapperCell& cell = init.cells[i];
        if (!cell.ptr || !cell.tag || cell.len == 0) continue;
        AddExState(cell.ptr, cell.len, 0, cell.tag);
    }
}

// ---------------------------------------------------------------------------
// Hook holder (P1-d)
// ---------------------------------------------------------------------------

void HookHolder::install_hb(void (*fn)(void)) noexcept {
    hb = fn;
    GameHBIRQHook = fn;
}

void HookHolder::install_hb2(void (*fn)(void)) noexcept {
    hb2 = fn;
    GameHBIRQHook2 = fn;
}

void HookHolder::install_ppu(void (*fn)(uint32_t)) noexcept {
    ppu = fn;
    PPU_hook = fn;
}

void HookHolder::release() noexcept {
    if (hb) {
        GameHBIRQHook = nullptr;
        hb = nullptr;
    }
    if (hb2) {
        GameHBIRQHook2 = nullptr;
        hb2 = nullptr;
    }
    if (ppu) {
        PPU_hook = nullptr;
        ppu = nullptr;
    }
}

// Per-instruction CPU tick (ABI rev 6, P1-1).  Rust decides, C++ executes.
void apply_tick_result(int rc) noexcept {
    if (rc > 0 && (rc & FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL)) {
        X6502_IRQBegin(FCEU_IQEXT);
    }
}

// The Rust side caps the expansion-audio paths at the engine's own buffer
// sizes: 2560 output slots (Wave) for LQ -- whose v-domain ceiling is
// 2560 * 16 = 40960 -- and 40000 slots (WaveHi) for HQ.  If either engine
// buffer changes, these assertions fail here instead of letting the Rust
// side and the engine disagree about the capacity.
static_assert(sizeof(Wave) / sizeof(int32_t) == 2560,
              "Wave must hold 2560 i32 slots to match the Rust LQ cap");
static_assert(sizeof(WaveHi) / sizeof(int32_t) == 40000,
              "WaveHi must hold 40000 i32 slots to match the Rust HQ cap");

// Rev 6 expansion-audio adapter (P1-2).  Rust decides and synthesises; C++
// only hands it the engine's frame buffers and the numeric frame end.
namespace {
uint32_t engine_audio_end() noexcept {
    const uint32_t inc = soundtsinc;
    if (inc == 0u) {
        return 0u;
    }
    return static_cast<uint32_t>((static_cast<uint32_t>(SOUNDTS) << 16) / inc);
}
}  // namespace

namespace {

// The two buffer fills, shared by the ExpansionAudio adapter and the
// post-write refresh below.  Keeping ONE call site per rev-6 entry is what
// the ABI call-site allowlist in mapper_abi_v6_test checks.
void audio_fill_lq(BridgeState& s) noexcept {
    // Rev 7: the board cannot read the engine globals, so hand it both time
    // bases before every fill (sound.cpp computes them AFTER RChange).
    (void)fceux11_mapper_audio_set_clock(s.ctx, soundtsinc,
                                         static_cast<int32_t>(nesincsize));
    // The count is the frame's sample end in the v domain, exactly like the
    // legacy `Vrc6Audio::do_sqv` (`end = (SOUNDTS << 16) / soundtsinc`); the
    // Rust side turns it into the output-slot count it actually owns.
    const uint32_t end = engine_audio_end();
    if (fceux11_mapper_audio_fill(s.ctx, end, Wave) < 0) {
        FCEU_PrintError("mapper: LQ expansion audio refused (end=%u exceeds the engine buffer)",
                        static_cast<unsigned>(end));
    }
}

void audio_fill_hq(BridgeState& s) noexcept {
    (void)fceux11_mapper_audio_set_clock(s.ctx, soundtsinc,
                                         static_cast<int32_t>(nesincsize));
    // HQ domain correction (P2-0 D1): WaveHi is indexed in cycles, so the
    // count is SOUNDTS (legacy do_sqv_hq / do_sawv_hq loop bound), not the
    // 16.16 end the LQ path uses.
    const uint32_t count = static_cast<uint32_t>(SOUNDTS);
    if (fceux11_mapper_audio_hi_fill(s.ctx, count, WaveHi) < 0) {
        FCEU_PrintError("mapper: HQ expansion audio refused (count=%u exceeds the engine buffer)",
                        static_cast<unsigned>(count));
    }
}

}  // namespace

void RustExpansionAudio::fill(int32_t /*count*/) {
    if (!s_.ctx) {
        return;
    }
    audio_fill_lq(s_);
}

void RustExpansionAudio::hi_fill() {
    if (!s_.ctx) {
        return;
    }
    audio_fill_hq(s_);
}

void RustExpansionAudio::hi_sync(int32_t ts) {
    if (!s_.ctx) {
        return;
    }
    (void)fceux11_mapper_audio_hi_sync(s_.ctx, ts);
}

void RustExpansionAudio::region_changed() {
    if (!s_.ctx) {
        return;
    }
    (void)fceux11_mapper_audio_region_changed(s_.ctx);
}

void RustExpansionAudio::kill() {
    if (!s_.ctx) {
        return;
    }
    (void)fceux11_mapper_audio_kill(s_.ctx);
}

void RustExpansionAudio::neo_fill(int32_t* wave, int32_t count) {
    if (!s_.ctx) {
        return;
    }
    (void)fceux11_mapper_audio_neo_fill(s_.ctx, count > 0 ? static_cast<uint32_t>(count) : 0u, wave);
}

// Post-write audio refresh (P2-2, vrc6).  Mirrors legacy VRC6SW -> run_sfun:
// the write handler calls this right after the register write is applied, so
// the still-old samples between the previous cursor and "now" are rendered
// with the old value and the new one starts at "now".  The LQ board treats
// the next fill as the legacy per-write do_sqv (cursor stays at end); the HQ
// board always ends its cursor at SOUNDTS.
void audio_flush_after_write(BridgeState& s) noexcept {
    if (!s.ctx || FSettings.SndRate == 0) {
        return;
    }
    if (FSettings.soundq >= 1) {
        audio_fill_hq(s);
    } else {
        audio_fill_lq(s);
    }
}

int tick(BridgeState& s, uint32_t cycles) noexcept {
    if (!s.ctx) {
        return 0;
    }
    const int rc = fceux11_mapper_tick(s.ctx, cycles);
    if (rc < 0) {
        return rc;  // hard error -- the caller decides (unknown == hard error)
    }
    apply_tick_result(rc);
    return rc;
}

}  // namespace mapper_bridge
}  // namespace fceu11
