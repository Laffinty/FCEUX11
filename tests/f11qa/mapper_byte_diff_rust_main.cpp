// KagamiQA Task 1 (mapper) — Thin C++ shim for the Rust mapper
// byte-diff harness.
//
// Replaces tests/core/mapper_byte_diff_test.cpp once parity (C++ vs
// Rust over the 175 mapper cases in fixtures/golden_mapper/) is
// verified. The Rust side provides:
//   extern "C" int kagami_qa_mapper_byte_diff_main(int argc, const char** argv);
// implemented in src/rust/crates/kagami-qa/src/runner/mapper_byte_diff.rs
// and re-exported by src/rust/src/lib.rs (fceux11_rust.lib).
//
// Usage is identical to the C++ runner:
//   kagami_qa_mapper_byte_diff_runner   (verify mode)
//   kagami_qa_mapper_byte_diff_runner --generate <name>...
//       capture the named cases into fixtures/golden_mapper/<name>.bin.
//
// NOTE: --generate was re-added by the external MMC3 board plan (P0) with two
// hard limits, because the C++ harness that used to own the capture path was
// deleted: the case names must be given explicitly, and an existing golden is
// never overwritten.

#include <cstdio>
#include <cstring>

extern "C" {
    /// Entry point into the Rust kagami-qa mapper byte-diff harness
    /// (direct mode).
    int kagami_qa_mapper_byte_diff_main(int argc, const char** argv);
}

int main(int argc, char** argv) {
    // `--generate <name>...` is forwarded to the Rust harness, which refuses
    // an empty name list and never overwrites an existing golden.
    return kagami_qa_mapper_byte_diff_main(argc, const_cast<const char**>(argv));
}
