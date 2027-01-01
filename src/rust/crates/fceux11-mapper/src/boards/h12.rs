//! Mapper family origH12 (sachen.cpp, 15 iNES faces) on the Rust backend
//! (P3 batch 3 worker D).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-3B-迁移派活基线-2027-01-01.md.
//! Legacy source: `src/boards/sachen.cpp` (iNES 133, 136, 137, 138, 139, 141,
//! 143, 145, 146, 147, 148, 149, 150, 160, 243; the UNIF names map onto the
//! same Init symbols via unif_bmap.h).
//!
//! One board is selected by `spec.board`:
//!
//! | board | Init symbol      | cells                          | write window        | read hook |
//! |-------|------------------|--------------------------------|---------------------|-----------|
//! | 133   | SA72008_Init     | LATC(1)                        | $4100-$5FFF SAWrite | -         |
//! | 136   | TCU02_Init       | LATC(1)                        | $4100-$FFFF TCU02   | TCU02Read |
//! | 137   | S8259D_Init      | LATC(8), CMD(1) type 3         | $4100-$7FFF S8259   | -         |
//! | 138   | S8259B_Init      | LATC(8), CMD(1) type 1         | $4100-$7FFF S8259   | -         |
//! | 139   | S8259C_Init      | LATC(8), CMD(1) type 2         | $4100-$7FFF S8259   | -         |
//! | 141   | S8259A_Init      | LATC(8), CMD(1) type 0         | $4100-$7FFF S8259   | -         |
//! | 143   | TCA01_Init       | (none)                         | (none)              | TCA01Read |
//! | 145   | SA72007_Init     | LATC(1)                        | $4100-$5FFF SAWrite | -         |
//! | 146   | SA0161M_Init     | LATC(1)                        | $4100-$5FFF SAWrite | -         |
//! | 147   | TCU01_Init       | LATC(1)                        | $4100-$FFFF TCU01   | -         |
//! | 148   | SA0037_Init      | LATC(1)                        | $8000-$FFFF SADWrite| -         |
//! | 149   | SA0036_Init      | LATC(1)                        | $8000-$FFFF SADWrite| -         |
//! | 150   | S74LS374N_Init   | LATC(5), CMD(1), DIP(1)        | $4100-$7FFF 374N    | 374NRead  |
//! | 160   | SA009_Init       | LATC(1)                        | $4100-$5FFF SAWrite | -         |
//! | 243   | S74LS374NA_Init  | LATC(5), CMD(1)                | $4100-$7FFF 374NA   | -         |
//!
//! * No Init has an Init-phase mapping (begin() is empty on every face).
//! * Every read hook is a C++ thunk in `src/mapper_p3h_rust.cpp` that reads
//!   the Rust-owned cells (`LATC` / `CMD` / `DIP`) and the CPU data bus
//!   (same pattern as origF03's EH8813A read thunk); it never calls back into
//!   Rust.
//! * Legacy shares `cmd`/`dip`/`latch[]`/`type`/`WSync` as file-scope
//!   statics across faces.  Here they are per-context cells (or the `Kind`),
//!   so each face is self-contained; in a fresh process (how every face is
//!   driven) the initial values are identical.
//! * 243's legacy `S74LS374NA_Init` installs `GameStateRestore =
//!   S74LS374NRestore`, which calls the **N** `S74LS374NSynco` (setchr8 over
//!   latch[1] | latch[3] | latch[4]) even though its Power uses the **NA**
//!   synco (setchr8 over latch[1] only).  `sync_n` is used for both 150 and
//!   243 restores, `sync_na` only for 243 Power / writes.
//! * Only 150 has `info->Reset`; 143 has no `GameStateRestore` and no cells.
//! * snapshot is the 16-byte StrategyA body on every face.

#![allow(non_upper_case_globals)]

use crate::core::{MapperError, MapperSpec};
use crate::plan::{OpKind, Plan, PlanOp, HANDLER_CART_BR};
use crate::state_cells::StateCells;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// `setmirror` argument constants (cart.h MI_* values).
pub const MIRROR_H: u32 = 0;
pub const MIRROR_V: u32 = 1;
pub const MIRROR_0: u32 = 2;
pub const MIRROR_1: u32 = 3;

// Handler ids.  The names and values are mirrored verbatim in
// src/mapper_p3h_rust.cpp (cross-language lock test in lib.rs).
/// S74LS374NRead ($4100-$5FFF read thunk on board 150).
pub const kP3H_S74LS374N_READ: u8 = 233;
/// TCU02Read ($4100 read thunk on board 136).
pub const kP3H_TCU02_READ: u8 = 234;
/// TCA01Read ($4100-$5FFF read thunk on board 143).
pub const kP3H_TCA01_READ: u8 = 235;
/// S74LS374NWrite ($4100-$7FFF on board 150).
pub const kP3H_S74LS374N_WRITE: u8 = 238;
/// S74LS374NAWrite ($4100-$7FFF on board 243).
pub const kP3H_S74LS374NA_WRITE: u8 = 239;
/// S8259Write ($4100-$7FFF on boards 137/138/139/141).
pub const kP3H_S8259_WRITE: u8 = 240;
/// SAWrite ($4100-$5FFF on boards 133/145/146/160).
pub const kP3H_SA_WRITE: u8 = 241;
/// SADWrite ($8000-$FFFF on boards 148/149).
pub const kP3H_SAD_WRITE: u8 = 242;
/// TCU01Write ($4100-$FFFF on board 147).
pub const kP3H_TCU01_WRITE: u8 = 243;
/// TCU02Write ($4100-$FFFF on board 136).
pub const kP3H_TCU02_WRITE: u8 = 244;

/// The 15 sachen iNES faces.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Sa72008,
    Tcu02,
    S8259D,
    S8259B,
    S8259C,
    S8259A,
    Tca01,
    Sa72007,
    Sa0161M,
    Tcu01,
    Sa0037,
    Sa0036,
    S74ls374N,
    Sa009,
    S74ls374NA,
}

impl Kind {
    pub fn board_code(self) -> u32 {
        match self {
            Kind::Sa72008 => 133,
            Kind::Tcu02 => 136,
            Kind::S8259D => 137,
            Kind::S8259B => 138,
            Kind::S8259C => 139,
            Kind::S8259A => 141,
            Kind::Tca01 => 143,
            Kind::Sa72007 => 145,
            Kind::Sa0161M => 146,
            Kind::Tcu01 => 147,
            Kind::Sa0037 => 148,
            Kind::Sa0036 => 149,
            Kind::S74ls374N => 150,
            Kind::Sa009 => 160,
            Kind::S74ls374NA => 243,
        }
    }

    /// Legacy `S8259*_Init` sets the file-scope `type` to this value.
    fn s8259_type(self) -> u8 {
        match self {
            Kind::S8259A => 0,
            Kind::S8259B => 1,
            Kind::S8259C => 2,
            Kind::S8259D => 3,
            _ => 0,
        }
    }

    fn is_s8259(self) -> bool {
        matches!(self, Kind::S8259A | Kind::S8259B | Kind::S8259C | Kind::S8259D)
    }

    /// Whether the legacy Init installs `info->Reset` (150 only).
    pub fn has_reset(self) -> bool {
        matches!(self, Kind::S74ls374N)
    }

    /// Whether the legacy Init installs `GameStateRestore` (all but 143).
    pub fn has_restore(self) -> bool {
        !matches!(self, Kind::Tca01)
    }

    /// Legacy `AddExState` order per face.
    fn cell_defs(self) -> &'static [(&'static [u8], usize)] {
        match self {
            Kind::Sa72008 | Kind::Tcu02 | Kind::Sa72007 | Kind::Sa0161M | Kind::Tcu01
            | Kind::Sa0037 | Kind::Sa0036 | Kind::Sa009 => &[(b"LATC\0", 1)],
            Kind::S8259A | Kind::S8259B | Kind::S8259C | Kind::S8259D => {
                &[(b"LATC\0", 8), (b"CMD\0", 1)]
            }
            Kind::S74ls374N => &[(b"LATC\0", 5), (b"CMD\0", 1), (b"DIP\0", 1)],
            Kind::S74ls374NA => &[(b"LATC\0", 5), (b"CMD\0", 1)],
            Kind::Tca01 => &[],
        }
    }
}

fn kind_for(board: u32) -> Option<Kind> {
    match board {
        133 => Some(Kind::Sa72008),
        136 => Some(Kind::Tcu02),
        137 => Some(Kind::S8259D),
        138 => Some(Kind::S8259B),
        139 => Some(Kind::S8259C),
        141 => Some(Kind::S8259A),
        143 => Some(Kind::Tca01),
        145 => Some(Kind::Sa72007),
        146 => Some(Kind::Sa0161M),
        147 => Some(Kind::Tcu01),
        148 => Some(Kind::Sa0037),
        149 => Some(Kind::Sa0036),
        150 => Some(Kind::S74ls374N),
        160 => Some(Kind::Sa009),
        243 => Some(Kind::S74ls374NA),
        _ => None,
    }
}

/// Whether the ABI spec's board belongs to the H12 family.
pub fn owns_board(board: u32) -> bool {
    kind_for(board).is_some()
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same H12 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn lat_r(latch: *mut u8, i: usize) -> u8 {
    // SAFETY: i is bounded by the LATC cell length at every call site.
    unsafe { *latch.add(i) }
}

#[inline]
fn lat_w(latch: *mut u8, i: usize, v: u8) {
    // SAFETY: same as lat_r().
    unsafe { *latch.add(i) = v; }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family origH12 state machine (15 sachen iNES faces).
pub struct H12 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    latch: *mut u8,
    latch_len: usize,
    cmd: *mut u8,
    dip: *mut u8,
}

impl H12 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = kind_for(spec.board).ok_or(MapperError::BadSpec)?;
        let defs = kind.cell_defs();
        let mut cells = StateCells::new();
        let mut latch = core::ptr::null_mut();
        let mut latch_len = 0usize;
        let mut cmd = core::ptr::null_mut();
        let mut dip = core::ptr::null_mut();
        for (i, (tag, len)) in defs.iter().enumerate() {
            let p = cells.add(tag, *len).map_err(|_| MapperError::BadSpec)?;
            if i == 0 {
                latch = p;
                latch_len = *len;
            } else if *tag == b"CMD\0" {
                cmd = p;
            } else if *tag == b"DIP\0" {
                dip = p;
            }
        }
        Ok(Self {
            spec,
            kind,
            cells,
            latch,
            latch_len,
            cmd,
            dip,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.spec.board
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Pointer to the LATC cell (bridge read thunks / tests); null for 143.
    pub fn latch_ptr(&self) -> *mut u8 {
        self.latch
    }

    pub fn latch_len(&self) -> usize {
        self.latch_len
    }

    pub fn cmd_ptr(&self) -> *mut u8 {
        self.cmd
    }

    pub fn dip_ptr(&self) -> *mut u8 {
        self.dip
    }

    #[inline]
    fn cmd_val(&self) -> u8 {
        if self.cmd.is_null() {
            0
        } else {
            rd(self.cmd)
        }
    }

    /// Legacy S74LS374MSync(mirr).
    fn mirror_sync(plan: &mut Plan, mirr: u8) -> Result<(), MapperError> {
        match mirr & 3 {
            0 => emit(plan, OpKind::SetMirror, 0, MIRROR_V, 0)?,
            1 => emit(plan, OpKind::SetMirror, 0, MIRROR_H, 0)?,
            2 => plan.push(PlanOp::set_mirror_w(0, 1, 1, 1))?,
            _ => emit(plan, OpKind::SetMirror, 0, MIRROR_0, 0)?,
        }
        Ok(())
    }

    /// Legacy S74LS374NSynco() (boards 150 and 243's restore).
    fn sync_n(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let l = self.latch;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (lat_r(l, 0)) as u32)?;
        emit(
            plan,
            OpKind::SetChr8,
            0,
            0,
            (lat_r(l, 1) | lat_r(l, 3) | lat_r(l, 4)) as u32,
        )?;
        let mirr = lat_r(l, 2);
        Self::mirror_sync(plan, mirr)
    }

    /// Legacy S74LS374NASynco() (board 243 power / writes).
    fn sync_na(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let l = self.latch;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (lat_r(l, 0)) as u32)?;
        emit(plan, OpKind::SetChr8, 0, 0, (lat_r(l, 1)) as u32)?;
        let mirr = lat_r(l, 2);
        Self::mirror_sync(plan, mirr)
    }

    /// Legacy S8259Synco() (boards 137/138/139/141).
    fn sync_8259(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let l = self.latch;
        emit(plan, OpKind::SetPrg32, 0, 0x8000, (lat_r(l, 5) & 7) as u32)?;
        if self.spec.unif_chrram == 0 {
            let ty = self.kind.s8259_type();
            for x in 0..4usize {
                let bank: u32 = if (lat_r(l, 7) & 1) != 0 {
                    (lat_r(l, 0) & 0x7) as u32 | (((lat_r(l, 4) & 7) as u32) << 3)
                } else {
                    (lat_r(l, x) & 0x7) as u32 | (((lat_r(l, 4) & 7) as u32) << 3)
                };
                let addr2 = 0x800u32 * x as u32;
                match ty {
                    0 => {
                        let b = (bank << 1) | (x as u32 & 1);
                        emit(plan, OpKind::SetChr2, 0, addr2, b)?;
                    }
                    1 => {
                        emit(plan, OpKind::SetChr2, 0, addr2, bank)?;
                    }
                    2 => {
                        let b = (bank << 2) | (x as u32 & 3);
                        emit(plan, OpKind::SetChr2, 0, addr2, b)?;
                    }
                    _ => {
                        let mut b = (lat_r(l, x) & 7) as u32;
                        match x & 3 {
                            1 => b |= ((lat_r(l, 4) & 1) as u32) << 4,
                            2 => b |= ((lat_r(l, 4) & 2) as u32) << 3,
                            3 => {
                                b |= ((lat_r(l, 4) & 4) as u32) << 2
                                    | ((lat_r(l, 6) & 1) as u32) << 3
                            }
                            _ => {}
                        }
                        emit(plan, OpKind::SetChr1, 0, 0x400u32 * x as u32, b)?;
                        emit(plan, OpKind::SetChr4, 0, 0x1000, !0u32)?;
                    }
                }
            }
        }
        let l7 = lat_r(l, 7);
        if (l7 & 1) == 0 {
            Self::mirror_sync(plan, l7 >> 1)
        } else {
            emit(plan, OpKind::SetMirror, 0, MIRROR_V, 0)
        }
    }

    /// Per-face WSync() of the SA* / TCU* boards.
    fn wsync(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let l = self.latch;
        let v = lat_r(l, 0);
        match self.kind {
            Kind::Sa72008 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, ((v >> 2) & 1) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, (v & 3) as u32)?;
            }
            Kind::Sa72007 | Kind::Sa0036 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetChr8, 0, 0, (v >> 7) as u32)?;
            }
            Kind::Sa0161M | Kind::Sa0037 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, ((v >> 3) & 1) as u32)?;
                emit(plan, OpKind::SetChr8, 0, 0, (v & 7) as u32)?;
            }
            Kind::Sa009 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetChr8, 0, 0, (v & 1) as u32)?;
            }
            Kind::Tcu01 => {
                let prg = (((v & 0x80) >> 6) | ((v >> 2) & 1)) as u32;
                emit(plan, OpKind::SetPrg32, 0, 0x8000, prg)?;
                emit(plan, OpKind::SetChr8, 0, 0, ((v >> 3) & 0xF) as u32)?;
            }
            Kind::Tcu02 => {
                emit(plan, OpKind::SetPrg32, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetChr8, 0, 0, (v & 3) as u32)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// No legacy Init in sachen.cpp has an Init-phase mapping.
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy Power() of the selected face.
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        let l = self.latch;
        match self.kind {
            Kind::S74ls374N => {
                // S74LS374NPower: dip = 0; latch[0..4] = 0; Synco; hooks.
                wr(self.dip, 0);
                for i in 0..5 {
                    lat_w(l, i, 0);
                }
                self.sync_n(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_S74LS374N_WRITE, 0x4100, 0x7FFF)?;
                emit(plan, OpKind::InstallRead, kP3H_S74LS374N_READ, 0x4100, 0x5FFF)?;
            }
            Kind::S74ls374NA => {
                // S74LS374NAPower: latch[1] = 3, the rest 0; NA Synco; hooks.
                lat_w(l, 0, 0);
                lat_w(l, 2, 0);
                lat_w(l, 3, 0);
                lat_w(l, 4, 0);
                lat_w(l, 1, 3);
                self.sync_na(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_S74LS374NA_WRITE, 0x4100, 0x7FFF)?;
            }
            Kind::S8259A | Kind::S8259B | Kind::S8259C | Kind::S8259D => {
                // S8259Reset: cmd = 0; latch[0..8] = 0; setchr8(0); Synco; hooks.
                wr(self.cmd, 0);
                for i in 0..8 {
                    lat_w(l, i, 0);
                }
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                self.sync_8259(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_S8259_WRITE, 0x4100, 0x7FFF)?;
            }
            Kind::Sa72008 | Kind::Sa72007 | Kind::Sa0161M | Kind::Sa009 => {
                // SAPower: latch[0] = 0; WSync(); hooks.
                lat_w(l, 0, 0);
                self.wsync(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_SA_WRITE, 0x4100, 0x5FFF)?;
            }
            Kind::Sa0037 | Kind::Sa0036 => {
                // SADPower: latch[0] = 0; WSync(); hooks.
                lat_w(l, 0, 0);
                self.wsync(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_SAD_WRITE, 0x8000, 0xFFFF)?;
            }
            Kind::Tcu01 => {
                // TCU01Power: latch[0] = 0; hooks; TCU01Synco().
                lat_w(l, 0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallWrite, kP3H_TCU01_WRITE, 0x4100, 0xFFFF)?;
                self.wsync(plan)?;
            }
            Kind::Tcu02 => {
                // TCU02Power: latch[0] = 0; hooks; TCU02Synco().
                lat_w(l, 0, 0);
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, kP3H_TCU02_READ, 0x4100, 0x4100)?;
                emit(plan, OpKind::InstallWrite, kP3H_TCU02_WRITE, 0x4100, 0xFFFF)?;
                self.wsync(plan)?;
            }
            Kind::Tca01 => {
                // TCA01Power: setprg16($8000, 0), setprg16($C000, 1),
                // setchr8(0), hooks.  No state cells, no restore hook.
                emit(plan, OpKind::SetPrg16, 0, 0x8000, 0)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, 1)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
                emit(plan, OpKind::InstallRead, kP3H_TCA01_READ, 0x4100, 0x5FFF)?;
            }
        }
        Ok(())
    }

    /// Legacy write handler of the selected face.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        // Legacy installs each face's write handler over a fixed window; a
        // write outside it never reaches the handler and has no effect.
        let in_window = match self.kind {
            Kind::S74ls374N
            | Kind::S74ls374NA
            | Kind::S8259A
            | Kind::S8259B
            | Kind::S8259C
            | Kind::S8259D => (0x4100..=0x7FFF).contains(&addr),
            Kind::Sa72008 | Kind::Sa72007 | Kind::Sa0161M | Kind::Sa009 => {
                (0x4100..=0x5FFF).contains(&addr)
            }
            Kind::Sa0037 | Kind::Sa0036 => (0x8000..=0xFFFF).contains(&addr),
            Kind::Tcu01 | Kind::Tcu02 => (0x4100..=0xFFFF).contains(&addr),
            Kind::Tca01 => false,
        };
        if !in_window {
            return Ok(());
        }
        let l = self.latch;
        match self.kind {
            Kind::S74ls374N => {
                // S74LS374NWrite: A &= 0x4101; $4100 sets cmd, else data switch.
                if (addr & 0x4101) == 0x4100 {
                    wr(self.cmd, val & 7);
                    return Ok(());
                }
                match self.cmd_val() {
                    2 => {
                        lat_w(l, 0, val & 1);
                        lat_w(l, 3, (val & 1) << 3);
                    }
                    4 => lat_w(l, 4, (val & 1) << 2),
                    5 => lat_w(l, 0, val & 7),
                    6 => lat_w(l, 1, val & 3),
                    7 => lat_w(l, 2, val >> 1),
                    _ => {}
                }
                self.sync_n(plan)?;
            }
            Kind::S74ls374NA => {
                // S74LS374NAWrite: A &= 0x4101; $4100 sets cmd, else data switch.
                if (addr & 0x4101) == 0x4100 {
                    wr(self.cmd, val & 7);
                    return Ok(());
                }
                match self.cmd_val() {
                    0 => {
                        lat_w(l, 0, 0);
                        lat_w(l, 1, 3);
                    }
                    2 => lat_w(l, 3, (val & 1) << 3),
                    4 => lat_w(l, 1, (lat_r(l, 1) & 6) | (val & 3)),
                    5 => lat_w(l, 0, val & 1),
                    6 => lat_w(
                        l,
                        1,
                        (lat_r(l, 1) & 1) | lat_r(l, 3) | ((val & 3) << 1),
                    ),
                    7 => lat_w(l, 2, val & 1),
                    _ => {}
                }
                self.sync_na(plan)?;
            }
            Kind::S8259A | Kind::S8259B | Kind::S8259C | Kind::S8259D => {
                // S8259Write: A &= 0x4101; $4100 sets cmd (full byte), else
                // latch[cmd & 7] = V; Synco.
                if (addr & 0x4101) == 0x4100 {
                    wr(self.cmd, val);
                    return Ok(());
                }
                let idx = (self.cmd_val() & 7) as usize;
                lat_w(l, idx, val);
                self.sync_8259(plan)?;
            }
            Kind::Sa72008 | Kind::Sa72007 | Kind::Sa0161M | Kind::Sa009 => {
                // SAWrite: latch only when (A & 0x100) != 0.
                if (addr & 0x100) != 0 {
                    lat_w(l, 0, val);
                    self.wsync(plan)?;
                }
            }
            Kind::Sa0037 | Kind::Sa0036 => {
                // SADWrite: always latches.
                lat_w(l, 0, val);
                self.wsync(plan)?;
            }
            Kind::Tcu01 => {
                // TCU01Write: latch when (A & 0x103) == 0x102.
                if (addr & 0x103) == 0x102 {
                    lat_w(l, 0, val);
                    self.wsync(plan)?;
                }
            }
            Kind::Tcu02 => {
                // TCU02Write: latch = V + 3 (uint8 wrap) on (A & 0x103) == 0x102.
                if (addr & 0x103) == 0x102 {
                    lat_w(l, 0, val.wrapping_add(3));
                    self.wsync(plan)?;
                }
            }
            Kind::Tca01 => {}
        }
        Ok(())
    }

    /// Legacy Reset() -- installed only on board 150.
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        if self.kind != Kind::S74ls374N {
            return Ok(());
        }
        // S74LS374NReset: dip ^= 1; latch[0..4] = 0; Synco.  cmd is untouched.
        wr(self.dip, rd(self.dip) ^ 1);
        let l = self.latch;
        for i in 0..5 {
            lat_w(l, i, 0);
        }
        self.sync_n(plan)
    }

    /// Legacy StateRestore() of the selected face (none on 143).
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            // 150 and 243 both install S74LS374NRestore -> the N Synco.
            Kind::S74ls374N | Kind::S74ls374NA => self.sync_n(plan),
            Kind::S8259A | Kind::S8259B | Kind::S8259C | Kind::S8259D => {
                self.sync_8259(plan)
            }
            Kind::Sa72008 | Kind::Sa72007 | Kind::Sa0161M | Kind::Sa009 | Kind::Sa0037
            | Kind::Sa0036 | Kind::Tcu01 | Kind::Tcu02 => self.wsync(plan),
            Kind::Tca01 => Ok(()),
        }
    }

    pub fn snapshot_into(&self, dst: &mut [u8]) -> Result<usize, MapperError> {
        if dst.len() < STATE_LEN {
            return Err(MapperError::BadState);
        }
        Ok(crate::state::encode_snapshot(
            self.spec.mapper_number,
            self.spec.mirror,
            self.spec.wram_size_hdr,
            self.spec.bat_wram_hdr,
            dst,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::MapperError;
    use crate::dispatch::MapperBoard;
    use crate::plan::{OpKind, Plan};
    use crate::state::encode_snapshot;

    const ALL_BOARDS: [u32; 15] = [
        133, 136, 137, 138, 139, 141, 143, 145, 146, 147, 148, 149, 150, 160, 243,
    ];

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 16,
            chr_banks_8k: 8,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 256,
            chr_kb: 8192,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn new_board(board: u32) -> H12 {
        H12::new(spec(board)).unwrap()
    }

    fn power(b: &mut H12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H12, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn reset(b: &mut H12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H12) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_exactly_the_fifteen_sachen_faces() {
        for b in ALL_BOARDS {
            assert!(owns_board(b), "board {b} must be owned by H12");
        }
        for b in [0u32, 132, 134, 135, 140, 142, 144, 151, 159, 161, 242, 244, 617] {
            assert!(!owns_board(b), "board {b} must not be owned by H12");
        }
        assert_eq!(kind_for(137).unwrap().s8259_type(), 3);
        assert_eq!(kind_for(138).unwrap().s8259_type(), 1);
        assert_eq!(kind_for(139).unwrap().s8259_type(), 2);
        assert_eq!(kind_for(141).unwrap().s8259_type(), 0);
        assert_eq!(H12::new(spec(134)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let one = |board: u32| {
            let b = new_board(board);
            assert_eq!(b.cells.len(), 1);
            assert_eq!(b.cells.tag_at(0), Some(&b"LATC\0"[..]));
            assert_eq!(b.cells.len_at(0), Some(1));
            assert!(!b.latch_ptr().is_null());
            assert!(b.cmd_ptr().is_null());
        };
        for board in [133u32, 136, 145, 146, 147, 148, 149, 160] {
            one(board);
        }
        for board in [137u32, 138, 139, 141] {
            let b = new_board(board);
            assert_eq!(b.cells.len(), 2);
            assert_eq!(b.cells.tag_at(0), Some(&b"LATC\0"[..]));
            assert_eq!(b.cells.len_at(0), Some(8));
            assert_eq!(b.cells.tag_at(1), Some(&b"CMD\0"[..]));
            assert_eq!(b.cells.len_at(1), Some(1));
            assert!(!b.cmd_ptr().is_null());
        }
        let b = new_board(150);
        assert_eq!(b.cells.len(), 3);
        assert_eq!(b.cells.tag_at(0), Some(&b"LATC\0"[..]));
        assert_eq!(b.cells.len_at(0), Some(5));
        assert_eq!(b.cells.tag_at(1), Some(&b"CMD\0"[..]));
        assert_eq!(b.cells.len_at(1), Some(1));
        assert_eq!(b.cells.tag_at(2), Some(&b"DIP\0"[..]));
        assert_eq!(b.cells.len_at(2), Some(1));
        assert!(!b.dip_ptr().is_null());
        let na = new_board(243);
        assert_eq!(na.cells.len(), 2);
        assert_eq!(na.cells.tag_at(0), Some(&b"LATC\0"[..]));
        assert_eq!(na.cells.len_at(0), Some(5));
        assert_eq!(na.cells.tag_at(1), Some(&b"CMD\0"[..]));
        let t = new_board(143);
        assert!(t.cells.is_empty());
        assert!(t.latch_ptr().is_null());
        // No face ever grows past the legacy chunk set.
        for board in ALL_BOARDS {
            assert!(new_board(board).cells.len() <= 3);
        }
    }

    #[test]
    fn begin_is_empty_on_every_face() {
        for board in ALL_BOARDS {
            let b = new_board(board);
            let mut plan = Plan::new();
            b.begin(&mut plan).unwrap();
            assert!(ops(&plan).is_empty(), "board {board} begin must be empty");
        }
    }

    #[test]
    fn power_sa_power_faces() {
        for board in [133u32, 145, 146, 160] {
            let mut b = new_board(board);
            assert_eq!(
                power(&mut b),
                vec![
                    (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                    (OpKind::SetChr8 as u8, 0, 0, 0),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, kP3H_SA_WRITE, 0x4100, 0x5FFF),
                ],
                "board {board}"
            );
        }
    }

    #[test]
    fn power_sad_power_faces() {
        for board in [148u32, 149] {
            let mut b = new_board(board);
            assert_eq!(
                power(&mut b),
                vec![
                    (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                    (OpKind::SetChr8 as u8, 0, 0, 0),
                    (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                    (OpKind::InstallWrite as u8, kP3H_SAD_WRITE, 0x8000, 0xFFFF),
                ],
                "board {board}"
            );
        }
    }

    #[test]
    fn power_tcu01_and_tcu02() {
        let mut a = new_board(147);
        assert_eq!(
            power(&mut a),
            vec![
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_TCU01_WRITE, 0x4100, 0x5FFF + 0xA000),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
        let mut b = new_board(136);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, kP3H_TCU02_READ, 0x4100, 0x4100),
                (OpKind::InstallWrite as u8, kP3H_TCU02_WRITE, 0x4100, 0xFFFF),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
            ]
        );
    }

    #[test]
    fn power_tca01() {
        let mut b = new_board(143);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallRead as u8, kP3H_TCA01_READ, 0x4100, 0x5FFF),
            ]
        );
        assert!(!Kind::Tca01.has_restore());
        assert!(!Kind::Tca01.has_reset());
    }

    #[test]
    fn power_150_and_243_use_their_own_synco() {
        let mut b = new_board(150);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_S74LS374N_WRITE, 0x4100, 0x7FFF),
                (OpKind::InstallRead as u8, kP3H_S74LS374N_READ, 0x4100, 0x5FFF),
            ]
        );
        assert_eq!(rd(b.dip_ptr()), 0);
        // 243: latch[1] = 3 -> NA Synco setchr8 over latch[1] only.
        let mut na = new_board(243);
        assert_eq!(
            power(&mut na),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 3),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_S74LS374NA_WRITE, 0x4100, 0x7FFF),
            ]
        );
        assert_eq!(lat_r(na.latch_ptr(), 1), 3);
        // Power leaves cmd untouched on both faces.
        write(&mut b, 0x4100, 0x07);
        write(&mut b, 0xF000, 0x00);
        power(&mut b);
        assert_eq!(rd(b.cmd_ptr()), 7);
        assert!(Kind::S74ls374N.has_reset());
        assert!(Kind::S74ls374NA.has_restore());
        assert!(!Kind::S74ls374NA.has_reset());
    }

    #[test]
    fn power_s8259_types_and_chr_ops() {
        // Type 1 (138): setchr2(0x800*x, 0) for all four x.
        let mut b = new_board(138);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr2 as u8, 0, 0x1000, 0),
                (OpKind::SetChr2 as u8, 0, 0x1800, 0),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_S8259_WRITE, 0x4100, 0x7FFF),
            ]
        );
        // Type 0 (141): bank = (bank << 1) | (x & 1) = x & 1.
        let mut a = new_board(141);
        let got = power(&mut a);
        assert_eq!(got[2], (OpKind::SetChr2 as u8, 0, 0x0000, 0));
        assert_eq!(got[3], (OpKind::SetChr2 as u8, 0, 0x0800, 1));
        assert_eq!(got[4], (OpKind::SetChr2 as u8, 0, 0x1000, 0));
        assert_eq!(got[5], (OpKind::SetChr2 as u8, 0, 0x1800, 1));
        // Type 2 (139): bank = (bank << 2) | (x & 3) = x.
        let mut c = new_board(139);
        let got = power(&mut c);
        assert_eq!(got[2], (OpKind::SetChr2 as u8, 0, 0x0000, 0));
        assert_eq!(got[5], (OpKind::SetChr2 as u8, 0, 0x1800, 3));
        // Type 3 (137): setchr1(0x400*x, 0) + setchr4(0x1000, ~0) per x.
        let mut d = new_board(137);
        assert_eq!(
            power(&mut d),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr1 as u8, 0, 0x0000, 0),
                (OpKind::SetChr4 as u8, 0, 0x1000, !0u32),
                (OpKind::SetChr1 as u8, 0, 0x0400, 0),
                (OpKind::SetChr4 as u8, 0, 0x1000, !0u32),
                (OpKind::SetChr1 as u8, 0, 0x0800, 0),
                (OpKind::SetChr4 as u8, 0, 0x1000, !0u32),
                (OpKind::SetChr1 as u8, 0, 0x0C00, 0),
                (OpKind::SetChr4 as u8, 0, 0x1000, !0u32),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_S8259_WRITE, 0x4100, 0x7FFF),
            ]
        );
        // UNIFchrrama != 0 skips the whole CHR loop.
        let mut u = H12::new(MapperSpec { unif_chrram: 1, ..spec(138) }).unwrap();
        assert_eq!(
            power(&mut u),
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_S8259_WRITE, 0x4100, 0x7FFF),
            ]
        );
    }

    #[test]
    fn s8259_write_cmd_alias_and_type3_chr_math() {
        let mut b = new_board(137);
        power(&mut b);
        // $4100 sets cmd; no sync (empty plan).
        assert!(write(&mut b, 0x4100, 0x00).is_empty());
        assert_eq!(rd(b.cmd_ptr()), 0);
        // cmd = 0, $4101 data -> latch[0] = 1, Synco.
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 0), 1);
        assert_eq!(got[1], (OpKind::SetChr1 as u8, 0, 0x0000, 1));
        // cmd via alias $4500 ($4500 & 0x4101 == 0x4100).
        assert!(write(&mut b, 0x4500, 0x01).is_empty());
        assert_eq!(rd(b.cmd_ptr()), 1);
        write(&mut b, 0x4101, 0x02);
        write(&mut b, 0x4100, 0x02);
        write(&mut b, 0x4101, 0x03);
        write(&mut b, 0x4100, 0x03);
        write(&mut b, 0x4101, 0x04);
        write(&mut b, 0x4100, 0x04);
        let got = write(&mut b, 0x4101, 0x05); // latch[4] = 5
        // type 3 banks for latch = [1,2,3,4,5,...]: 1, 0x12, 3, 0x14.
        assert_eq!(got[1], (OpKind::SetChr1 as u8, 0, 0x0000, 1));
        assert_eq!(got[3], (OpKind::SetChr1 as u8, 0, 0x0400, 0x12));
        assert_eq!(got[5], (OpKind::SetChr1 as u8, 0, 0x0800, 3));
        assert_eq!(got[7], (OpKind::SetChr1 as u8, 0, 0x0C00, 0x14));
        // latch[5] = 6 -> setprg32($8000, 6); latch[6] bit0 enters x=3 bank.
        write(&mut b, 0x4100, 0x05);
        let got = write(&mut b, 0x4101, 0x06);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 6));
        write(&mut b, 0x4100, 0x06);
        let got = write(&mut b, 0x4101, 0x01); // latch[6] = 1
        // x=3 bank = 4 | ((latch4 & 4) << 2)=0x10 | ((latch6 & 1) << 3)=8 -> 0x1C
        assert_eq!(got[7], (OpKind::SetChr1 as u8, 0, 0x0C00, 0x1C));
        // Mirror from latch[7]: 2 -> >>1 = 1 -> MI_H; odd -> MI_V;
        // 4 -> >>1 = 2 -> setmirrorw(0,1,1,1); 6 -> >>1 = 3 -> MI_0;
        // 8 -> >>1 = 4 -> &3 = 0 -> MI_V.
        write(&mut b, 0x4100, 0x07);
        assert_eq!(
            write(&mut b, 0x4101, 0x02).last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_H, 0))
        );
        assert_eq!(
            write(&mut b, 0x4101, 0x01).last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_V, 0))
        );
        assert_eq!(
            write(&mut b, 0x4101, 0x04).last().copied(),
            Some((
                OpKind::SetMirrorW as u8,
                0,
                0 | (1u32 << 8) | (1u32 << 16) | (1u32 << 24),
                0
            ))
        );
        assert_eq!(
            write(&mut b, 0x4101, 0x06).last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_0, 0))
        );
        assert_eq!(
            write(&mut b, 0x4101, 0x08).last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_V, 0))
        );
        assert_eq!(
            write(&mut b, 0x4101, 0x03).last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_V, 0))
        );
        // Outside the handler window this entry point returns empty.
        assert!(write(&mut b, 0x40FF, 0x99).is_empty());
        assert!(write(&mut b, 0x8000, 0x99).is_empty());
        // cmd is the full byte; latch index is cmd & 7.
        write(&mut b, 0x4100, 0xFF);
        write(&mut b, 0x4101, 0xAA);
        assert_eq!(lat_r(b.latch_ptr(), 7), 0xAA);
    }

    #[test]
    fn sa_write_gate_and_wsync_values() {
        // 133 SA72008: latch on (A & 0x100) != 0; prg32 (v>>2)&1, chr8 v&3.
        let mut b = new_board(133);
        power(&mut b);
        assert!(write(&mut b, 0x4200, 0xFF).is_empty());
        let got = write(&mut b, 0x4100, 0x07);
        assert_eq!(lat_r(b.latch_ptr(), 0), 7);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 3));
        // 145 SA72007: prg32 = 0, chr8 = v >> 7.
        let mut b = new_board(145);
        power(&mut b);
        let got = write(&mut b, 0x4100, 0x80);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 1));
        // 160 SA009: prg32 = 0, chr8 = v & 1.
        let mut b = new_board(160);
        power(&mut b);
        let got = write(&mut b, 0x4100, 0x07);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 1));
        // 146 SA0161M: prg32 (v>>3)&1, chr8 v&7.
        let mut b = new_board(146);
        power(&mut b);
        let got = write(&mut b, 0x4100, 0x24);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, (0x24u32 >> 3) & 1));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0x24 & 7));
        // 148 SA0037: SADWrite always latches on $8000-$FFFF.
        let mut b = new_board(148);
        power(&mut b);
        let got = write(&mut b, 0x8000, 0x08);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0x08);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert!(write(&mut b, 0x7FFF, 0xFF).is_empty());
        // 149 SA0036: prg32 = 0, chr8 = v >> 7.
        let mut b = new_board(149);
        power(&mut b);
        let got = write(&mut b, 0xFFFF, 0x80);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 1));
    }

    #[test]
    fn tcu01_and_tcu02_write_logic() {
        // 147 TCU01: (A & 0x103) == 0x102; prg32 = ((v&0x80)>>6)|((v>>2)&1),
        // chr8 = (v>>3)&0xF.
        let mut a = new_board(147);
        power(&mut a);
        assert!(write(&mut a, 0x4100, 0x80).is_empty());
        assert!(write(&mut a, 0x4103, 0x00).is_empty());
        assert!(write(&mut a, 0x8002, 0x80).is_empty());
        let got = write(&mut a, 0x4102, 0x80);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 2));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        let got = write(&mut a, 0x4102, 0x24);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 4));
        let got = write(&mut a, 0x8102, 0x24);
        assert_eq!(lat_r(a.latch_ptr(), 0), 0x24);
        assert_eq!(got.len(), 2);
        // 136 TCU02: latch = V + 3 (uint8 wrap); prg32 = 0; chr8 = latch & 3.
        let mut b = new_board(136);
        power(&mut b);
        assert!(write(&mut b, 0x4100, 0x10).is_empty());
        let got = write(&mut b, 0x4102, 0x00);
        assert_eq!(lat_r(b.latch_ptr(), 0), 3);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 3));
        let got = write(&mut b, 0x4102, 0x3C);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0x3F);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0x3F & 3));
        let got = write(&mut b, 0x4102, 0xFE);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0x01);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 1));
        let got = write(&mut b, 0x4102, 0xFF);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0x02);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 2));
        assert!(write(&mut b, 0x4103, 0x00).is_empty());
        assert!(write(&mut b, 0x8002, 0x00).is_empty());
        let got = write(&mut b, 0x4302, 0x05);
        assert_eq!(lat_r(b.latch_ptr(), 0), 8);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        let got = write(&mut b, 0x8102, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 0), 4);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert!(write(&mut b, 0x4000, 0x00).is_empty());
    }

    #[test]
    fn s74ls374n_write_and_reset() {
        let mut b = new_board(150);
        power(&mut b);
        // $4100 sets cmd = V & 7 with no sync.
        assert!(write(&mut b, 0x4100, 0x02).is_empty());
        assert_eq!(rd(b.cmd_ptr()), 2);
        // cmd 2: latch[0] = V & 1, latch[3] = (V & 1) << 3.
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 0), 1);
        assert_eq!(lat_r(b.latch_ptr(), 3), 8);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 8),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
            ]
        );
        write(&mut b, 0x4101, 0xFE);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0);
        assert_eq!(lat_r(b.latch_ptr(), 3), 0);
        // cmd 4: latch[4] = (V & 1) << 2 -> Chr8 over latch[1]|latch[3]|latch[4].
        write(&mut b, 0x4100, 0x04);
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 4), 4);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 4));
        write(&mut b, 0x4101, 0x00);
        // cmd 5: latch[0] = V & 7 -> prg32.
        write(&mut b, 0x4100, 0x05);
        let got = write(&mut b, 0x4101, 0x07);
        assert_eq!(lat_r(b.latch_ptr(), 0), 7);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 7));
        write(&mut b, 0x4101, 0xFE);
        assert_eq!(lat_r(b.latch_ptr(), 0), 6);
        // cmd 6: latch[1] = V & 3 -> chr8 over latch[1] alone.
        write(&mut b, 0x4100, 0x06);
        let got = write(&mut b, 0x4101, 0x02);
        assert_eq!(lat_r(b.latch_ptr(), 1), 2);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 2));
        let got = write(&mut b, 0x4101, 0xFF);
        assert_eq!(lat_r(b.latch_ptr(), 1), 3);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 3));
        // cmd 7: latch[2] = V >> 1 -> S74LS374MSync(latch[2]).
        write(&mut b, 0x4100, 0x07);
        let got = write(&mut b, 0x4101, 0x02); // latch[2] = 1 -> MI_H
        assert_eq!(lat_r(b.latch_ptr(), 2), 1);
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, MIRROR_H, 0));
        let got = write(&mut b, 0x4101, 0x06); // latch[2] = 3 -> MI_0
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, MIRROR_0, 0));
        let got = write(&mut b, 0x4101, 0x04); // latch[2] = 2 -> setmirrorw
        assert_eq!(
            got[2],
            (OpKind::SetMirrorW as u8, 0, 0x01010100, 0)
        );
        let got = write(&mut b, 0x4101, 0x00); // latch[2] = 0 -> MI_V
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, MIRROR_V, 0));
        // cmd 1 / cmd 3 have no data case: sync still runs.
        write(&mut b, 0x4100, 0x01);
        let got = write(&mut b, 0x4101, 0x55);
        assert_eq!(got.len(), 3);
        write(&mut b, 0x4100, 0x03);
        assert_eq!(write(&mut b, 0x4101, 0x55).len(), 3);
        // Alias $4500 hits the cmd branch; $5000 / $7FFF are data.
        assert!(write(&mut b, 0x4500, 0x06).is_empty());
        assert_eq!(rd(b.cmd_ptr()), 6);
        let got = write(&mut b, 0x5000, 0x04);
        assert_eq!(lat_r(b.latch_ptr(), 1), 0);
        assert_eq!(got.len(), 3);
        assert!(write(&mut b, 0x40FF, 0x99).is_empty());
        assert!(write(&mut b, 0x8000, 0x99).is_empty());
        // Reset: dip ^= 1; latch[0..4] = 0; cmd untouched; Synco.
        write(&mut b, 0x4100, 0x06); // cmd = 6
        let got = reset(&mut b);
        assert_eq!(rd(b.dip_ptr()), 1);
        assert_eq!(rd(b.cmd_ptr()), 6);
        for i in 0..5 {
            assert_eq!(lat_r(b.latch_ptr(), i), 0);
        }
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
            ]
        );
        let _ = reset(&mut b);
        assert_eq!(rd(b.dip_ptr()), 0);
    }

    #[test]
    fn s74ls374na_write_logic_and_resync_quirk() {
        let mut b = new_board(243);
        power(&mut b);
        assert!(write(&mut b, 0x4100, 0x00).is_empty());
        // case 0: latch[0] = 0; latch[1] = 3.
        write(&mut b, 0x4100, 0x00);
        let got = write(&mut b, 0x4101, 0x00);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0);
        assert_eq!(lat_r(b.latch_ptr(), 1), 3);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 3));
        // case 2: latch[3] = (V & 1) << 3; NA synco ignores latch[3].
        write(&mut b, 0x4100, 0x02);
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 3), 8);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 3));
        // case 4: latch[1] = (latch[1] & 6) | (V & 3).
        write(&mut b, 0x4100, 0x04);
        let got = write(&mut b, 0x4101, 0x02);
        assert_eq!(lat_r(b.latch_ptr(), 1), 2);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 2));
        write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 1), 3);
        // case 5: latch[0] = V & 1.
        write(&mut b, 0x4100, 0x05);
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 0), 1);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        let got = write(&mut b, 0x4101, 0xFE);
        assert_eq!(lat_r(b.latch_ptr(), 0), 0);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
        // case 6: latch[1] = (latch[1] & 1) | latch[3] | ((V & 3) << 1).
        // current latch[1]=3 (bit0=1), latch[3]=8.
        write(&mut b, 0x4100, 0x06);
        let got = write(&mut b, 0x4101, 0x01); // 1 | 8 | 2 = 0x0B
        assert_eq!(lat_r(b.latch_ptr(), 1), 0x0B);
        assert_eq!(got[1], (OpKind::SetChr8 as u8, 0, 0, 0x0B));
        // case 7: latch[2] = V & 1.
        write(&mut b, 0x4100, 0x07);
        let got = write(&mut b, 0x4101, 0x00);
        assert_eq!(lat_r(b.latch_ptr(), 2), 0);
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, MIRROR_V, 0));
        let got = write(&mut b, 0x4101, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 2), 1);
        assert_eq!(got[2], (OpKind::SetMirror as u8, 0, MIRROR_H, 0));
        // Alias $4500 is cmd; $5000 data.
        assert!(write(&mut b, 0x4500, 0x05).is_empty());
        assert_eq!(rd(b.cmd_ptr()), 5);
        let got = write(&mut b, 0x5000, 0x01);
        assert_eq!(lat_r(b.latch_ptr(), 0), 1);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
        assert!(write(&mut b, 0x40FF, 0x99).is_empty());
        assert!(write(&mut b, 0x8000, 0x99).is_empty());
        // Reset is not installed on 243: empty plan, state untouched.
        assert!(reset(&mut b).is_empty());
        assert_eq!(lat_r(b.latch_ptr(), 0), 1);
        // Clear latch[1]'s bit 3 first (case 4: latch[1] = (latch[1] & 6) |
        // (V & 3)) so the N Synco's latch[3] contribution is observable:
        // latch[1] = 2, latch[3] = 8, latch[4] = 0.
        write(&mut b, 0x4100, 0x04);
        write(&mut b, 0x4101, 0x00);
        assert_eq!(lat_r(b.latch_ptr(), 1), 2);
        // Restore uses the N Synco: latch[1] | latch[3] | latch[4] = 2 | 8 | 0.
        let got = resync(&b);
        assert_eq!(
            got,
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 0x02 | 8),
                (OpKind::SetMirror as u8, 0, MIRROR_H, 0),
            ]
        );
    }

    #[test]
    fn resync_per_face_and_uninstalled_reset() {
        // 150 restore = N Synco.
        let mut b = new_board(150);
        power(&mut b);
        write(&mut b, 0x4100, 0x06);
        write(&mut b, 0x4101, 0x02);
        write(&mut b, 0x4100, 0x07);
        write(&mut b, 0x4101, 0x02); // latch[2] = 1 -> H
        assert_eq!(
            resync(&b),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 2),
                (OpKind::SetMirror as u8, 0, MIRROR_H, 0),
            ]
        );
        // 137 restore = S8259Synco (type 3).
        let mut s = new_board(137);
        power(&mut s);
        write(&mut s, 0x4100, 0x05);
        write(&mut s, 0x4101, 0x03); // latch[5] = 3 -> prg32 3
        let got = resync(&s);
        assert_eq!(got[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 3));
        assert_eq!(got[1], (OpKind::SetChr1 as u8, 0, 0x0000, 0));
        assert_eq!(
            got.last().copied(),
            Some((OpKind::SetMirror as u8, 0, MIRROR_V, 0))
        );
        // 133 restore = WSync.
        let mut a = new_board(133);
        power(&mut a);
        write(&mut a, 0x4100, 0x07);
        assert_eq!(
            resync(&a),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 3),
            ]
        );
        // 147 TCU01 restore = TCU01Synco.
        let mut t = new_board(147);
        power(&mut t);
        write(&mut t, 0x4102, 0x24);
        assert_eq!(
            resync(&t),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 1),
                (OpKind::SetChr8 as u8, 0, 0, 4),
            ]
        );
        // 136 TCU02 restore = TCU02Synco.
        let mut u = new_board(136);
        power(&mut u);
        write(&mut u, 0x4102, 0x00); // latch = 3
        assert_eq!(
            resync(&u),
            vec![
                (OpKind::SetPrg32 as u8, 0, 0x8000, 0),
                (OpKind::SetChr8 as u8, 0, 0, 3),
            ]
        );
        // 143 has no restore hook: empty plan.
        let v = new_board(143);
        assert!(resync(&v).is_empty());
        // Reset is installed on 150 only: every other face returns an empty plan
        // without touching its cells.
        for board in ALL_BOARDS {
            if board == 150 {
                continue;
            }
            let mut b = new_board(board);
            assert!(reset(&mut b).is_empty(), "board {board} must not reset");
        }
        assert!(Kind::Sa72008.has_restore());
        assert!(Kind::Sa0037.has_restore());
        assert!(Kind::S74ls374N.has_restore());
    }

    #[test]
    fn write_into_on_tca01_is_always_empty() {
        let mut t = new_board(143);
        power(&mut t);
        for (a, v) in [(0x8000u32, 0x12u8), (0x4100, 0x34), (0x6000, 0x56)] {
            assert!(write(&mut t, a, v).is_empty());
        }
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        for board in ALL_BOARDS {
            let b = new_board(board);
            let mut snap = [0u8; 16];
            assert_eq!(b.snapshot_into(&mut snap).unwrap(), 16);
            let mut want = [0u8; 16];
            encode_snapshot(board, 0, 0, 0, &mut want);
            assert_eq!(snap, want, "board {board}");
            let mut small = [0u8; 15];
            assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
        }
    }
}
