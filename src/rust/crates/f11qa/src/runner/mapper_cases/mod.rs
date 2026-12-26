//! Per-family case lists for the mapper byte-diff runner (P3 protocol, A1).
//!
//! Before A1 the whole table lived in one vec![] inside mapper_byte_diff.rs.
//! Every P3 family agent appends cases, so a single list made that file a
//! serialization point.  Now:
//!
//!   * 'migrated' -- the 176 cases that existed before the split (frozen order);
//!   * one module per P3 family, added by that family's agent;
//!   * 'all()' -- the composition, 'migrated' first, then each family in the
//!     order the integrator appends them.
//!
//! The split is behaviour-neutral: mapper_cases().len() is still 176 and the
//! order is locked by table_order_is_frozen in mapper_byte_diff.rs.

pub mod migrated;

use super::mapper_byte_diff::RomMapperCase;

/// The full ordered table.  **Integrator-owned**: append one family at a time.
pub fn all() -> Vec<RomMapperCase> {
    let mut out = migrated::cases();
    // P3 families: add 'out.extend(f01::cases());' here, in integration order.
    out
}
