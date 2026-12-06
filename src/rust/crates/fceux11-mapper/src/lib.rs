//! FCEUX11 mapper core — the Rust side of the mapper normalisation.
//!
//! **P0 scope**: this crate exists, is a member of the workspace, is linked
//! into `fceux11_rust.lib`, and its C ABI reaches the generated header. The
//! only export is a probe; the mapper-0 state machine lands in P1
//! (`nrom.rs` / `plan.rs`, see `docs/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md`).
//!
//! Why a separate crate rather than a module of the root crate: the mapper
//! core is a pure state machine with no engine dependency, and a leaf crate
//! lets `cargo test -p fceux11-mapper` run without the emulator. The cost is
//! the two known build hazards the plan calls out -- a path crate in the LTO
//! graph (R14) and a generated header that can go stale (AGENTS.md pit 10).
//! P0 exists to measure both instead of assuming.

pub mod ffi;

/// ABI revision of the mapper C surface.
///
/// Bumped whenever a `#[no_mangle]` signature or a `#[repr(C)]` layout in
/// this crate changes. The intended consumer is the C++ loader, which should
/// refuse a mismatch instead of calling into a stale layout.
pub const ABI_REVISION: u32 = 1;

/// Return [`ABI_REVISION`] as a plain value.
pub const fn abi_revision() -> u32 {
    ABI_REVISION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_revision_is_stable() {
        assert_eq!(ABI_REVISION, 1);
        assert_eq!(abi_revision(), ABI_REVISION);
    }
}
