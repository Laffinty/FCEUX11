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
// mapper_event_hook2_test.cpp -- P1-3: the full-address PPU event kind and
// the second scanline hook slot.
//
// What it pins:
//   * EVENT_PPU_FULL (3) and EVENT_SCANLINE2 (4) are accepted by the event
//     entry for an existing family (rc 0, empty plan); unknown kinds (0, 5,
//     99) are still a hard error;
//   * a full nametable address (>= 0x2000) is accepted unchanged: the Rust
//     source scan lives in the crate (the_event_entry_passes_a_unmasked) and
//     this test guards the C++ side -- no C++ line that forwards
//     EVENT_PPU_FULL may carry a 0x1FFF mask;
//   * the second scanline hook slot in the shared HookHolder: install_hb2
//     only touches GameHBIRQHook2, release clears only what it installed and
//     is idempotent, hb2 is independent from hb (GameHBIRQHook);
//   * EVENT_SCANLINE2 (4) is distinct from EVENT_HBLANK (1) and
//     EVENT_PPU_FULL (3) from EVENT_PPU_CHR_READ (2) -- a scanline2 event
//     must never be routed into the hblank kind, and the full-address kind
//     must never inherit kind 2's masked contract.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "rust/fceux11_rust.h"
#include "mapper_rust_bridge.h"
#include "ppu.h"        // GameHBIRQHook / GameHBIRQHook2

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

void dummy_hb(void) {}
void dummy_hb2(void) {}

// Lines in the hand-written C++ tree that mention a full-address forward
// must not carry a 0x1FFF mask.  Comments are skipped (a comment may quote
// the masked kind-2 contract).
std::vector<std::string> masked_full_address_lines(const std::filesystem::path& root) {
    std::vector<std::string> hits;
    for (const auto& entry : std::filesystem::recursive_directory_iterator(root)) {
        if (!entry.is_regular_file()) continue;
        const std::filesystem::path p = entry.path();
        const std::string ext = p.extension().string();
        if (ext != ".cpp" && ext != ".c" && ext != ".h" && ext != ".hpp") continue;
        const std::string rel = p.generic_string();
        if (rel.find("/rust/") != std::string::npos) continue;
        std::ifstream in(p, std::ios::binary);
        if (!in) continue;
        std::string line;
        int lineno = 0;
        while (std::getline(in, line)) {
            ++lineno;
            const size_t first = line.find_first_not_of(" \t");
            if (first == std::string::npos) continue;
            if (line.compare(first, 2, "//") == 0 || line[first] == '*') continue;
            if (line.find("EVENT_PPU_FULL") == std::string::npos &&
                line.find("EVENT_SCANLINE2") == std::string::npos) {
                continue;
            }
            if (line.find("0x1FFF") != std::string::npos ||
                line.find("0x1fff") != std::string::npos) {
                hits.push_back(rel + ":" + std::to_string(lineno) + " " + line);
            }
        }
    }
    return hits;
}

}  // namespace

int main() {
    std::printf("=== mapper event kinds + hook2 slot (P1-3) ===\n");

    // ---- the kind constants are distinct and frozen ------------------------
    check(FCEUX11_MAPPER_EVENT_HBLANK == 1, "EVENT_HBLANK is 1");
    check(FCEUX11_MAPPER_EVENT_PPU_CHR_READ == 2, "EVENT_PPU_CHR_READ is 2");
    check(FCEUX11_MAPPER_EVENT_PPU_FULL == 3, "EVENT_PPU_FULL is 3");
    check(FCEUX11_MAPPER_EVENT_SCANLINE2 == 4, "EVENT_SCANLINE2 is 4");
    check(FCEUX11_MAPPER_EVENT_SCANLINE2 != FCEUX11_MAPPER_EVENT_HBLANK,
          "SCANLINE2 is not the HBLANK kind");
    check(FCEUX11_MAPPER_EVENT_PPU_FULL != FCEUX11_MAPPER_EVENT_PPU_CHR_READ,
          "PPU_FULL is not the masked PPU_CHR_READ kind");

    // ---- the event entry accepts kind 3/4 and rejects unknown kinds --------
    const MapperSpec spec = nrom_spec();
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    check(fceux11_mapper_create(&spec, &init) == 0, "create an NROM context");
    MapperCtx* ctx = init.ctx;
    check(ctx != nullptr, "the context is live");

    Plan plan;
    std::memset(&plan, 0, sizeof(plan));
    check(fceux11_mapper_event(ctx, FCEUX11_MAPPER_EVENT_PPU_FULL, 0x2ABC, 0, &plan) == 0,
          "EVENT_PPU_FULL is accepted");
    check(plan.len == 0, "a board with no PPU logic yields an empty plan");
    check(fceux11_mapper_event(ctx, FCEUX11_MAPPER_EVENT_PPU_FULL, 0x3FFF, 0, &plan) == 0,
          "a full 0x3FFF address is accepted unchanged");
    check(fceux11_mapper_event(ctx, FCEUX11_MAPPER_EVENT_SCANLINE2, 123, 456, &plan) == 0,
          "EVENT_SCANLINE2 is accepted");
    check(fceux11_mapper_event(ctx, FCEUX11_MAPPER_EVENT_HBLANK, 123, 456, &plan) == 0,
          "EVENT_HBLANK still works");
    check(fceux11_mapper_event(ctx, 0, 0, 0, &plan) < 0, "kind 0 is still refused");
    check(fceux11_mapper_event(ctx, 5, 0, 0, &plan) < 0, "kind 5 is still refused");
    check(fceux11_mapper_event(ctx, 99, 0, 0, &plan) < 0, "kind 99 is still refused");
    check(fceux11_mapper_event(nullptr, FCEUX11_MAPPER_EVENT_PPU_FULL, 0, 0, &plan) < 0,
          "a null context is refused");
    check(fceux11_mapper_event(ctx, FCEUX11_MAPPER_EVENT_PPU_FULL, 0, 0, nullptr) < 0,
          "a null plan is refused");

    // ---- the C++ side never masks a full-address forward --------------------
    const std::filesystem::path src_root(FCEUX11_REPO_SRC_ROOT);
    const std::vector<std::string> masked = masked_full_address_lines(src_root);
    check(masked.empty(), "no C++ forward of EVENT_PPU_FULL / EVENT_SCANLINE2 carries a 0x1FFF mask");
    for (const std::string& m : masked) {
        std::printf("      %s\n", m.c_str());
    }

    // ---- the second scanline hook slot --------------------------------------
    void (*const save_hb)(void) = GameHBIRQHook;
    void (*const save_hb2)(void) = GameHBIRQHook2;
    GameHBIRQHook = nullptr;
    GameHBIRQHook2 = nullptr;
    {
        fceu11::mapper_bridge::HookHolder h;
        h.install_hb2(&dummy_hb2);
        check(GameHBIRQHook2 == &dummy_hb2, "install_hb2 sets GameHBIRQHook2");
        check(h.hb2 == &dummy_hb2, "install_hb2 remembers the slot");
        check(GameHBIRQHook == nullptr, "install_hb2 leaves GameHBIRQHook alone");
        check(h.hb == nullptr, "install_hb2 leaves the hb slot alone");
        h.install_hb(&dummy_hb);
        check(GameHBIRQHook == &dummy_hb, "install_hb sets GameHBIRQHook");
        check(GameHBIRQHook2 == &dummy_hb2, "install_hb leaves hb2 untouched");
        h.release();
        check(GameHBIRQHook == nullptr && GameHBIRQHook2 == nullptr,
              "release clears both scanline slots");
        check(h.hb == nullptr && h.hb2 == nullptr, "release forgets both slots");
        h.release();
        check(GameHBIRQHook == nullptr && GameHBIRQHook2 == nullptr,
              "release is idempotent");
    }
    {
        // A holder that installed nothing must not clear a foreign hook.
        GameHBIRQHook2 = &dummy_hb2;
        fceu11::mapper_bridge::HookHolder fresh;
        fresh.release();
        check(GameHBIRQHook2 == &dummy_hb2,
              "release leaves a hook it did not install alone");
        GameHBIRQHook2 = nullptr;
    }
    GameHBIRQHook = save_hb;
    GameHBIRQHook2 = save_hb2;

    fceux11_mapper_close(ctx);
    std::printf("RESULT: %s\n", g_fail == 0 ? "PASSED" : "FAILED");
    return g_fail == 0 ? 0 : 1;
}
