// FCEUX11 v2.0.10 mapper0→Rust P3 — sequential dual-load A/B.
//
// What this test proves: with the SAME cartridge, the SAME frame count and the
// SAME RAM-init settings, the legacy C++ mapper 0 and the Rust mapper 0 leave
// the emulator in an identical observable state. "Observable" here means five
// independent probes, so a difference cannot hide behind one of them:
//
//   1. frame hashes   — every emulated frame's 256x240 buffer
//   2. WRAM contents  — $6000-$7FFF read through the bus, not through a
//                       backend-private pointer (both backends go through the
//                       same ARead table, which is what the CPU sees)
//   3. mapper state   — Cart::save_mapper_state(), 16 bytes
//   4. PRG windows    — $8000-$FFFF read through ARead and hashed. This
//                       replaced a page-pointer "mapping signature": Page[]
//                       entries are BIASED pointers (page_[i] + (i<<11) is the
//                       real base, see Bus::direct_read) and VPage[] is worse
//                       (reset_mapping / setchr1 / setchr4 write biased, setchr8
//                       writes unbiased), so classifying page pointers by chip
//                       range leaks the per-run allocation address and produced
//                       false reds. Content is what the CPU actually sees.
//   5. savestate      — FCEUSS_SaveMS to memory, hashed; the strongest probe
//                       because it serialises WRAM, the state chunks and the
//                       CPU/PPU registers
//
// Two harness rules this test learned the hard way (both were real false reds
// in the first version):
//
//   * **Every run gets its own Initialize()/Kill().** Otherwise the legacy run
//     is "the first load in this process" and the rust run is "the second", and
//     any state a load does not fully reset makes them unequal for reasons that
//     have nothing to do with the mapper.
//   * **The PRNG is seeded explicitly before each load.** Under
//     RAMInitOption 3 the WRAM fill draws from xoroshiro128+, and PowerNES
//     seeds it only *after* the board init (src/fceu.cpp:1036-1044) — so an
//     unseeded sequential pair starts from different states.
//
// The R8 dimension: WRAM's initial bytes come from FCEU_MemoryRand, whose
// output depends on RAMInitOption (0/2 -> 0x00, 1 -> 0xFF, 3 -> xoroshiro128+
// seeded by RAMInitSeed). Every fixture runs under all four options.
//
// Mutation map:
//   M3  make the rust init allocate 4096 instead of 8192   -> WRAM + savestate
//                                                            legs red
//   M5  drop the FCEU_MemoryRand fill from the rust init   -> WRAM + savestate
//                                                            red under
//                                                            RAMInitOption 1 and 3
//   M6  emit a different bank in the power plan            -> mapping + frame
//                                                            legs red

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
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
#include "mapper0_rust.h"
#include "drivers/common/nes_shm.h"

// File-level in fceu.cpp / cart.cpp; no header declares them.
extern int RAMInitSeed;
extern int disableBatteryLoading;
extern void xoroshiro128plus_seed(unsigned int input);

namespace {

constexpr int kFrameW = 256;
constexpr int kFrameH = 240;
constexpr int kRamSeed = 0x1234;

// FNV-1a, 32-bit. Only needs to be stable across two runs in one process.
uint32_t fnv1a(const uint8_t* p, size_t n, uint32_t seed = 2166136261u) {
    uint32_t h = seed;
    for (size_t i = 0; i < n; ++i) {
        h ^= p[i];
        h *= 16777619u;
    }
    return h;
}

struct Capture {
    bool loaded = false;
    uint32_t frames_hash = 0;
    uint32_t last_frame = 0;
    uint32_t wram_hash = 0;
    uint32_t prg_hash = 0;
    uint32_t state_hash = 0;
    size_t state_len = 0;
    uint32_t ss_hash = 0;
    size_t ss_len = 0;
    std::vector<uint8_t> state;
    std::vector<uint8_t> wram;
    std::vector<uint8_t> prg;
    std::vector<uint8_t> ss;
};

struct Case {
    const char* rom;
    int frames;
};

const Case kCases[] = {
    {"fixtures/mapper_nrom.nes", 60},
    {"fixtures/nestest.nes", 120},
};

bool engine_up() {
    // Headless recipe copied from tests/core/apu_wav_diff_test.cpp: without the
    // shared-memory handle and with input devices left unset, the first
    // Emulate() faults.
    close_nes_shm();
    nes_shm = open_nes_shm();
    AutoResumePlay = false;
    FCEU_StateRecorderSetEnabled(false);
    FCEUI_SetInput(0, static_cast<ESI>(SI_NONE), nullptr, 0);
    FCEUI_SetInput(1, static_cast<ESI>(SI_NONE), nullptr, 0);
    FCEUI_SetInputFC(static_cast<ESIFC>(SIFC_NONE), nullptr, 0);
    FCEUI_SetInputFourscore(false);
    FCEUI_Sound(44100);
    return true;
}

Capture run_once(const char* rom, int frames, int backend, int ram_option) {
    Capture c;

    // Fresh engine per run: see the header note.
    fceu11::Kill();
    if (!fceu11::Initialize()) {
        printf("      FAIL: Initialize() failed (backend=%d option=%d)\n", backend,
               ram_option);
        return c;
    }
    engine_up();

    RAMInitOption = ram_option;
    RAMInitSeed = kRamSeed;
    // Keep PowerNES from re-randomising the seed; we pin it ourselves.
    disableBatteryLoading = 1;
    // Seed BEFORE the load: the WRAM fill happens during board init, which is
    // before PowerNES would seed.
    xoroshiro128plus_seed(static_cast<unsigned int>(RAMInitSeed));

    fceu11::set_mapper_backend(backend);

    FCEUGI* gi = fceu11::LoadGame(rom, 1, true);
    if (!gi) {
        printf("      FAIL: %s did not load (backend=%d option=%d)\n", rom,
               backend, ram_option);
        fceu11::Kill();
        return c;
    }
    c.loaded = true;

    uint32_t running = 2166136261u;
    for (int i = 0; i < frames; ++i) {
        uint8* xbuf = nullptr;
        int32* sbuf = nullptr;
        int ssize = 0;
        fceu11::Emulate(&xbuf, &sbuf, &ssize, 0);
        if (xbuf) {
            const uint32_t fh = fnv1a(xbuf, kFrameW * kFrameH);
            running = fnv1a(reinterpret_cast<const uint8_t*>(&fh), sizeof(fh),
                            running);
            c.last_frame = fh;
        }
    }
    c.frames_hash = running;

    // WRAM as the CPU sees it.
    c.wram.resize(0x8000 - 0x6000);
    for (uint32_t a = 0x6000; a <= 0x7FFF; ++a) {
        c.wram[a - 0x6000] = ARead[a](a);
    }
    c.wram_hash = fnv1a(c.wram.data(), c.wram.size());

    if (fceu11::g_cart) {
        c.state = fceu11::g_cart->save_mapper_state();
        c.state_len = c.state.size();
        c.state_hash = fnv1a(c.state.data(), c.state.size());
    }

    // PRG windows as the CPU sees them: $8000-$FFFF through ARead.
    c.prg.resize(0x10000 - 0x8000);
    for (uint32_t a = 0x8000; a <= 0xFFFF; ++a) {
        c.prg[a - 0x8000] = ARead[a](a);
    }
    c.prg_hash = fnv1a(c.prg.data(), c.prg.size());
    EMUFILE_MEMORY ms;
    if (FCEUSS_SaveMS(&ms, 0)) {
        const std::vector<std::byte>* v = ms.get_vec();
        c.ss_len = v->size();
        c.ss.assign(reinterpret_cast<const uint8_t*>(v->data()),
                    reinterpret_cast<const uint8_t*>(v->data()) + v->size());
        c.ss_hash = fnv1a(c.ss.data(), c.ss.size());
    } else {
        printf("      FAIL: savestate to memory failed\n");
        c.ss_hash = 0xDEADBEEF;
    }

    fceu11::CloseGame();
    fceu11::Kill();
    return c;
}

int g_pass = 0;
int g_fail = 0;

void expect_eq(const char* what, uint32_t a, uint32_t b) {
    if (a == b) {
        ++g_pass;
        printf("      ok: %-22s %08X\n", what, a);
    } else {
        ++g_fail;
        printf("      FAIL: %-20s legacy=%08X rust=%08X\n", what, a, b);
    }
}

void expect_len(const char* what, size_t a, size_t b) {
    if (a == b) {
        ++g_pass;
        printf("      ok: %-22s %zu bytes\n", what, a);
    } else {
        ++g_fail;
        printf("      FAIL: %-20s legacy=%zu rust=%zu\n", what, a, b);
    }
}

// Report the first differing element so a red leg says WHERE, not just that
// two hashes differ.
void diff_bytes(const char* what, const std::vector<uint8_t>& a,
                const std::vector<uint8_t>& b) {
    const size_t n = a.size() < b.size() ? a.size() : b.size();
    for (size_t i = 0; i < n; ++i) {
        if (a[i] != b[i]) {
            printf("        %s first diff at offset 0x%zX: legacy=%02X rust=%02X\n",
                   what, i, a[i], b[i]);
            return;
        }
    }
    if (a.size() != b.size()) {
        printf("        %s length differs: legacy=%zu rust=%zu\n", what, a.size(),
               b.size());
    }
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper 0 backend A/B (v2.0.10 P3) ===\n\n");

    for (const Case& cs : kCases) {
        for (int option = 0; option <= 3; ++option) {
            printf("[%s | RAMInitOption=%d | %d frames]\n", cs.rom, option,
                   cs.frames);
            const Capture legacy = run_once(cs.rom, cs.frames, 0, option);
            const Capture rust = run_once(cs.rom, cs.frames, 1, option);
            if (!legacy.loaded || !rust.loaded) {
                ++g_fail;
                printf("      FAIL: one backend did not load\n");
                continue;
            }
            expect_eq("frame stream hash", legacy.frames_hash, rust.frames_hash);
            expect_eq("last frame hash", legacy.last_frame, rust.last_frame);
            expect_eq("WRAM hash", legacy.wram_hash, rust.wram_hash);
            if (legacy.wram_hash != rust.wram_hash) {
                diff_bytes("WRAM", legacy.wram, rust.wram);
            }
            expect_len("state body length", legacy.state_len, rust.state_len);
            expect_eq("state body hash", legacy.state_hash, rust.state_hash);
            if (legacy.state_hash != rust.state_hash) {
                diff_bytes("state body", legacy.state, rust.state);
            }
            expect_eq("PRG window hash", legacy.prg_hash, rust.prg_hash);
            if (legacy.prg_hash != rust.prg_hash) {
                diff_bytes("PRG window", legacy.prg, rust.prg);
            }
            expect_len("savestate length", legacy.ss_len, rust.ss_len);
            expect_eq("savestate hash", legacy.ss_hash, rust.ss_hash);
            if (legacy.ss_hash != rust.ss_hash) {
                diff_bytes("savestate", legacy.ss, rust.ss);
            }
        }
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
