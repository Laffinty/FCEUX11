//! MMC3 framework expansion P1-d — the event channel's Rust-side constants.
//!
//! The channel is **one-way** (C++ -> Rust): C++ owns the engine hook slots
//! (`GameHBIRQHook` / `PPU_hook`) and forwards timer/PPU effects into
//! `fceux11_mapper_event(ctx, kind, a, b, &plan)`. Rust never registers a
//! callback and never calls back into C++; the only way a Rust board can ask
//! for an engine effect (including an IRQ line assertion) is a plan op.
//!
//! This module deliberately contains constants only. It has no function
//! pointers, no `extern "C"` declarations and no registries — the
//! single-direction guard in `lib.rs` enforces that.

/// HBlank / scanline callback: `a = scanline`, `b = scanline_ref`.
pub const EVENT_HBLANK: u32 = 1;

/// PPU CHR read hook: `a = A & 0x1FFF`.
pub const EVENT_PPU_CHR_READ: u32 = 2;

/// Whether `kind` is an event kind this ABI revision knows.
///
/// Unknown kinds are a hard error at the C ABI boundary (never silently
/// treated as an empty plan), matching the unknown-op / unknown-handler rule.
pub const fn is_known_event_kind(kind: u32) -> bool {
    matches!(kind, EVENT_HBLANK | EVENT_PPU_CHR_READ)
}

/// Hook variant id: plain scanline hook (`MMC3_hb`).
pub const HOOK_HB_NORMAL: u8 = 0;
/// Hook variant id: Kick Master / Shougi hack (extra clock on scanline 238).
pub const HOOK_HB_KICKMASTER: u8 = 1;
/// Hook variant id: PAL Star Wars hack (extra clock on scanline 240).
pub const HOOK_HB_PALSTARWARS: u8 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_kinds_are_frozen() {
        assert_eq!(EVENT_HBLANK, 1);
        assert_eq!(EVENT_PPU_CHR_READ, 2);
        assert!(is_known_event_kind(1));
        assert!(is_known_event_kind(2));
        assert!(!is_known_event_kind(0));
        assert!(!is_known_event_kind(3));
        assert!(!is_known_event_kind(99));
    }

    #[test]
    fn hook_variant_ids_are_distinct_and_frozen() {
        let all = [HOOK_HB_NORMAL, HOOK_HB_KICKMASTER, HOOK_HB_PALSTARWARS];
        assert_eq!(all, [0, 1, 2]);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
