//! Mapper family origH11 (board 68, Sunsoft Mapper #4) on the Rust backend
//! (P3 batch 3 worker D).
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-P3-3B-迁移派活基线-2027-01-01.md.
//! Legacy source: `src/boards/68.cpp` (iNES 68; UNIF `NTBROM` maps to the same
//! `Mapper68_Init` symbol).
//!
//! * cells in legacy AddExState order: `WRAM` (8192), `NT1`, `NT2`, `MIRR`,
//!   `PRG`, `KGME`, `CNT` (4 bytes, little-endian u32), `CHR` (4) -- 8 cells.
//! * Init calls `SetupCartPRGMapping(0x10, WRAM, 8192, 1)` (begin() op 22,
//!   memory source = cell 0).
//! * Power: prg_reg = kogame = 0, Sync(), M68NTfix(), then the ten legacy
//!   handler windows and `FCEU_CheatAddRAM(8, 0x6000, WRAM)`.
//!   Sync(): setchr2(0x0000/0x0800/0x1000/0x1800, chr_reg[0..3]),
//!   setprg8r(0x10, 0x6000, 0), setprg16r(split ? kogame : 0, 0x8000, prg_reg),
//!   setprg16(0xC000, ~0).
//! * M68NTfix(): when `unif_chrram == 0 && (mirr & 0x10) != 0` each nametable
//!   page is remapped into CHR chip 0 at `((nt | 128) & (chr_kb - 1)) << 10`
//!   (op 10 SetNtaMem with source MEM_CHR0 and ram = false, which also clears
//!   the page's PPUNTARAM bit -- legacy sets PPUNTARAM = 0); otherwise
//!   setmirror(MI_V/H/0/1) for mirr & 3 == 0/1/2/3.
//! * writes: $6000 M68WriteLo (V == 0 clears CNT and re-syncs PRG; the C++
//!   thunk then calls CartBW), $8000-$BFFF M68WriteCHR (chr_reg[(A>>12)&3]=V,
//!   Sync), $C000-$CFFF NT1, $D000-$DFFF NT2, $E000-$EFFF MIRR (each stores and
//!   re-runs M68NTfix), $F000-$FFFF M68WriteROM (prg_reg = V&7,
//!   kogame = ((V>>3)&1)^1, Sync).
//! * M68Read ($8000-$BFFF): while (kogame & 8) == 0 increments CNT; at 1784
//!   it emits setprg16r(0, 0x8000, prg_reg) (chip literal 0) and the C++ thunk
//!   returns CartBR(A).
//! * resync (GameStateRestore): Sync() + M68NTfix().
//! * no legacy Reset; snapshot is the 16-byte StrategyA body.

#![allow(non_upper_case_globals)]

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
    mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW, MEM_CHR0, MEM_WRAM,
};
use crate::state_cells::StateCells;

/// iNES board 68.
pub const BOARD_M68: u32 = 68;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy `WRAMSIZE = 8192`.
pub const WRAM_LEN: usize = 8192;

/// PRG chip the 68 WRAM is mapped on (legacy `SetupCartPRGMapping(0x10, ...)`).
pub const CHIP_WRAM: u8 = 0x10;

/// `setmirror` argument constants (cart.h MI_* values).
pub const MIRROR_H: u32 = 0;
pub const MIRROR_V: u32 = 1;
pub const MIRROR_0: u32 = 2;
pub const MIRROR_1: u32 = 3;

/// Number of ex-state chunks: WRAM, NT1, NT2, MIRR, PRG, KGME, CNT, CHR.
pub const CELL_COUNT_M68: usize = 8;

// Handler ids.  The names and values are mirrored verbatim in
// src/mapper_p3h_rust.cpp (cross-language lock test in lib.rs).
/// M68Read ($8000-$BFFF read thunk).
pub const kP3H_M68_READ: u8 = 232;
/// M68WriteLo ($6000 write; the C++ thunk forwards to Rust and calls CartBW).
pub const kP3H_M68_WRITE_LO: u8 = 232;
/// M68WriteCHR ($8000-$BFFF).
pub const kP3H_M68_WRITE_CHR: u8 = 233;
/// M68WriteNT1 ($C000-$CFFF).
pub const kP3H_M68_WRITE_NT1: u8 = 234;
/// M68WriteNT2 ($D000-$DFFF).
pub const kP3H_M68_WRITE_NT2: u8 = 235;
/// M68WriteMIR ($E000-$EFFF).
pub const kP3H_M68_WRITE_MIR: u8 = 236;
/// M68WriteROM ($F000-$FFFF).
pub const kP3H_M68_WRITE_ROM: u8 = 237;

/// Whether the ABI spec's board belongs to the H11 family (mapper 68 only).
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M68
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer here comes from a StateCells buffer owned by the
    // same H11 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe { *p = v; }
}

#[inline]
fn rd_at(p: *mut u8, idx: usize) -> u8 {
    // SAFETY: idx is bounded by the cell length at every call site.
    unsafe { *p.add(idx) }
}

#[inline]
fn wr_at(p: *mut u8, idx: usize, v: u8) {
    // SAFETY: same as rd_at().
    unsafe { *p.add(idx) = v; }
}

#[inline]
fn rd_u32_le(p: *mut u8) -> u32 {
    // SAFETY: the CNT cell is 4 bytes long.
    unsafe {
        u32::from_le_bytes([*p, *p.add(1), *p.add(2), *p.add(3)])
    }
}

#[inline]
fn wr_u32_le(p: *mut u8, v: u32) {
    let b = v.to_le_bytes();
    // SAFETY: the CNT cell is 4 bytes long.
    unsafe {
        *p = b[0];
        *p.add(1) = b[1];
        *p.add(2) = b[2];
        *p.add(3) = b[3];
    }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family origH11 state machine (board 68).
pub struct H11 {
    spec: MapperSpec,
    cells: StateCells,
    wram: *mut u8,
    nt1: *mut u8,
    nt2: *mut u8,
    mirr: *mut u8,
    prg_reg: *mut u8,
    kogame: *mut u8,
    cnt: *mut u8,
    chr: *mut u8,
}

impl H11 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then
        // AddExState(&StateRegs, ...) -> NT1, NT2, MIRR, PRG, KGME, CNT, CHR.
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let nt1 = add_cell(&mut cells, b"NT1\0", 1)?;
        let nt2 = add_cell(&mut cells, b"NT2\0", 1)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        let prg_reg = add_cell(&mut cells, b"PRG\0", 1)?;
        let kogame = add_cell(&mut cells, b"KGME\0", 1)?;
        let cnt = add_cell(&mut cells, b"CNT\0", 4)?;
        let chr = add_cell(&mut cells, b"CHR\0", 4)?;
        Ok(Self {
            spec,
            cells,
            wram,
            nt1,
            nt2,
            mirr,
            prg_reg,
            kogame,
            cnt,
            chr,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn board(&self) -> u32 {
        self.spec.board
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    /// Stable address of the WRAM cell (bridge fill / tests).
    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    /// Legacy Sync() chip select: `(prg_ptr[1]) ? kogame : 0`.
    fn prg_chip(&self) -> u8 {
        if self.spec.split_prg_chip != 0 {
            rd(self.kogame)
        } else {
            0
        }
    }

    /// Legacy Sync() of 68.cpp.
    fn sync_plan(&self, plan: &mut Plan) -> Result<(), MapperError> {
        emit(plan, OpKind::SetChr2, 0, 0x0000, rd_at(self.chr, 0) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, rd_at(self.chr, 1) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x1000, rd_at(self.chr, 2) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x1800, rd_at(self.chr, 3) as u32)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        emit(
            plan,
            OpKind::SetPrg16r,
            self.prg_chip(),
            0x8000,
            rd(self.prg_reg) as u32,
        )?;
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        Ok(())
    }

    /// Legacy M68NTfix() of 68.cpp.
    fn ntfix_plan(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let mirr = rd(self.mirr);
        if self.spec.unif_chrram == 0 && (mirr & 0x10) != 0 {
            // Legacy: PPUNTARAM = 0; each used nametable page is pointed into
            // CHR chip 0 at ((nt | 128) & CHRmask1[0]) << 10.
            let mask: u32 = if self.spec.chr_kb == 0 {
                0
            } else {
                self.spec.chr_kb - 1
            };
            let nt1 = (((rd(self.nt1) | 128) as u32) & mask) << 10;
            let nt2 = (((rd(self.nt2) | 128) as u32) & mask) << 10;
            let pages: [u32; 4] = match mirr & 3 {
                0 => [nt1, nt2, nt1, nt2],
                1 => [nt1, nt1, nt2, nt2],
                2 => [nt1, nt1, nt1, nt1],
                _ => [nt2, nt2, nt2, nt2],
            };
            for (page, off) in pages.iter().enumerate() {
                plan.push(PlanOp::set_nta_mem(
                    MEM_CHR0,
                    *off,
                    false,
                    page as u32,
                ))?;
            }
            return Ok(());
        }
        let mode = match mirr & 3 {
            0 => MIRROR_V,
            1 => MIRROR_H,
            2 => MIRROR_0,
            _ => MIRROR_1,
        };
        emit(plan, OpKind::SetMirror, 0, mode, 0)?;
        Ok(())
    }

    /// Legacy Init: SetupCartPRGMapping(0x10, WRAM, 8192, 1).
    pub fn begin(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        plan.push(PlanOp::setup_prg_mapping(
            CHIP_WRAM,
            mem_cell(0),
            WRAM_LEN as u32,
            true,
        ))?;
        Ok(())
    }

    /// Legacy M68Power().
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        wr(self.prg_reg, 0);
        wr(self.kogame, 0);
        self.sync_plan(plan)?;
        self.ntfix_plan(plan)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallRead, kP3H_M68_READ, 0x8000, 0xBFFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0xC000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_CHR, 0x8000, 0xBFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_NT1, 0xC000, 0xCFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_NT2, 0xD000, 0xDFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_MIR, 0xE000, 0xEFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_ROM, 0xF000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, kP3H_M68_WRITE_LO, 0x6000, 0x6000)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6001, 0x7FFF)?;
        plan.push(PlanOp::cheat_ram(
            mem_cell(0),
            0,
            (WRAM_LEN >> 10) as u32,
            0x6000,
        ))?;
        Ok(())
    }

    /// Legacy write handlers.  $6000 is M68WriteLo (the C++ thunk calls
    /// CartBW after the plan); $6001-$7FFF is handlership id 0 (CartBW) and
    /// never reaches this entry point.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr {
            0x6000 => {
                if val == 0 {
                    wr_u32_le(self.cnt, 0);
                    let chip = self.prg_chip();
                    emit(plan, OpKind::SetPrg16r, chip, 0x8000, rd(self.prg_reg) as u32)?;
                }
            }
            0x8000..=0xBFFF => {
                let idx = ((addr >> 12) & 3) as usize;
                wr_at(self.chr, idx, val);
                self.sync_plan(plan)?;
            }
            0xC000..=0xCFFF => {
                wr(self.nt1, val);
                self.ntfix_plan(plan)?;
            }
            0xD000..=0xDFFF => {
                wr(self.nt2, val);
                self.ntfix_plan(plan)?;
            }
            0xE000..=0xEFFF => {
                wr(self.mirr, val);
                self.ntfix_plan(plan)?;
            }
            0xF000..=0xFFFF => {
                wr(self.prg_reg, val & 7);
                wr(self.kogame, ((val >> 3) & 1) ^ 1);
                self.sync_plan(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Legacy M68Read ($8000-$BFFF).  The C++ thunk returns CartBR(A).
    pub fn read_into(
        &mut self,
        _addr: u32,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        if (rd(self.kogame) & 8) == 0 {
            let next = rd_u32_le(self.cnt).wrapping_add(1);
            wr_u32_le(self.cnt, next);
            if next == 1784 {
                // Legacy: setprg16r(0, 0x8000, prg_reg) -- chip literal 0.
                emit(plan, OpKind::SetPrg16r, 0, 0x8000, rd(self.prg_reg) as u32)?;
            }
        }
        Ok(())
    }

    /// Legacy StateRestore: Sync() + M68NTfix().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync_plan(plan)?;
        self.ntfix_plan(plan)
    }

    /// No legacy Reset hook is installed by Mapper68_Init.
    pub fn reset_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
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

    fn spec() -> MapperSpec {
        MapperSpec {
            board: BOARD_M68,
            mapper_number: 68,
            prg_banks_16k: 16,
            chr_banks_8k: 16,
            mirror: 0,
            battery: 0,
            ines2: 0,
            submapper: 0,
            _pad: 0,
            wram_size_hdr: 0,
            bat_wram_hdr: 0,
            crc32: 0,
            prg_kb: 128,
            chr_kb: 2048,
            wram_kb: 8,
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

    fn power(b: &mut H11) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H11, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn read(b: &mut H11, addr: u32) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.read_into(addr, 0, &mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_68() {
        assert!(owns_board(68));
        for board in [0u32, 67, 69, 133, 243, 617] {
            assert!(!owns_board(board), "board {board} must not be owned by H11");
        }
        assert_eq!(H11::new(MapperSpec { board: 67, ..spec() }).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b = H11::new(spec()).unwrap();
        assert_eq!(b.cells.len(), CELL_COUNT_M68);
        let want: [(&[u8], usize); 8] = [
            (b"WRAM\0", 8192),
            (b"NT1\0", 1),
            (b"NT2\0", 1),
            (b"MIRR\0", 1),
            (b"PRG\0", 1),
            (b"KGME\0", 1),
            (b"CNT\0", 4),
            (b"CHR\0", 4),
        ];
        for (i, (tag, len)) in want.iter().enumerate() {
            assert_eq!(b.cells.tag_at(i), Some(*tag), "cell {i} tag");
            assert_eq!(b.cells.len_at(i), Some(*len as u32), "cell {i} len");
        }
        assert!(!b.wram_ptr().is_null());
    }

    #[test]
    fn begin_maps_the_wram_chip() {
        let b = H11::new(spec()).unwrap();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                WRAM_LEN as u32 | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_emits_sync_ntfix_windows_and_cheat_ram() {
        let mut b = H11::new(spec()).unwrap();
        let got = power(&mut b);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr2 as u8, 0, 0x1000, 0),
                (OpKind::SetChr2 as u8, 0, 0x1800, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg16r as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (OpKind::SetMirror as u8, 0, MIRROR_V, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallRead as u8, kP3H_M68_READ, 0x8000, 0xBFFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0xC000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_CHR, 0x8000, 0xBFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_NT1, 0xC000, 0xCFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_NT2, 0xD000, 0xDFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_MIR, 0xE000, 0xEFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_ROM, 0xF000, 0xFFFF),
                (OpKind::InstallWrite as u8, kP3H_M68_WRITE_LO, 0x6000, 0x6000),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6001, 0x7FFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
            ]
        );
        // power zeroes prg_reg / kogame regardless of the prior values
        write(&mut b, 0xF000, 0x7B);
        power(&mut b);
        assert_eq!(rd(b.prg_reg), 0);
        assert_eq!(rd(b.kogame), 0);
    }

    #[test]
    fn chr_nametable_writes_and_sync() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        // $8000 -> chr_reg[0], then Sync() reads all four regs.
        let got = write(&mut b, 0x8000, 0x12);
        assert_eq!(rd_at(b.chr, 0), 0x12);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr2 as u8, 0, 0x0000, 0x12),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr2 as u8, 0, 0x1000, 0),
                (OpKind::SetChr2 as u8, 0, 0x1800, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg16r as u8, 0, 0x8000, 0),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
            ]
        );
        // $9000 -> chr_reg[1], $A000 -> chr_reg[2], $B000 -> chr_reg[3];
        // aliases use (A >> 12) & 3.
        write(&mut b, 0x9000, 0x34);
        write(&mut b, 0xA000, 0x56);
        assert_eq!(write(&mut b, 0xBFFF, 0x78)[3], (OpKind::SetChr2 as u8, 0, 0x1800, 0x78));
        assert_eq!(write(&mut b, 0x8FFF, 0x0F)[0], (OpKind::SetChr2 as u8, 0, 0x0000, 0x0F));
        // NT writes store and re-run M68NTfix (mirr = 0 -> SetMirror(MI_V)).
        let got = write(&mut b, 0xC000, 0x05);
        assert_eq!(rd(b.nt1), 0x05);
        assert_eq!(got, vec![(OpKind::SetMirror as u8, 0, MIRROR_V, 0)]);
        let got = write(&mut b, 0xD000, 0x02);
        assert_eq!(rd(b.nt2), 0x02);
        assert_eq!(got, vec![(OpKind::SetMirror as u8, 0, MIRROR_V, 0)]);
        // MIRR plain cases: 0 -> MI_V, 1 -> MI_H, 2 -> MI_0, 3 -> MI_1.
        assert_eq!(write(&mut b, 0xE000, 0x00), vec![(OpKind::SetMirror as u8, 0, MIRROR_V, 0)]);
        assert_eq!(write(&mut b, 0xE000, 0x01), vec![(OpKind::SetMirror as u8, 0, MIRROR_H, 0)]);
        assert_eq!(write(&mut b, 0xE000, 0x02), vec![(OpKind::SetMirror as u8, 0, MIRROR_0, 0)]);
        assert_eq!(write(&mut b, 0xE000, 0x03), vec![(OpKind::SetMirror as u8, 0, MIRROR_1, 0)]);
    }

    #[test]
    fn mirr_bit4_maps_nametables_into_chr() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        write(&mut b, 0xC000, 0x06); // nt1 = 6
        write(&mut b, 0xD000, 0x03); // nt2 = 3
        // 2 MiB CHR -> chr_kb 2048 -> mask 0x7FF: bank = (nt | 128) & mask.
        // nt1 -> 0x86, nt2 -> 0x83.
        let nta = |off: u32, page: u32| (OpKind::SetNtaMem as u8, MEM_CHR0, off, page | 0);
        let got = write(&mut b, 0xE000, 0x10);
        assert_eq!(rd(b.mirr), 0x10);
        assert_eq!(
            got,
            vec![
                nta(0x86 << 10, 0),
                nta(0x83 << 10, 1),
                nta(0x86 << 10, 2),
                nta(0x83 << 10, 3),
            ]
        );
        let got = write(&mut b, 0xE000, 0x11);
        assert_eq!(
            got,
            vec![
                nta(0x86 << 10, 0),
                nta(0x86 << 10, 1),
                nta(0x83 << 10, 2),
                nta(0x83 << 10, 3),
            ]
        );
        let got = write(&mut b, 0xE000, 0x12);
        assert_eq!(
            got,
            vec![
                nta(0x86 << 10, 0),
                nta(0x86 << 10, 1),
                nta(0x86 << 10, 2),
                nta(0x86 << 10, 3),
            ]
        );
        let got = write(&mut b, 0xE000, 0x13);
        assert_eq!(
            got,
            vec![
                nta(0x83 << 10, 0),
                nta(0x83 << 10, 1),
                nta(0x83 << 10, 2),
                nta(0x83 << 10, 3),
            ]
        );
        // bit4 unset -> ordinary mirror case 0 = MI_V.
        assert_eq!(
            write(&mut b, 0xE000, 0x20),
            vec![(OpKind::SetMirror as u8, 0, MIRROR_V, 0)]
        );
        // UNIFchrrama != 0 disables the CHR nametable branch even with bit4.
        let mut u = H11::new(MapperSpec { unif_chrram: 1, ..spec() }).unwrap();
        power(&mut u);
        write(&mut u, 0xC000, 0x06);
        assert_eq!(
            write(&mut u, 0xE000, 0x10),
            vec![(OpKind::SetMirror as u8, 0, MIRROR_V, 0)]
        );
        // chr_kb == 0 clamps the mask to 0 -> all offsets 0.
        let mut z = H11::new(MapperSpec { chr_kb: 0, ..spec() }).unwrap();
        power(&mut z);
        write(&mut z, 0xC000, 0x06);
        assert_eq!(
            write(&mut z, 0xE000, 0x12),
            vec![
                nta(0, 0),
                nta(0, 1),
                nta(0, 2),
                nta(0, 3),
            ]
        );
    }

    #[test]
    fn rom_write_sets_prg_and_kogame_and_split_chip() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        let got = write(&mut b, 0xF000, 0x03); // prg_reg = 3, kogame = ((3>>3)&1)^1 = 1
        assert_eq!((rd(b.prg_reg), rd(b.kogame)), (3, 1));
        assert_eq!(got[5], (OpKind::SetPrg16r as u8, 0, 0x8000, 3));
        assert_eq!(got.len(), 7);
        let got = write(&mut b, 0xF000, 0x7B); // prg_reg = 3, kogame = 0
        assert_eq!((rd(b.prg_reg), rd(b.kogame)), (3, 0));
        assert_eq!(got[5], (OpKind::SetPrg16r as u8, 0, 0x8000, 3));
        // with prg_ptr[1] present (split_prg_chip != 0) Sync uses kogame as
        // the chip for $8000 only; the $C000 setprg16 stays chip 0.
        let mut s = H11::new(MapperSpec { split_prg_chip: 1, ..spec() }).unwrap();
        power(&mut s);
        let got = write(&mut s, 0xF000, 0x03); // kogame = 1
        assert_eq!(got[5], (OpKind::SetPrg16r as u8, 1, 0x8000, 3));
        let got = write(&mut s, 0xF000, 0x0B); // prg_reg = 3, kogame = 0
        assert_eq!(got[5], (OpKind::SetPrg16r as u8, 0, 0x8000, 3));
    }

    #[test]
    fn write_lo_only_resyncs_on_zero() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        write(&mut b, 0xF000, 0x01); // prg_reg = 1, kogame = 1
        // Non-zero V: no plan (the C++ thunk still calls CartBW).
        assert!(write(&mut b, 0x6000, 0x01).is_empty());
        assert_eq!(rd(b.prg_reg), 1);
        // Zero V clears CNT and re-syncs PRG on the selected chip.
        wr_u32_le(b.cnt, 1234);
        let got = write(&mut b, 0x6000, 0x00);
        assert_eq!(rd_u32_le(b.cnt), 0);
        assert_eq!(got, vec![(OpKind::SetPrg16r as u8, 0, 0x8000, 1)]);
    }

    #[test]
    fn read_counts_and_resyncs_at_1784() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        write(&mut b, 0xF000, 0x01); // prg_reg = 1, kogame = 1 (bit3 clear)
        assert!(read(&mut b, 0x8000).is_empty());
        assert_eq!(rd_u32_le(b.cnt), 1);
        assert!(read(&mut b, 0x8000).is_empty());
        assert_eq!(rd_u32_le(b.cnt), 2);
        for _ in 3..=1783 {
            assert!(read(&mut b, 0x8000).is_empty());
        }
        assert_eq!(rd_u32_le(b.cnt), 1783);
        let got = read(&mut b, 0x8000);
        assert_eq!(rd_u32_le(b.cnt), 1784);
        // Legacy setprg16r(0, 0x8000, prg_reg) uses chip 0 regardless of
        // split_prg_chip / kogame.
        assert_eq!(got, vec![(OpKind::SetPrg16r as u8, 0, 0x8000, 1)]);
        // 1785 wraps past the resync point with an empty plan.
        assert!(read(&mut b, 0x8000).is_empty());
        assert_eq!(rd_u32_le(b.cnt), 1785);
        // kogame bit3 set: no counting at all.
        write(&mut b, 0x6000, 0x00);
        wr(b.kogame, 0x08);
        assert!(read(&mut b, 0x8000).is_empty());
        assert_eq!(rd_u32_le(b.cnt), 0);
    }

    #[test]
    fn resync_replays_sync_and_ntfix_and_reset_is_empty() {
        let mut b = H11::new(spec()).unwrap();
        power(&mut b);
        write(&mut b, 0xF000, 0x05); // prg_reg = 5, kogame = 1
        write(&mut b, 0xC000, 0x06);
        write(&mut b, 0xD000, 0x03);
        write(&mut b, 0xE000, 0x12);
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        let got = ops(&plan);
        assert_eq!(
            got,
            vec![
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr2 as u8, 0, 0x1000, 0),
                (OpKind::SetChr2 as u8, 0, 0x1800, 0),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::SetPrg16r as u8, 0, 0x8000, 5),
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (OpKind::SetNtaMem as u8, MEM_CHR0, 0x86 << 10, 0),
                (OpKind::SetNtaMem as u8, MEM_CHR0, 0x86 << 10, 1),
                (OpKind::SetNtaMem as u8, MEM_CHR0, 0x86 << 10, 2),
                (OpKind::SetNtaMem as u8, MEM_CHR0, 0x86 << 10, 3),
            ]
        );
        let mut plan = Plan::new();
        plan.len = 3;
        MapperBoard::reset(&mut b, &mut plan).unwrap();
        assert_eq!(plan.len, 0);
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let b = H11::new(spec()).unwrap();
        let mut snap = [0u8; 16];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), 16);
        let mut want = [0u8; 16];
        encode_snapshot(68, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        let mut small = [0u8; 15];
        assert_eq!(b.snapshot_into(&mut small).err(), Some(MapperError::BadState));
    }
}
