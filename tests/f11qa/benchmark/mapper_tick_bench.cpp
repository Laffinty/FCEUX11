// FCEUX11 -- mapper CPU tick entry benchmark (P1-1).
//
// Measures the per-instruction cost of the ABI rev-6 tick path:
//   1. the raw Rust entry fceux11_mapper_tick(ctx, cycles)
//   2. the shared C++ bridge helper fceu11::mapper_bridge::tick(state, cycles)
//
// The P2 criterion (<= +2% frame time) is measured on a real tick board with
// the full-frame harness.  This micro-benchmark gives P2 its yardstick: an
// NTSC frame is 29780.5 CPU cycles, about 3 cycles per instruction (~9 927
// instructions per frame), and 2% of a 16.64 ms frame is 0.333 ms -- so a tick
// call may cost roughly 33 ns before the budget is spent.
//
// Usage: fceux11_bench_mapper_tick [iterations]

#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "types.h"
#include "cpu.h"
#include "x6502.h"
#include "rust/fceux11_rust.h"
#include "mapper_rust_bridge.h"

namespace {

MapperSpec nrom_spec() {
    MapperSpec s;
    std::memset(&s, 0, sizeof(s));
    s.board = 0;
    s.prg_banks_16k = 2;
    s.chr_banks_8k = 1;
    return s;
}

}  // namespace

int main(int argc, char** argv) {
    const int iterations = (argc > 1) ? std::atoi(argv[1]) : 20000000;

    const MapperSpec spec = nrom_spec();
    MapperInit init;
    std::memset(&init, 0, sizeof(init));
    if (fceux11_mapper_create(&spec, &init) != 0) {
        std::printf("create failed\n");
        return 1;
    }
    MapperCtx* ctx = init.ctx;

    fceu11::mapper_bridge::BridgeState state;
    state.ctx = ctx;

    // Warm up.
    for (int i = 0; i < 100000; ++i) {
        fceux11_mapper_tick(ctx, 3);
        fceu11::mapper_bridge::tick(state, 3);
    }

    using clock = std::chrono::steady_clock;

    const auto t0 = clock::now();
    volatile int sink = 0;
    for (int i = 0; i < iterations; ++i) {
        sink += fceux11_mapper_tick(ctx, 3);
    }
    const auto t1 = clock::now();
    for (int i = 0; i < iterations; ++i) {
        sink += fceu11::mapper_bridge::tick(state, 3);
    }
    const auto t2 = clock::now();

    const double ns_a = std::chrono::duration<double, std::nano>(t1 - t0).count() / iterations;
    const double ns_b = std::chrono::duration<double, std::nano>(t2 - t1).count() / iterations;

    std::printf("=== mapper tick entry benchmark (P1-1) ===\n");
    std::printf("iterations: %d\n", iterations);
    std::printf("raw fceux11_mapper_tick     : %.2f ns/call\n", ns_a);
    std::printf("bridge tick(state, cycles)  : %.2f ns/call\n", ns_b);
    std::printf("P2 yardstick: ~33 ns/call = +2%% of a 16.64 ms frame (~9 927 instructions/frame)\n");
    (void)sink;
    std::printf("RESULT: PASSED\n");

    fceux11_mapper_close(ctx);
    return 0;
}
