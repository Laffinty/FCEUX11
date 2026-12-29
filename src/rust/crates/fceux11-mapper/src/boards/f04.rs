//! Mapper family origF04 (current generator F03) on the Rust backend
//! (P3 batch 2 worker D).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md.
//! Legacy sources (all UNIF-only, board codes 625..=629):
//!   `ks7016.cpp`, `ks7031.cpp`, `ks7057.cpp`, `le05.cpp`, `t-262.cpp`.
//!
//! Each board has its own ex-state cells in legacy StateRegs order, its own
//! Sync() plan, its own write branch and (where legacy installs one) its own
//! Reset() thunk.  KS7031 / KS7057 / LE05 map PRG in 2 KiB pages through the
//! additive `SetPrg2r` op (kind 27, chip 0 for the plain `setprg2` calls).
//! KS7057 / LE05 do not install `GameStateRestore` in legacy, and KS7016 /
//! KS7031 / LE05 install no `info->Reset`; the C++ bridge mirrors that.
//!
//! All boards share the 16-byte StrategyA snapshot body (mapper_number,
//! mirror, wram, battery wram), spelled through `encode_snapshot` like the
//! other post-P3 families.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    OpKind, Plan, PlanOp, HANDLER_CART_BR,
    HANDLER_P3_F04_KS7016_WRITE, HANDLER_P3_F04_KS7031_WRITE,
    HANDLER_P3_F04_KS7057_WRITE, HANDLER_P3_F04_LE05_WRITE,
    HANDLER_P3_F04_T262_WRITE,
};
use crate::state_cells::StateCells;

/// UNIF sentinel board codes reserved by the batch-2 baseline.
pub const BOARD_KS7016: u32 = 625;
pub const BOARD_KS7031: u32 = 626;
pub const BOARD_KS7057: u32 = 627;
pub const BOARD_LE05: u32 = 628;
pub const BOARD_T262: u32 = 629;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// `MI_V` (setmirror(1)): vertical mirroring.
const MIRROR_V: u32 = 1;

/// Which board of the family this context is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Ks7016,
    Ks7031,
    Ks7057,
    Le05,
    T262,
}

impl Kind {
    pub fn board_code(self) -> u32 {
        match self {
            Kind::Ks7016 => BOARD_KS7016,
            Kind::Ks7031 => BOARD_KS7031,
            Kind::Ks7057 => BOARD_KS7057,
            Kind::Le05 => BOARD_LE05,
            Kind::T262 => BOARD_T262,
        }
    }

    /// Whether legacy `*_Init` sets `info->Reset`.
    pub fn has_reset(self) -> bool {
        matches!(self, Kind::Ks7057 | Kind::T262)
    }

    /// Whether legacy `*_Init` installs `GameStateRestore`.
    pub fn has_restore(self) -> bool {
        matches!(self, Kind::Ks7016 | Kind::Ks7031 | Kind::T262)
    }
}

pub fn kind_for(board: u32) -> Option<Kind> {
    match board {
        BOARD_KS7016 => Some(Kind::Ks7016),
        BOARD_KS7031 => Some(Kind::Ks7031),
        BOARD_KS7057 => Some(Kind::Ks7057),
        BOARD_LE05 => Some(Kind::Le05),
        BOARD_T262 => Some(Kind::T262),
        _ => None,
    }
}

pub fn owns_board(board: u32) -> bool {
    kind_for(board).is_some()
}

fn cell_defs(kind: Kind) -> &'static [(&'static [u8], usize)] {
    match kind {
        Kind::Ks7016 => &[(b"PREG\0", 1)],
        Kind::Ks7031 => &[(b"REGS\0", 4)],
        Kind::Ks7057 => &[(b"PRG\0", 8), (b"MIRR\0", 1)],
        Kind::Le05 => &[(b"CHR\0", 1)],
        Kind::T262 => &[
            (b"BANK\0", 1),
            (b"BASE\0", 1),
            (b"LOCK\0", 1),
            (b"MIRR\0", 1),
            (b"MODE\0", 1),
        ],
    }
}

#[inline]
fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// origF04 family state machine: one board selected by `spec.board`.
pub struct F04 {
    spec: MapperSpec,
    kind: Kind,
    cells: StateCells,
    ptrs: [*mut u8; 8],
    cell_lens: [usize; 8],
}

impl F04 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        let kind = kind_for(spec.board).ok_or(MapperError::BadSpec)?;
        let defs = cell_defs(kind);
        if defs.is_empty() || defs.len() > 8 {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        let mut ptrs = [core::ptr::null_mut(); 8];
        let mut cell_lens = [0usize; 8];
        for (i, (tag, len)) in defs.iter().enumerate() {
            let ptr = cells.add(tag, *len).map_err(|_| MapperError::BadSpec)?;
            ptrs[i] = ptr;
            cell_lens[i] = *len;
        }
        Ok(Self {
            spec,
            kind,
            cells,
            ptrs,
            cell_lens,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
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

    #[inline]
    fn rd(&self, cell: usize, off: usize) -> u8 {
        debug_assert!(self.cell_lens[cell] > off);
        // SAFETY: the pointer is a cell owned by this F04 and the offset is
        // within the cell length (checked in debug builds).
        unsafe { *self.ptrs[cell].add(off) }
    }

    #[inline]
    fn wr(&self, cell: usize, off: usize, v: u8) {
        debug_assert!(self.cell_lens[cell] > off);
        // SAFETY: same as rd().
        unsafe { *self.ptrs[cell].add(off) = v; }
    }

    // ---------------------------------------------------------------------
    // Legacy Sync() per board
    // ---------------------------------------------------------------------

    fn sync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        match self.kind {
            Kind::Ks7016 => {
                emit(plan, OpKind::SetPrg8, 0, 0x6000, self.rd(0, 0) as u32)?;
                emit(plan, OpKind::SetPrg8, 0, 0x8000, 0xC)?;
                emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xD)?;
                emit(plan, OpKind::SetPrg8, 0, 0xC000, 0xE)?;
                emit(plan, OpKind::SetPrg8, 0, 0xE000, 0xF)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            Kind::Ks7031 => {
                for i in 0..4usize {
                    emit(
                        plan,
                        OpKind::SetPrg2r,
                        0,
                        0x6000 + ((i as u32) << 11),
                        self.rd(0, i) as u32,
                    )?;
                }
                for i in 0..16usize {
                    emit(
                        plan,
                        OpKind::SetPrg2r,
                        0,
                        0x8000 + ((i as u32) << 11),
                        (15 - i) as u32,
                    )?;
                }
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
            }
            Kind::Ks7057 => {
                const ADDRS: [u32; 8] = [
                    0x6000, 0x6800, 0x7000, 0x7800, 0x8000, 0x8800, 0x9000, 0x9800,
                ];
                // Legacy maps reg[4..8] to $6000-$7800 then reg[0..4] to
                // $8000-$9800.
                const REGS: [usize; 8] = [4, 5, 6, 7, 0, 1, 2, 3];
                for i in 0..8usize {
                    emit(plan, OpKind::SetPrg2r, 0, ADDRS[i], self.rd(0, REGS[i]) as u32)?;
                }
                emit(plan, OpKind::SetPrg8, 0, 0xA000, 0xD)?;
                emit(plan, OpKind::SetPrg16, 0, 0xC000, 7)?;
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(plan, OpKind::SetMirror, 0, self.rd(1, 0) as u32, 0)?;
            }
            Kind::Le05 => {
                for addr in [0xE000u32, 0xE800, 0xF000, 0xF800] {
                    emit(plan, OpKind::SetPrg2r, 0, addr, 0)?;
                }
                emit(plan, OpKind::SetPrg8r, 1, 0x6000, 3)?;
                emit(plan, OpKind::SetPrg8r, 1, 0x8000, 0)?;
                emit(plan, OpKind::SetPrg8r, 1, 0xA000, 1)?;
                emit(plan, OpKind::SetPrg8r, 1, 0xC000, 2)?;
                emit(plan, OpKind::SetChr8, 0, 0, (self.rd(0, 0) & 1) as u32)?;
                emit(plan, OpKind::SetMirror, 0, MIRROR_V, 0)?;
            }
            Kind::T262 => {
                let bank = self.rd(0, 0);
                let base = self.rd(1, 0);
                let mode = self.rd(4, 0);
                let mirr = self.rd(3, 0);
                emit(plan, OpKind::SetChr8, 0, 0, 0)?;
                emit(plan, OpKind::SetPrg16, 0, 0x8000, (base | bank) as u32)?;
                emit(
                    plan,
                    OpKind::SetPrg16,
                    0,
                    0xC000,
                    (base | if mode != 0 { bank } else { 7 }) as u32,
                )?;
                emit(plan, OpKind::SetMirror, 0, mirr as u32, 0)?;
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Power / write / reset / resync
    // ---------------------------------------------------------------------

    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::Ks7016 => {
                self.wr(0, 0, 8);
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F04_KS7016_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Ks7031 => {
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F04_KS7031_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Ks7057 => {
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F04_KS7057_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::Le05 => {
                self.sync_into(plan)?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F04_LE05_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
            }
            Kind::T262 => {
                self.wr(2, 0, 0); // lock
                self.wr(0, 0, 0); // bank
                self.wr(1, 0, 0); // base
                self.wr(4, 0, 0); // mode
                self.sync_into(plan)?;
                emit(
                    plan,
                    OpKind::InstallWrite,
                    HANDLER_P3_F04_T262_WRITE,
                    0x8000,
                    0xFFFF,
                )?;
                emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
            }
        }
        Ok(())
    }

    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::Ks7016 => {
                let mask = (addr & 0x30) as u16;
                match addr & 0xD943 {
                    0xD943 => {
                        if mask == 0x30 {
                            self.wr(0, 0, 8 | 3);
                        } else {
                            self.wr(0, 0, ((addr >> 2) & 0xF) as u8);
                        }
                        self.sync_into(plan)?;
                    }
                    0xD903 => {
                        if mask == 0x30 {
                            self.wr(0, 0, (8 | ((addr >> 2) & 3)) as u8);
                        } else {
                            self.wr(0, 0, 8 | 3);
                        }
                        self.sync_into(plan)?;
                    }
                    _ => {}
                }
            }
            Kind::Ks7031 => {
                let idx = ((addr >> 11) & 3) as usize;
                self.wr(0, idx, val);
                self.sync_into(plan)?;
            }
            Kind::Ks7057 => match addr & 0xF003 {
                0x8000..=0x8003 | 0x9000..=0x9003 => {
                    self.wr(1, 0, val & 1);
                    self.sync_into(plan)?;
                }
                0xB000 => {
                    self.wr(0, 0, (self.rd(0, 0) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xB001 => {
                    self.wr(0, 0, (self.rd(0, 0) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xB002 => {
                    self.wr(0, 1, (self.rd(0, 1) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xB003 => {
                    self.wr(0, 1, (self.rd(0, 1) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xC000 => {
                    self.wr(0, 2, (self.rd(0, 2) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xC001 => {
                    self.wr(0, 2, (self.rd(0, 2) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xC002 => {
                    self.wr(0, 3, (self.rd(0, 3) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xC003 => {
                    self.wr(0, 3, (self.rd(0, 3) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xD000 => {
                    self.wr(0, 4, (self.rd(0, 4) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xD001 => {
                    self.wr(0, 4, (self.rd(0, 4) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xD002 => {
                    self.wr(0, 5, (self.rd(0, 5) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xD003 => {
                    self.wr(0, 5, (self.rd(0, 5) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xE000 => {
                    self.wr(0, 6, (self.rd(0, 6) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xE001 => {
                    self.wr(0, 6, (self.rd(0, 6) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                0xE002 => {
                    self.wr(0, 7, (self.rd(0, 7) & 0xF0) | (val & 0x0F));
                    self.sync_into(plan)?;
                }
                0xE003 => {
                    self.wr(0, 7, (self.rd(0, 7) & 0x0F) | (val << 4));
                    self.sync_into(plan)?;
                }
                _ => {}
            },
            Kind::Le05 => {
                self.wr(0, 0, val);
                self.sync_into(plan)?;
            }
            Kind::T262 => {
                if self.rd(2, 0) == 0 {
                    self.wr(1, 0, (((addr & 0x60) >> 2) | ((addr & 0x100) >> 3)) as u8);
                    self.wr(4, 0, (addr & 0x80) as u8);
                    self.wr(3, 0, (((addr & 2) >> 1) ^ 1) as u8);
                    self.wr(2, 0, ((addr & 0x2000) >> 13) as u8);
                }
                self.wr(0, 0, (val & 7) as u8);
                self.sync_into(plan)?;
            }
        }
        Ok(())
    }

    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        match self.kind {
            Kind::Ks7016 | Kind::Ks7031 | Kind::Le05 => {
                // Legacy Init installs no Reset for these boards.
            }
            Kind::Ks7057 => {
                self.sync_into(plan)?;
            }
            Kind::T262 => {
                self.wr(2, 0, 0); // lock
                self.wr(0, 0, 0); // bank
                self.wr(1, 0, 0); // base
                self.wr(4, 0, 0); // mode
                self.sync_into(plan)?;
            }
        }
        Ok(())
    }

    /// Legacy StateRestore(): Sync() only.
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync_into(plan)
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
    use crate::plan::{OpKind, Plan};

    fn spec(board: u32) -> MapperSpec {
        MapperSpec {
            board,
            mapper_number: board,
            prg_banks_16k: 8,
            chr_banks_8k: 8,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 0,
            chr_kb: 0,
            wram_kb: 0,
            unif_chrram: 0,
            split_prg_chip: 0,
            split_chr_chip: 0,
            _pad2: 0,
        }
    }

    fn board(code: u32) -> F04 {
        F04::new(spec(code)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
    }

    fn power(b: &mut F04) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut F04, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn reset(b: &mut F04) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &F04) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_the_five_orig_f04_sentinel_codes() {
        for code in 625..=629u32 {
            assert!(owns_board(code), "board {code} must be owned by F04");
        }
        for code in [0u32, 1, 222, 471, 617, 624, 630] {
            assert!(!owns_board(code), "board {code} must not be owned by F04");
        }
        assert_eq!(kind_for(625), Some(Kind::Ks7016));
        assert_eq!(kind_for(629), Some(Kind::T262));
        let expected_reset = [627u32, 629];
        let expected_restore = [625u32, 626, 629];
        for code in 625..=629u32 {
            assert_eq!(
                kind_for(code).unwrap().has_reset(),
                expected_reset.contains(&code),
                "reset flag for board {code}"
            );
            assert_eq!(
                kind_for(code).unwrap().has_restore(),
                expected_restore.contains(&code),
                "restore flag for board {code}"
            );
        }
    }

    #[test]
    fn unknown_board_is_a_bad_spec() {
        assert_eq!(F04::new(spec(624)).err(), Some(MapperError::BadSpec));
        assert_eq!(F04::new(spec(630)).err(), Some(MapperError::BadSpec));
        assert_eq!(F04::new(spec(222)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_are_the_legacy_state_regs_order_for_all_five_boards() {
        let cases: [(u32, &[(&[u8], u32)]); 5] = [
            (625, &[(b"PREG\0", 1)]),
            (626, &[(b"REGS\0", 4)]),
            (627, &[(b"PRG\0", 8), (b"MIRR\0", 1)]),
            (628, &[(b"CHR\0", 1)]),
            (
                629,
                &[
                    (b"BANK\0", 1),
                    (b"BASE\0", 1),
                    (b"LOCK\0", 1),
                    (b"MIRR\0", 1),
                    (b"MODE\0", 1),
                ],
            ),
        ];
        for (code, expect) in cases {
            let b = board(code);
            let cells = &b.cells;
            assert_eq!(cells.len(), expect.len(), "board {code} cell count");
            for (i, (tag, len)) in expect.iter().enumerate() {
                assert_eq!(cells.tag_at(i), Some(*tag), "board {code} tag {i}");
                assert_eq!(cells.len_at(i), Some(*len), "board {code} len {i}");
                assert_eq!(cells.capacity_at(i), Some(*len), "board {code} cap {i}");
            }
        }
    }

    #[test]
    fn ks7016_power_write_and_reset() {
        let mut b = board(625);
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg8 as u8, 0, 0x6000, 8),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0xC),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD),
                (OpKind::SetPrg8 as u8, 0, 0xC000, 0xE),
                (OpKind::SetPrg8 as u8, 0, 0xE000, 0xF),
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
                (OpKind::InstallWrite as u8, HANDLER_P3_F04_KS7016_WRITE, 0x8000, 0xFFFF),
            ]
        );
        assert_eq!(b.rd(0, 0), 8);
        // $D973: A & 0xD943 == 0xD943, mask (0x30) == 0x30 -> preg = 8|3.
        let got = write(&mut b, 0xD973, 0x00);
        assert_eq!(b.rd(0, 0), 0x0B);
        assert_eq!(got.len(), 6);
        assert_eq!(got[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x0B));
        // $D947: A & 0xD943 == 0xD943, mask 0 -> preg = (A>>2)&0xF.
        // 0xD947 >> 2 = 0x3651; & 0xF = 1.
        write(&mut b, 0xD947, 0x00);
        assert_eq!(b.rd(0, 0), 1);
        // $D903: mask 0 -> preg = 8|3.
        write(&mut b, 0xD903, 0x00);
        assert_eq!(b.rd(0, 0), 0x0B);
        // $D933: mask 0x30 -> preg = 8 | ((A>>2)&3) = 8 | (0x364C & 3) = 8 | 0.
        write(&mut b, 0xD933, 0x00);
        assert_eq!(b.rd(0, 0), 8);
        // Other address: no Sync, empty plan, preg untouched.
        assert!(write(&mut b, 0x8000, 0x55).is_empty());
        assert_eq!(b.rd(0, 0), 8);
        // No legacy Reset.
        assert!(reset(&mut b).is_empty());
        assert_eq!(b.rd(0, 0), 8);
        assert_eq!(resync(&b).len(), 6);
    }

    #[test]
    fn ks7031_power_write_and_sync() {
        let mut b = board(626);
        let p = power(&mut b);
        assert_eq!(p.len(), 4 + 16 + 1 + 2);
        assert_eq!(p[0], (OpKind::SetPrg2r as u8, 0, 0x6000, 0));
        assert_eq!(p[3], (OpKind::SetPrg2r as u8, 0, 0x7800, 0));
        assert_eq!(p[4], (OpKind::SetPrg2r as u8, 0, 0x8000, 15));
        assert_eq!(p[19], (OpKind::SetPrg2r as u8, 0, 0xF800, 0));
        assert_eq!(p[20], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[21], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(
            p[22],
            (OpKind::InstallWrite as u8, HANDLER_P3_F04_KS7031_WRITE, 0x8000, 0xFFFF)
        );
        // Write selects reg[(A>>11)&3]; $8000 -> index 0.
        let got = write(&mut b, 0x8000, 0x07);
        assert_eq!(b.rd(0, 0), 7);
        assert_eq!(got[0], (OpKind::SetPrg2r as u8, 0, 0x6000, 7));
        // $9000 -> (0x9000>>11)&3 = 2.
        write(&mut b, 0x9000, 0x09);
        assert_eq!(b.rd(0, 2), 9);
        // $F800 -> 31 & 3 = 3.
        write(&mut b, 0xF800, 0x0B);
        assert_eq!(b.rd(0, 3), 0x0B);
        assert!(reset(&mut b).is_empty());
        assert_eq!(resync(&b).len(), 21);
    }

    #[test]
    fn ks7057_power_write_reset_and_sync() {
        let mut b = board(627);
        let p = power(&mut b);
        assert_eq!(p.len(), 12 + 2);
        assert_eq!(p[0], (OpKind::SetPrg2r as u8, 0, 0x6000, 0));
        assert_eq!(p[7], (OpKind::SetPrg2r as u8, 0, 0x9800, 0));
        assert_eq!(p[8], (OpKind::SetPrg8 as u8, 0, 0xA000, 0xD));
        assert_eq!(p[9], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[10], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[11], (OpKind::SetMirror as u8, 0, 0, 0));
        // Mirror write: $8000 matches -> mirror = V & 1.
        let got = write(&mut b, 0x8000, 0x03);
        assert_eq!(b.rd(1, 0), 1);
        assert_eq!(got[11], (OpKind::SetMirror as u8, 0, 1, 0));
        // $B000 low nibble of reg[0], $B001 high nibble.  Sync maps reg[0]
        // to $8000 (op 4) and reg[4] to $6000 (op 0).
        let got = write(&mut b, 0xB000, 0x05);
        assert_eq!(b.rd(0, 0), 0x05);
        assert_eq!(got[4], (OpKind::SetPrg2r as u8, 0, 0x8000, 0x05));
        let got = write(&mut b, 0xB001, 0x03);
        assert_eq!(b.rd(0, 0), 0x35);
        assert_eq!(got[4], (OpKind::SetPrg2r as u8, 0, 0x8000, 0x35));
        // $C002 / $C003 -> reg[3] -> $9800 (op 7).
        write(&mut b, 0xC002, 0x01);
        let got = write(&mut b, 0xC003, 0x02);
        assert_eq!(b.rd(0, 3), 0x21);
        assert_eq!(got[7], (OpKind::SetPrg2r as u8, 0, 0x9800, 0x21));
        // $D000 / $D001 -> reg[4] -> $6000 (op 0); $E002 / $E003 -> reg[7] -> $7800 (op 3).
        write(&mut b, 0xD000, 0x0A);
        let got = write(&mut b, 0xD001, 0x04);
        assert_eq!(b.rd(0, 4), 0x4A);
        assert_eq!(got[0], (OpKind::SetPrg2r as u8, 0, 0x6000, 0x4A));
        write(&mut b, 0xE002, 0x0F);
        let got = write(&mut b, 0xE003, 0x0F);
        assert_eq!(b.rd(0, 7), 0xFF);
        assert_eq!(got[3], (OpKind::SetPrg2r as u8, 0, 0x7800, 0xFF));
        // Unmatched address: empty plan, no Sync.
        assert!(write(&mut b, 0xA000, 0x77).is_empty());
        // Reset: Sync only (state preserved).
        let r = reset(&mut b);
        assert_eq!(r.len(), 12);
        assert_eq!(b.rd(0, 0), 0x35);
        assert_eq!(r[11], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(resync(&b), r);
    }

    #[test]
    fn le05_power_write_and_sync() {
        let mut b = board(628);
        let p = power(&mut b);
        assert_eq!(p.len(), 10 + 2);
        assert_eq!(p[0], (OpKind::SetPrg2r as u8, 0, 0xE000, 0));
        assert_eq!(p[3], (OpKind::SetPrg2r as u8, 0, 0xF800, 0));
        assert_eq!(p[4], (OpKind::SetPrg8r as u8, 1, 0x6000, 3));
        assert_eq!(p[7], (OpKind::SetPrg8r as u8, 1, 0xC000, 2));
        assert_eq!(p[8], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[9], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(p[10], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF));
        assert_eq!(
            p[11],
            (OpKind::InstallWrite as u8, HANDLER_P3_F04_LE05_WRITE, 0x8000, 0xFFFF)
        );
        // Write latches chr = V; Sync uses chr & 1.
        let got = write(&mut b, 0x8000, 0x03);
        assert_eq!(b.rd(0, 0), 3);
        assert_eq!(got[8], (OpKind::SetChr8 as u8, 0, 0, 1));
        assert_eq!(got.len(), 10);
        let got = write(&mut b, 0xFFFF, 0x02);
        assert_eq!(got[8], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert!(reset(&mut b).is_empty());
        assert_eq!(resync(&b).len(), 10);
    }

    #[test]
    fn t262_power_write_reset_and_sync() {
        let mut b = board(629);
        let p = power(&mut b);
        assert_eq!(p.len(), 6);
        assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0));
        assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
        assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
        assert_eq!(
            p[4],
            (OpKind::InstallWrite as u8, HANDLER_P3_F04_T262_WRITE, 0x8000, 0xFFFF)
        );
        assert_eq!(p[5], (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0x8000 + 0x7FFF));
        // Unlocked write at $A3A2 with V=5:
        // base = ((0x20)>>2) | ((0x100)>>3) = 8 | 0x20 = 0x28
        // mode = 0x80; mirr = ((2)>>1)^1 = 0; lock = (0x2000)>>13 = 1
        let got = write(&mut b, 0xA3A2, 0x05);
        assert_eq!(b.rd(0, 0), 5); // bank
        assert_eq!(b.rd(1, 0), 0x28); // base
        assert_eq!(b.rd(2, 0), 1); // lock
        assert_eq!(b.rd(3, 0), 0); // mirr
        assert_eq!(b.rd(4, 0), 0x80); // mode
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr8 as u8, 0, 0, 0),
                (OpKind::SetPrg16 as u8, 0, 0x8000, 0x28 | 5),
                (OpKind::SetPrg16 as u8, 0, 0xC000, 0x28 | 5),
                (OpKind::SetMirror as u8, 0, 0, 0),
            ]
        );
        // Locked write: base/mode/mirr/lock held, bank updates, Sync.
        let got = write(&mut b, 0x8000, 0x02);
        assert_eq!(b.rd(0, 0), 2);
        assert_eq!(b.rd(1, 0), 0x28);
        assert_eq!(b.rd(2, 0), 1);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x28 | 2));
        // Reset clears lock/bank/base/mode (mirr untouched), Sync.
        let r = reset(&mut b);
        assert_eq!(r.len(), 4);
        assert_eq!((b.rd(0, 0), b.rd(1, 0), b.rd(2, 0), b.rd(4, 0)), (0, 0, 0, 0));
        assert_eq!(b.rd(3, 0), 0);
        assert_eq!(r[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        // Mode 0 (bit 7 clear): $C000 fixed to 7 even with bank set.
        let got = write(&mut b, 0x8000, 0x06);
        assert_eq!(got[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 6));
        assert_eq!(got[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 7));
        // mirr cell: write with bit 1 clear -> mirr = 1.
        let got = write(&mut b, 0x8000, 0x01);
        assert_eq!(b.rd(3, 0), 1);
        assert_eq!(got[3], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(resync(&b).len(), 4);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut s = spec(625);
        s.mirror = 1;
        s.wram_size_hdr = 128;
        s.bat_wram_hdr = 8192;
        let b = F04::new(s).unwrap();
        let mut dst = [0xAAu8; STATE_LEN];
        let n = b.snapshot_into(&mut dst).unwrap();
        assert_eq!(n, STATE_LEN);
        assert_eq!(&dst[0..4], &625u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &128u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());

        let mut short = [0xAAu8; 8];
        assert_eq!(b.snapshot_into(&mut short).err(), Some(MapperError::BadState));
        assert_eq!(short, [0xAAu8; 8]);
    }
}
