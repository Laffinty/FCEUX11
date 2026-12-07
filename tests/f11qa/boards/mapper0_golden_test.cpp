// FCEUX11 v2.0.10 mapper0→Rust P4 — mapper 0 behavioural golden.
//
// P3 proved the Rust mapper 0 byte-identical to the legacy C++ one by running
// both and comparing. P4 deletes the legacy implementation, so this test keeps
// the oracle alive in the only form that survives deletion: a FROZEN
// FINGERPRINT captured from the legacy implementation while it still existed
// (tests/fixtures/golden_mapper0_fingerprint.json, captured 2026-12-06).
//
// The test now runs the Rust mapper and compares it against that fingerprint.
//
// Probes (all of them read what the CPU sees, not backend internals):
//   1. frame stream hash  — every emulated frame's 256x240 buffer
//   2. last frame hash    — the final frame alone
//   3. WRAM hash           — $6000-$7FFF through ARead
//   4. PRG window hash     — $8000-$FFFF through ARead
//   5. mapper state body   — Cart::save_mapper_state(), 16 bytes
//   6. savestate hash      — FCEUSS_SaveMS to memory
//
// Two harness rules learned in P3 (both were real false reds):
//   * Every run gets its own Initialize()/Kill(), otherwise the first load in
//     a process inherits a different global state from the later ones.
//   * The PRNG is seeded explicitly before each load: under RAMInitOption 3
//     the WRAM fill draws from xoroshiro128+, and PowerNES seeds it only
//     AFTER the board init (src/fceu.cpp:1036-1044), so an unseeded run would
//     not be reproducible.
//
// Mutation map:
//   M3  register WRAM as 4096 instead of 8192   -> savestate length/hash red
//   M5  drop the FCEU_MemoryRand fill            -> WRAM + savestate red under
//                                                  RAMInitOption 1 and 3
//   M6  emit a different bank in the power plan   -> PRG window + frame red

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
#include "drivers/common/nes_shm.h"

// File-level in fceu.cpp / cart.cpp; no header declares them.
extern int RAMInitSeed;
extern int disableBatteryLoading;
extern void xoroshiro128plus_seed(unsigned int input);

namespace {

constexpr int kFrameW = 256;
constexpr int kFrameH = 240;
constexpr const char* kGoldenPath = "fixtures/golden_mapper0_fingerprint.json";

// FNV-1a, 32-bit. Same construction as the P3 A/B test, so the frozen
// fingerprint values apply unchanged.
uint32_t fnv1a(const uint8_t* p, size_t n, uint32_t seed = 2166136261u) {
    uint32_t h = seed;
    for (size_t i = 0; i < n; ++i) {
        h ^= p[i];
        h *= 16777619u;
    }
    return h;
}

// ---------------------------------------------------------------------------
// A deliberately small JSON reader: the golden file is ours, flat, and only
// needs string/number extraction per case. Pulling in a JSON library for it
// would add a dependency to the test target for no benefit.
// ---------------------------------------------------------------------------
std::string read_file(const std::string& path) {
    FILE* fp = std::fopen(path.c_str(), "rb");
    if (!fp) return {};
    std::string out;
    char buf[4096];
    size_t n;
    while ((n = std::fread(buf, 1, sizeof(buf), fp)) > 0) out.append(buf, n);
    std::fclose(fp);
    return out;
}

struct GoldenCase {
    std::string rom;
    int frames = 0;
    int option = 0;
    uint32_t frame_stream = 0;
    uint32_t last_frame = 0;
    uint32_t wram = 0;
    uint32_t prg_window = 0;
    uint32_t state_body = 0;
    size_t state_body_len = 0;
    uint32_t savestate = 0;
    size_t savestate_len = 0;
};

// Extract the value of "key" from the object that starts at `obj_start`.
std::string field_after(const std::string& json, size_t obj_start,
                        const std::string& key) {
    const std::string needle = "\"" + key + "\"";
    const size_t k = json.find(needle, obj_start);
    if (k == std::string::npos) return {};
    const size_t colon = json.find(':', k);
    if (colon == std::string::npos) return {};
    size_t p = json.find_first_not_of(" \t\r\n", colon + 1);
    if (p == std::string::npos) return {};
    if (json[p] == '"') {
        const size_t end = json.find('"', p + 1);
        return json.substr(p + 1, end - p - 1);
    }
    size_t end = p;
    while (end < json.size() && json[end] != ',' && json[end] != '}' &&
           json[end] != '\n' && json[end] != '\r') {
        ++end;
    }
    return json.substr(p, end - p);
}

bool parse_golden(const std::string& json, std::vector<GoldenCase>& out,
                  std::string& err) {
    size_t pos = json.find("\"cases\"");
    if (pos == std::string::npos) {
        err = "no \"cases\" array";
        return false;
    }
    while (true) {
        const size_t obj = json.find("{", pos);
        if (obj == std::string::npos) break;
        // The case objects are the ones that carry a "rom" field; skip the
        // top-level "_comment" object (an array, so it has no braces) and the
        // per-case ones.
        const size_t rom_key = json.find("\"rom\"", obj);
        if (rom_key == std::string::npos) break;
        const size_t next_obj = json.find("{", obj + 1);
        if (next_obj != std::string::npos && rom_key > next_obj) {
            pos = next_obj;
            continue;
        }
        GoldenCase c;
        c.rom = field_after(json, obj, "rom");
        c.frames = std::atoi(field_after(json, obj, "frames").c_str());
        c.option = std::atoi(field_after(json, obj, "option").c_str());
        c.frame_stream =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "frame_stream").c_str(), nullptr, 16));
        c.last_frame =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "last_frame").c_str(), nullptr, 16));
        c.wram =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "wram").c_str(), nullptr, 16));
        c.prg_window =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "prg_window").c_str(), nullptr, 16));
        c.state_body =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "state_body").c_str(), nullptr, 16));
        c.state_body_len =
            static_cast<size_t>(std::strtoul(field_after(json, obj, "state_body_len").c_str(), nullptr, 10));
        c.savestate =
            static_cast<uint32_t>(std::strtoul(field_after(json, obj, "savestate").c_str(), nullptr, 16));
        c.savestate_len =
            static_cast<size_t>(std::strtoul(field_after(json, obj, "savestate_len").c_str(), nullptr, 10));
        if (c.rom.empty() || c.frames <= 0) {
            err = "malformed case entry";
            return false;
        }
        out.push_back(c);
        pos = obj + 1;
    }
    if (out.empty()) {
        err = "no cases parsed";
        return false;
    }
    return true;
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

void headless_setup() {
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
}

Capture run_once(const char* rom, int frames, int ram_option, int ram_seed) {
    Capture c;

    fceu11::Kill();
    if (!fceu11::Initialize()) {
        printf("      FAIL: Initialize() failed (option=%d)\n", ram_option);
        return c;
    }
    headless_setup();

    RAMInitOption = ram_option;
    RAMInitSeed = ram_seed;
    disableBatteryLoading = 1;   // keep PowerNES from re-randomising the seed
    xoroshiro128plus_seed(static_cast<unsigned int>(RAMInitSeed));

    FCEUGI* gi = fceu11::LoadGame(rom, 1, true);
    if (!gi) {
        printf("      FAIL: %s did not load (option=%d)\n", rom, ram_option);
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

    c.wram.resize(0x8000 - 0x6000);
    for (uint32_t a = 0x6000; a <= 0x7FFF; ++a) c.wram[a - 0x6000] = ARead[a](a);
    c.wram_hash = fnv1a(c.wram.data(), c.wram.size());

    c.prg.resize(0x10000 - 0x8000);
    for (uint32_t a = 0x8000; a <= 0xFFFF; ++a) c.prg[a - 0x8000] = ARead[a](a);
    c.prg_hash = fnv1a(c.prg.data(), c.prg.size());

    if (fceu11::g_cart) {
        c.state = fceu11::g_cart->save_mapper_state();
        c.state_len = c.state.size();
        c.state_hash = fnv1a(c.state.data(), c.state.size());
    }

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

void expect_eq(const char* what, uint32_t got, uint32_t want) {
    if (got == want) {
        ++g_pass;
        printf("      ok: %-22s %08X\n", what, got);
    } else {
        ++g_fail;
        printf("      FAIL: %-20s got=%08X want=%08X\n", what, got, want);
    }
}

void expect_len(const char* what, size_t got, size_t want) {
    if (got == want) {
        ++g_pass;
        printf("      ok: %-22s %zu bytes\n", what, got);
    } else {
        ++g_fail;
        printf("      FAIL: %-20s got=%zu want=%zu\n", what, got, want);
    }
}

void diff_bytes(const char* what, const std::vector<uint8_t>& a,
                const std::vector<uint8_t>& b) {
    const size_t n = a.size() < b.size() ? a.size() : b.size();
    for (size_t i = 0; i < n; ++i) {
        if (a[i] != b[i]) {
            printf("        %s first diff at offset 0x%zX: got=%02X want=%02X\n",
                   what, i, a[i], b[i]);
            return;
        }
    }
    if (a.size() != b.size()) {
        printf("        %s length differs: got=%zu want=%zu\n", what, a.size(),
               b.size());
    }
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper 0 behavioural golden (v2.0.10 P4) ===\n\n");

    const std::string json = read_file(kGoldenPath);
    if (json.empty()) {
        printf("FAIL: cannot read %s\n", kGoldenPath);
        return 1;
    }
    std::vector<GoldenCase> cases;
    std::string err;
    if (!parse_golden(json, cases, err)) {
        printf("FAIL: cannot parse %s (%s)\n", kGoldenPath, err.c_str());
        return 1;
    }
    printf("golden: %s (%zu cases)\n\n", kGoldenPath, cases.size());

    int ram_seed = 0;
    {
        const std::string s = field_after(json, 0, "ram_init_seed");
        ram_seed = std::atoi(s.c_str());
    }

    for (const GoldenCase& gc : cases) {
        printf("[%s | RAMInitOption=%d | %d frames]\n", gc.rom.c_str(),
               gc.option, gc.frames);
        const Capture c = run_once(gc.rom.c_str(), gc.frames, gc.option, ram_seed);
        if (!c.loaded) {
            ++g_fail;
            printf("      FAIL: cartridge did not load\n");
            continue;
        }
        expect_eq("frame stream hash", c.frames_hash, gc.frame_stream);
        expect_eq("last frame hash", c.last_frame, gc.last_frame);
        expect_eq("WRAM hash", c.wram_hash, gc.wram);
        if (c.wram_hash != gc.wram) diff_bytes("WRAM", c.wram, c.wram);
        expect_eq("PRG window hash", c.prg_hash, gc.prg_window);
        if (c.prg_hash != gc.prg_window) diff_bytes("PRG window", c.prg, c.prg);
        expect_len("state body length", c.state_len, gc.state_body_len);
        expect_eq("state body hash", c.state_hash, gc.state_body);
        expect_len("savestate length", c.ss_len, gc.savestate_len);
        expect_eq("savestate hash", c.ss_hash, gc.savestate);
    }

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_pass, g_fail);
    printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
