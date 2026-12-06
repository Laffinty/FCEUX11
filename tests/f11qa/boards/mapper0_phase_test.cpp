// FCEUX11 v2.0.10 mapper0→Rust P2 — init/power phase lock.
//
// What this test exists for (plan §1.4):
//
//   CartInfo::addSaveGameBuf() routes to the Cart object once `cart_obj` is
//   installed (src/cart.h:74-83), and the cart object is installed AFTER the
//   board init (src/ines.cpp:97). So where the battery entry is registered
//   decides which containers see it:
//
//     registered in init  (cart_obj == null) -> CartInfo::SaveGame only
//     registered in power (cart_obj != null) -> BOTH Cart::save_games_ and
//                                               CartInfo::SaveGame
//
//   The second shape is NOT a lost battery: Cart::addSaveGameBuf dual-writes
//   into currCartInfo->SaveGame (src/cart_class.cpp:229-238), and
//   FCEU_SaveGameSave reads that vector, so the .sav file is still written.
//   What it does break is parity with the legacy board (which registers in
//   init) and it hands Cart::save_battery / clear_battery a buffer the legacy
//   path never had. That is why this test asserts the *container counts*, not
//   "the file was written".
//
// The assertions below are all about WHERE the entry landed, not about the
// mapper's mapping behaviour:
//
//   leg1  battery cart, legacy backend: CartInfo::SaveGame has 1 entry and
//         Cart::save_games() has 0.
//   leg2  battery cart, rust backend: same two counts.
//   leg3  non-battery cart, rust backend: no entry anywhere.
//   leg4  the rust backend's power actually applied all 8 ops with 0 errors.
//   leg5  the rust backend's 16-byte state body matches the legacy one.
//   leg6  default backend is legacy (0) unless the environment says otherwise.
//
// Mutation map (each one-line change must turn the named leg red):
//   M4  move the addSaveGameBuf call into Mapper0RustPower  -> leg2's
//       "Cart::save_games() is empty" goes red (measured 2026-12-06:
//       13 passed / 1 failed). The CartInfo count stays 1 because of the
//       dual-write, which is exactly why the second count is the assertion.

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
#include "mapper0_rust.h"

namespace {

constexpr size_t kPrgBytes = 16384;

struct RomSpec {
    const char* filename;
    bool        battery;
    uint8_t     tag;
};

// iNES 1.0, mapper 0, 16 KiB PRG, CHR-RAM. byte 6 bit 1 is the battery flag.
bool write_test_rom(const RomSpec& s, const std::filesystem::path& path) {
    std::vector<uint8_t> file;
    file.reserve(16 + kPrgBytes);
    uint8_t hdr[16] = {0};
    hdr[0] = 'N';
    hdr[1] = 'E';
    hdr[2] = 'S';
    hdr[3] = 0x1A;
    hdr[4] = 1;                                   // 1 x 16 KiB PRG
    hdr[5] = 0;                                   // CHR-RAM
    hdr[6] = static_cast<uint8_t>(s.battery ? 0x02 : 0x00);
    hdr[7] = 0;                                   // mapper 0
    file.insert(file.end(), hdr, hdr + sizeof(hdr));
    file.resize(16 + kPrgBytes, 0xEA);            // NOP sled
    file[16] = s.tag;
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) return false;
    f.write(reinterpret_cast<const char*>(file.data()),
            static_cast<std::streamsize>(file.size()));
    return static_cast<bool>(f);
}

int g_passed = 0;
int g_failed = 0;

void check(bool ok, const char* what) {
    if (ok) {
        ++g_passed;
        printf("      ok: %s\n", what);
    } else {
        ++g_failed;
        printf("      FAIL: %s\n", what);
    }
}

// Load one cartridge with a forced backend, then report where the battery
// entry ended up.
struct PhaseResult {
    bool loaded = false;
    size_t cartinfo_entries = 0;
    size_t cart_entries = 0;
    int plan_len = 0;
    int plan_errors = 0;
    std::vector<uint8_t> state;
};

PhaseResult load_and_measure(const std::filesystem::path& dir, const RomSpec& s,
                             int backend) {
    PhaseResult r;
    const std::filesystem::path path = dir / s.filename;
    if (!write_test_rom(s, path)) {
        printf("      FAIL: cannot write %s\n", s.filename);
        return r;
    }
    fceu11::set_mapper_backend(backend);
    FCEUGI* gi = fceu11::LoadGame(path.string().c_str(), 1, true);
    if (!gi) {
        printf("      FAIL: %s did not load (backend=%d)\n", s.filename, backend);
        return r;
    }
    r.loaded = true;
    r.cartinfo_entries = currCartInfo ? currCartInfo->SaveGame.size() : 0;
    r.cart_entries = fceu11::g_cart ? fceu11::g_cart->save_games().size() : 0;
    r.plan_len = fceu11::mapper_last_plan_len();
    r.plan_errors = fceu11::mapper_last_plan_errors();
    if (fceu11::g_cart) r.state = fceu11::g_cart->save_mapper_state();
    fceu11::CloseGame();
    return r;
}

}  // namespace

int main() {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("=== mapper 0 init/power phase lock (v2.0.10 P2) ===\n\n");

    if (!fceu11::Initialize()) {
        printf("FAIL: fceu11::Initialize() returned false\n");
        return 1;
    }

    const std::filesystem::path dir =
        std::filesystem::temp_directory_path() / "f11qa_mapper0_phase";
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir, ec);
    if (ec) {
        printf("FAIL: cannot create the fixture directory\n");
        fceu11::Kill();
        return 1;
    }

    const RomSpec battery = {"m0_battery.nes", true, 0xB1};
    const RomSpec plain = {"m0_plain.nes", false, 0xB2};

    // ---- leg6: default backend -------------------------------------------
    printf("[leg6] default backend\n");
    {
        const char* env = std::getenv("FCEUX11_MAPPER_BACKEND");
        const int expected = (env && env[0] == '1') ? 1 : 0;
        check(fceu11::mapper_backend() == expected,
              "default backend is legacy (0) unless FCEUX11_MAPPER_BACKEND=1");
    }

    // ---- leg1: legacy, battery -------------------------------------------
    printf("[leg1] legacy backend, battery cart\n");
    PhaseResult legacy;
    {
        legacy = load_and_measure(dir, battery, 0);
        check(legacy.loaded, "cartridge loaded");
        check(legacy.cartinfo_entries == 1,
              "CartInfo::SaveGame holds exactly 1 battery entry");
        check(legacy.cart_entries == 0,
              "Cart::save_games() is empty (entry did not leak to the cart)");
    }

    // ---- leg2: rust, battery ---------------------------------------------
    printf("[leg2] rust backend, battery cart\n");
    PhaseResult rust;
    {
        rust = load_and_measure(dir, battery, 1);
        check(rust.loaded, "cartridge loaded");
        check(rust.cartinfo_entries == 1,
              "CartInfo::SaveGame holds exactly 1 battery entry");
        check(rust.cart_entries == 0,
              "Cart::save_games() is empty (entry did not leak to the cart)");
    }

    // ---- leg3: rust, no battery ------------------------------------------
    printf("[leg3] rust backend, non-battery cart\n");
    {
        const PhaseResult r = load_and_measure(dir, plain, 1);
        check(r.loaded, "cartridge loaded");
        check(r.cartinfo_entries == 0 && r.cart_entries == 0,
              "no save-game entry anywhere");
    }

    // ---- leg4: the plan was applied in full ------------------------------
    printf("[leg4] rust power plan\n");
    {
        check(rust.plan_len == 8, "all 8 power ops were applied");
        check(rust.plan_errors == 0, "the executor refused nothing");
    }

    // ---- leg5: state body parity -----------------------------------------
    printf("[leg5] 16-byte mapper state body\n");
    {
        check(legacy.state.size() == 16, "legacy body is 16 bytes");
        check(rust.state.size() == 16, "rust body is 16 bytes");
        check(legacy.state == rust.state,
              "rust body is byte-identical to legacy");
        if (legacy.state.size() == 16 && rust.state.size() == 16 &&
            legacy.state != rust.state) {
            printf("      legacy:");
            for (uint8_t b : legacy.state) printf(" %02X", b);
            printf("\n      rust:  ");
            for (uint8_t b : rust.state) printf(" %02X", b);
            printf("\n");
        }
    }

    std::filesystem::remove_all(dir, ec);
    fceu11::Kill();

    printf("\n=== Results ===\n");
    printf("Passed: %d\nFailed: %d\n", g_passed, g_failed);
    printf("RESULT: %s\n", g_failed == 0 ? "PASSED" : "FAILED");
    return g_failed == 0 ? 0 : 1;
}
