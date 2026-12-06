//! C ABI surface of the mapper core.
//!
//! P0 exports a single probe. It is `#[unsafe(no_mangle)]` on purpose: P0's
//! exit criterion is that cbindgen emits this declaration into
//! `src/rust/fceux11_rust.h` **and** that the symbol survives fat LTO into
//! `build/src/rust/target/<target>/release/fceux11_rust.lib`.
//!
//! If the symbol is missing from the archive, the crate belongs in the root
//! crate as a module instead (plan K1) -- the fix is a layout decision, not a
//! build-flag tweak, because the repo has already lost this exact argument
//! once (R14).

use crate::ABI_REVISION;

/// P0 probe: returns the mapper ABI revision.
///
/// C++ does not call this yet. The two halves of the P0 check are
/// `dumpbin /linkermember:1` (symbol present) and the generated header
/// (declaration present); the real ABI lands in P1.
#[unsafe(no_mangle)]
pub extern "C" fn fceux11_mapper0_probe() -> u32 {
    ABI_REVISION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_returns_abi_revision() {
        assert_eq!(fceux11_mapper0_probe(), crate::ABI_REVISION);
    }
}
