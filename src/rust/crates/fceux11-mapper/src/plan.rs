//! Mapping plan — the only language the C++ executor understands.
//!
//! A mapper never writes to the bus. It returns a list of [`PlanOp`]s and the
//! C++ side applies them through the existing `Bus::setprg* / setchr* /
//! setmirror*` and `SetReadHandler / SetWriteHandler` entry points. That keeps
//! the bank-number-to-page-pointer mask math in exactly one place (C++), so
//! the Rust port cannot grow a second, subtly different copy of it.
//!
//! The op numbering is frozen: adding a capability means adding a kind, never
//! renumbering an existing one, because a C++ executor built against an older
//! table must fail loudly rather than mis-apply an op.

/// Maximum ops in one plan.
///
/// NROM needs 8. The bound exists so a plan is a fixed-size `#[repr(C)]`
/// value the C++ side can hold on its stack with no allocation and no
/// lifetime question.
pub const MAX_PLAN_OPS: usize = 16;

/// Op kinds. Values are part of the ABI (see module docs).
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OpKind {
    /// `setprg8(a, b)`
    SetPrg8 = 1,
    /// `setprg8r(aux /*chip*/, a /*addr*/, b /*bank*/)`
    SetPrg8r = 2,
    /// `setprg16(a, b)`
    SetPrg16 = 3,
    /// `setprg32(a, b)`
    SetPrg32 = 4,
    /// `setchr1(a, b)`
    SetChr1 = 5,
    /// `setchr4(a, b)`
    SetChr4 = 6,
    /// `setchr8(b)`
    SetChr8 = 7,
    /// `setmirror(a)`
    SetMirror = 8,
    /// `setmirrorw(a, b, c, d)` — c/d are not representable in one op yet.
    SetMirrorW = 9,
    /// `setntamem(a /*addr*/, b /*ram*/)`
    SetNtaMem = 10,
    /// `SetReadHandler(a /*start*/, b /*end*/, handler(aux))`
    InstallRead = 11,
    /// `SetWriteHandler(a /*start*/, b /*end*/, handler(aux))`
    InstallWrite = 12,
    /// `FCEU_CheatAddRAM(a /*pages*/, b /*addr*/)`
    CheatRam = 13,
}

/// Handler id for the shared C++ `CartBR` read handler.
pub const HANDLER_CART_BR: u8 = 0;
/// Handler id for the shared C++ `CartBW` write handler.
pub const HANDLER_CART_BW: u8 = 0;

/// Handler id for the latch family's own write handler.
///
/// The latch boards install this instead of `CartBW` on their `$8000-$FFFF`
/// window: it forwards the write to the mapper (which computes the new latch
/// value and hands back a plan) and the executor applies that plan.
///
/// **Additive only.** `HANDLER_CART_BR` and `HANDLER_CART_BW` keep their
/// existing values, because the mapper-0 ABI is frozen — an older C++
/// executor built against the old table must keep working.
pub const HANDLER_LATCH_WRITE: u8 = 1;

/// One effect. `a` / `b` / `aux` meaning depends on [`OpKind::kind`].
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PlanOp {
    pub kind: u8,
    pub aux: u8,
    pub _pad: u16,
    pub a: u32,
    pub b: u32,
}

impl PlanOp {
    pub const fn new(kind: OpKind, aux: u8, a: u32, b: u32) -> Self {
        Self {
            kind: kind as u8,
            aux,
            _pad: 0,
            a,
            b,
        }
    }
}

/// A fixed-capacity plan. `len` ops are meaningful; the tail is zeroed.
///
/// The array length is written as a **literal** rather than as
/// [`MAX_PLAN_OPS`] on purpose. `src/rust/build.rs`'s `extract_body` drops
/// every `#define` line while merging per-crate headers into
/// `fceux11_rust.h`, so a header that says `ops[MAX_PLAN_OPS]` would not
/// compile on the C++ side (`MAX_PLAN_OPS` undeclared). The literal keeps the
/// generated header self-contained; `plan_array_length_matches_the_constant`
/// is what keeps the two from drifting.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub len: u32,
    pub ops: [PlanOp; 16],
}

/// A plan was full. Returned instead of truncating: a silently dropped op is
/// exactly the kind of defect this port is meant to make impossible.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PlanFull;

impl Default for Plan {
    fn default() -> Self {
        Self::new()
    }
}

impl Plan {
    pub const fn new() -> Self {
        Self {
            len: 0,
            ops: [PlanOp::new(OpKind::SetPrg8, 0, 0, 0); MAX_PLAN_OPS],
        }
    }

    /// Drop every op. Called at the top of each mapper entry point so a plan
    /// is never the leftover of a previous call.
    pub fn clear(&mut self) {
        self.len = 0;
        self.ops = [PlanOp::new(OpKind::SetPrg8, 0, 0, 0); MAX_PLAN_OPS];
    }

    /// Append one op, or refuse if the plan is full.
    pub fn push(&mut self, op: PlanOp) -> Result<(), PlanFull> {
        let idx = self.len as usize;
        if idx >= MAX_PLAN_OPS {
            return Err(PlanFull);
        }
        self.ops[idx] = op;
        self.len += 1;
        Ok(())
    }

    /// The meaningful ops.
    pub fn as_slice(&self) -> &[PlanOp] {
        &self.ops[..self.len as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_plan_is_empty() {
        let plan = Plan::new();
        assert_eq!(plan.len, 0);
        assert!(plan.as_slice().is_empty());
    }

    #[test]
    fn clear_resets_len_and_tail() {
        let mut plan = Plan::new();
        plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 7)).unwrap();
        plan.clear();
        assert_eq!(plan.len, 0);
        assert_eq!(plan.ops[0].b, 0);
    }

    #[test]
    fn push_fills_in_order() {
        let mut plan = Plan::new();
        plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, 1)).unwrap();
        plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 2)).unwrap();
        assert_eq!(plan.len, 2);
        assert_eq!(plan.as_slice()[0].kind, OpKind::SetPrg16 as u8);
        assert_eq!(plan.as_slice()[1].b, 2);
    }

    #[test]
    fn push_refuses_to_overflow_instead_of_truncating() {
        let mut plan = Plan::new();
        for _ in 0..MAX_PLAN_OPS {
            plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0)).unwrap();
        }
        assert_eq!(plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0)), Err(PlanFull));
        assert_eq!(plan.len as usize, MAX_PLAN_OPS);
    }

    #[test]
    fn op_kinds_are_stable_numbers() {
        // Renumbering any of these is an ABI break; the C++ executor is
        // written against these literals.
        assert_eq!(OpKind::SetPrg8 as u8, 1);
        assert_eq!(OpKind::SetPrg8r as u8, 2);
        assert_eq!(OpKind::SetPrg16 as u8, 3);
        assert_eq!(OpKind::SetPrg32 as u8, 4);
        assert_eq!(OpKind::SetChr1 as u8, 5);
        assert_eq!(OpKind::SetChr4 as u8, 6);
        assert_eq!(OpKind::SetChr8 as u8, 7);
        assert_eq!(OpKind::SetMirror as u8, 8);
        assert_eq!(OpKind::SetMirrorW as u8, 9);
        assert_eq!(OpKind::SetNtaMem as u8, 10);
        assert_eq!(OpKind::InstallRead as u8, 11);
        assert_eq!(OpKind::InstallWrite as u8, 12);
        assert_eq!(OpKind::CheatRam as u8, 13);
    }

    #[test]
    fn the_latch_write_handler_id_is_one() {
        // The C++ executor cannot see this constant: cbindgen emits Rust
        // `const` items as `#define`, and `src/rust/build.rs`'s `extract_body`
        // drops every `#define` while merging the per-crate headers into
        // `fceux11_rust.h`.  The C++ side therefore uses the literal 1, and
        // THIS assertion is what keeps the two from drifting apart.
        assert_eq!(HANDLER_LATCH_WRITE, 1);
    }

    #[test]
    fn the_cart_handler_ids_keep_their_frozen_values() {
        // The mapper-0 ABI is frozen: its executor rejects any `aux` other
        // than 0, so these must stay 0.
        assert_eq!(HANDLER_CART_BR, 0);
        assert_eq!(HANDLER_CART_BW, 0);
    }

    #[test]
    fn plan_op_layout_is_12_bytes() {
        // C++ reads this struct directly; a padding surprise would silently
        // misalign every op after the first.
        assert_eq!(std::mem::size_of::<PlanOp>(), 12);
        assert_eq!(std::mem::align_of::<PlanOp>(), 4);
    }

    #[test]
    fn plan_array_length_matches_the_constant() {
        // The struct spells the array length as a literal (see its docs), so
        // this is the only thing keeping the two in step.
        assert_eq!(MAX_PLAN_OPS, 16);
        assert_eq!(Plan::new().ops.len(), MAX_PLAN_OPS);
        assert_eq!(
            std::mem::size_of::<Plan>(),
            4 + MAX_PLAN_OPS * std::mem::size_of::<PlanOp>()
        );
    }
}
