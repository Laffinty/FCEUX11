//! FCEUX11 mapper core — the Rust side of the mapper normalisation.
//!
//! **P1 scope**: mapper 0 (NROM) and the datalatch family (mappers 2/3/7/13)
//! as pure state machines, plus the plan encoding and one C ABI. Nothing here
//! touches the emulator: the crate has no dependencies, so
//! `cargo test -p fceux11-mapper` runs without an engine and without a ROM.
//!
//! Architecture in one line: **Rust decides, C++ executes.** A mapper returns
//! a [`plan::Plan`] of effects; a C++ executor (`src/mapper_rust_exec.cpp`) is
//! the only thing that writes to the bus. See
//! `docs/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md`.
//!
//! Module map:
//!
//! * [`plan`] — the op table and the fixed-capacity plan value.
//! * [`state`] — mapper 0's 16-byte mapper-state body, byte-for-byte with C++.
//! * [`core`] — the one spec the C ABI speaks, the one error type, and the
//!   projections onto each family's own input.
//! * [`boards`] — the state machines themselves.
//!   * [`boards::nrom`] — mapper 0 (spec, WRAM ownership, power plan).
//!   * [`boards::latch`] — the datalatch family: one shared core plus four
//!     independent board modules.
//! * [`ffi`] — the single `extern "C"` surface and its ownership rules.

pub mod boards;
pub mod core;
pub mod ffi;
pub mod plan;
pub mod state;

/// ABI revision of the mapper C surface.
///
/// Bumped whenever a `#[no_mangle]` signature or a `#[repr(C)]` layout in this
/// crate changes. P1 unified the two per-family surfaces into one
/// board-parameterised set (`fceux11_mapper_*`), which changed both the spec
/// and the init struct, hence 3. The intended consumer is the C++ loader,
/// which should refuse a mismatch instead of calling into a stale layout.
pub const ABI_REVISION: u32 = 3;

/// Return [`ABI_REVISION`] as a plain value.
pub const fn abi_revision() -> u32 {
    ABI_REVISION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_revision_is_stable() {
        assert_eq!(ABI_REVISION, 3);
        assert_eq!(abi_revision(), ABI_REVISION);
    }

    #[test]
    fn the_crate_has_no_dependencies() {
        // P1's exit criterion includes "pure": a dependency creeping in here
        // would make the mapper core compile-time coupled to the engine, and
        // would put a path crate back on the LTO path R14 is sensitive to.
        let manifest = include_str!("../Cargo.toml");
        let deps = manifest
            .split("[dependencies]")
            .nth(1)
            .expect("a [dependencies] section must exist");
        let non_comment = deps
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .count();
        assert_eq!(non_comment, 0, "fceux11-mapper must stay dependency-free");
    }
}
