//! Mapper family H05 (origH05; current generator family F27, no hooks) on the
//! Rust backend (P3 batch 3 worker B).
//!
//! Legacy source: `src/boards/112.cpp` (iNES 112).  Cells in legacy
//! StateRegs order: `WRAM` (8192), `CMD` (1), `MIRR` (1), `BANK` (1),
//! `REGS` (8).  Init registers `SetupCartPRGMapping(0x10, WRAM, 8192, 1)`
//! (begin(), op 22).  There is no Reset and no HBlank hook; `Close` is a
//! no-op in the bridge.
//!
//! * Power: bank = 0 (cmd / mirror / regs are NOT cleared, matching the legacy
//!   file statics: a fresh Rust context starts zeroed), setprg16($C000, ~0),
//!   setprg8r(0x10, $6000, 0), then the six windows: CartBR at $8000-$FFFF,
//!   the write handler at $8000-$FFFF and at $4020-$5FFF (same handler id,
//!   two windows), CartBR at $6000-$7FFF, CartBW at $6000-$7FFF, and the cheat
//!   RAM range (8 pages at $6000).  Power does NOT call Sync().
//! * Write: exact addresses only (`M112Write`):
//!     $E000: mirror = V & 1; Sync();
//!     $8000: cmd = V & 7; (no Sync)
//!     $A000: reg[cmd] = V; Sync();
//!     $C000: bank = V; Sync();
//!     anything else: nothing.
//! * Sync(): setmirror(mirror ^ 1), setprg8($8000, reg[0]),
//!   setprg8($A000, reg[1]), setchr2($0000, reg[2] >> 1),
//!   setchr2($0800, reg[3] >> 1), and the four 1 KiB CHR pages:
//!     $1000: ((bank & 0x10) << 4) | reg[4]
//!     $1400: ((bank & 0x20) << 3) | reg[5]
//!     $1800: ((bank & 0x40) << 2) | reg[6]
//!     $1C00: ((bank & 0x80) << 1) | reg[7]
//! * resync (GameStateRestore): Sync().
//!
//! Handler ids (bridge-local `constexpr uint32_t`, same name here):
//!   239 P3F_M112_WRITE

use crate::core::{MapperError, MapperSpec};
use crate::plan::{mem_cell, OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_CART_BW};
use crate::state_cells::StateCells;

/// iNES board 112.
pub const BOARD_M112: u32 = 112;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// Legacy WRAMSIZE.
pub const WRAM_LEN: usize = 8192;

/// PRG chip the WRAM is mapped on (legacy chip 0x10).
pub const CHIP_WRAM: u8 = 0x10;

/// Bridge-local handler id (must equal the `constexpr uint32_t` value in
/// src/mapper_p3f_rust.cpp; the cross-language lock test pins the pair).
pub const P3F_M112_WRITE: u8 = 239;

/// Whether the ABI spec's board belongs to the H05 family.
pub fn owns_board(board: u32) -> bool {
    board == BOARD_M112
}

#[inline]
fn rd(p: *mut u8) -> u8 {
    // SAFETY: every pointer comes from a StateCells buffer owned by the same
    // H05 and stays valid for the context lifetime.
    unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
    // SAFETY: same as rd().
    unsafe {
        *p = v;
    }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
    // SAFETY: callers stay inside the cell they own.
    unsafe { p.add(i) }
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
    cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
    plan.push(PlanOp::new(kind, aux, a, b))?;
    Ok(())
}

/// Mapper family H05 state machine (iNES 112).
pub struct H05 {
    spec: MapperSpec,
    cells: StateCells,
    wram: *mut u8,
    cmd: *mut u8,
    mirr: *mut u8,
    bank: *mut u8,
    regs: *mut u8,
}

impl H05 {
    pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
        if !owns_board(spec.board) {
            return Err(MapperError::BadSpec);
        }
        let mut cells = StateCells::new();
        // Legacy order: AddExState(WRAM, 8192, 0, "WRAM") then StateRegs
        // -> CMD(1), MIRR(1), BANK(1), REGS(8).
        let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN)?;
        let cmd = add_cell(&mut cells, b"CMD\0", 1)?;
        let mirr = add_cell(&mut cells, b"MIRR\0", 1)?;
        let bank = add_cell(&mut cells, b"BANK\0", 1)?;
        let regs = add_cell(&mut cells, b"REGS\0", 8)?;
        Ok(Self {
            spec,
            cells,
            wram,
            cmd,
            mirr,
            bank,
            regs,
        })
    }

    pub fn spec(&self) -> &MapperSpec {
        &self.spec
    }

    pub fn state_cells_mut(&mut self) -> &mut StateCells {
        &mut self.cells
    }

    pub fn wram_ptr(&self) -> *mut u8 {
        self.wram
    }

    pub fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn reg(&self, i: usize) -> u8 {
        rd(off(self.regs, i & 7))
    }

    fn set_reg(&self, i: usize, v: u8) {
        wr(off(self.regs, i & 7), v);
    }

    fn cmd(&self) -> u8 {
        rd(self.cmd)
    }

    fn set_cmd(&self, v: u8) {
        wr(self.cmd, v);
    }

    fn mirror(&self) -> u8 {
        rd(self.mirr)
    }

    fn set_mirror(&self, v: u8) {
        wr(self.mirr, v);
    }

    fn bank(&self) -> u8 {
        rd(self.bank)
    }

    fn set_bank(&self, v: u8) {
        wr(self.bank, v);
    }

    /// Legacy 112.cpp Sync().
    fn sync_112(&self, plan: &mut Plan) -> Result<(), MapperError> {
        let bank = self.bank();
        emit(plan, OpKind::SetMirror, 0, (self.mirror() ^ 1) as u32, 0)?;
        emit(plan, OpKind::SetPrg8, 0, 0x8000, self.reg(0) as u32)?;
        emit(plan, OpKind::SetPrg8, 0, 0xA000, self.reg(1) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0000, (self.reg(2) >> 1) as u32)?;
        emit(plan, OpKind::SetChr2, 0, 0x0800, (self.reg(3) >> 1) as u32)?;
        emit(
            plan,
            OpKind::SetChr1,
            0,
            0x1000,
            (((bank & 0x10) as u32) << 4) | self.reg(4) as u32,
        )?;
        emit(
            plan,
            OpKind::SetChr1,
            0,
            0x1400,
            (((bank & 0x20) as u32) << 3) | self.reg(5) as u32,
        )?;
        emit(
            plan,
            OpKind::SetChr1,
            0,
            0x1800,
            (((bank & 0x40) as u32) << 2) | self.reg(6) as u32,
        )?;
        emit(
            plan,
            OpKind::SetChr1,
            0,
            0x1C00,
            (((bank & 0x80) as u32) << 1) | self.reg(7) as u32,
        )?;
        Ok(())
    }

    /// Legacy Init phase: SetupCartPRGMapping(0x10, WRAM, 8192, 1).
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

    /// Legacy M112Power (deliberately no Sync()).
    pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.set_bank(0);
        emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
        emit(plan, OpKind::SetPrg8r, CHIP_WRAM, 0x6000, 0)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, P3F_M112_WRITE, 0x8000, 0xFFFF)?;
        emit(plan, OpKind::InstallWrite, P3F_M112_WRITE, 0x4020, 0x5FFF)?;
        emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
        emit(plan, OpKind::InstallWrite, HANDLER_CART_BW, 0x6000, 0x7FFF)?;
        plan.push(PlanOp::cheat_ram(
            mem_cell(0),
            0,
            (WRAM_LEN >> 10) as u32,
            0x6000,
        ))?;
        Ok(())
    }

    /// Legacy M112Write: exact addresses only.
    pub fn write_into(
        &mut self,
        addr: u32,
        val: u8,
        _bus_value: u8,
        plan: &mut Plan,
    ) -> Result<(), MapperError> {
        plan.clear();
        match addr {
            0xE000 => {
                self.set_mirror(val & 1);
                self.sync_112(plan)?;
            }
            0x8000 => self.set_cmd(val & 7),
            0xA000 => {
                let c = self.cmd() as usize;
                self.set_reg(c & 7, val);
                self.sync_112(plan)?;
            }
            0xC000 => {
                self.set_bank(val);
                self.sync_112(plan)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// No legacy Reset (empty plan).
    pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        Ok(())
    }

    /// Legacy StateRestore(): Sync().
    pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
        plan.clear();
        self.sync_112(plan)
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
    use crate::plan::{mem_cell, OpKind, Plan};
    use crate::state::encode_snapshot;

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

    fn m112() -> H05 {
        H05::new(spec(BOARD_M112)).unwrap()
    }

    fn ops(plan: &Plan) -> Vec<(u8, u8, u32, u32)> {
        plan.as_slice()
            .iter()
            .map(|o| (o.kind, o.aux, o.a, o.b))
            .collect()
    }

    fn power(b: &mut H05) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.power_into(&mut plan).unwrap();
        ops(&plan)
    }

    fn write(b: &mut H05, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.write_into(addr, val, 0, &mut plan).unwrap();
        ops(&plan)
    }

    fn resync(b: &H05) -> Vec<(u8, u8, u32, u32)> {
        let mut plan = Plan::new();
        b.resync_into(&mut plan).unwrap();
        ops(&plan)
    }

    #[test]
    fn owns_only_112() {
        assert!(owns_board(112));
        for board in [0u32, 111, 113, 15, 35] {
            assert!(!owns_board(board), "board {board} must not be owned by H05");
        }
    }

    #[test]
    fn new_rejects_a_foreign_board() {
        assert_eq!(H05::new(spec(111)).err(), Some(MapperError::BadSpec));
        assert_eq!(H05::new(spec(0)).err(), Some(MapperError::BadSpec));
    }

    #[test]
    fn cells_match_the_legacy_registration_order() {
        let b = m112();
        assert_eq!(b.cells.len(), 5);
        let want: [(&[u8], u32); 5] = [
            (b"WRAM\0", 8192),
            (b"CMD\0", 1),
            (b"MIRR\0", 1),
            (b"BANK\0", 1),
            (b"REGS\0", 8),
        ];
        for (i, (tag, len)) in want.iter().enumerate() {
            assert_eq!(b.cells.tag_at(i), Some(*tag), "cell {i} tag");
            assert_eq!(b.cells.len_at(i), Some(*len), "cell {i} len");
        }
        assert!(!b.wram_ptr().is_null());
    }

    #[test]
    fn begin_maps_the_wram_chip() {
        let b = m112();
        let mut plan = Plan::new();
        b.begin(&mut plan).unwrap();
        assert_eq!(
            ops(&plan),
            vec![(
                OpKind::SetupPrgMapping as u8,
                CHIP_WRAM,
                mem_cell(0) as u32,
                8192 | 0x8000_0000
            )]
        );
    }

    #[test]
    fn power_installs_the_windows_without_sync() {
        let mut b = m112();
        // Pre-Power writes seed cmd/mirror/regs; legacy Power leaves them.
        write(&mut b, 0x8000, 0x02);
        write(&mut b, 0xE000, 0x01);
        write(&mut b, 0xA000, 0x07);
        assert_eq!((b.cmd(), b.mirror(), b.reg(2)), (2, 1, 7));
        assert_eq!(
            power(&mut b),
            vec![
                (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32),
                (OpKind::SetPrg8r as u8, CHIP_WRAM, 0x6000, 0),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, P3F_M112_WRITE, 0x8000, 0xFFFF),
                (OpKind::InstallWrite as u8, P3F_M112_WRITE, 0x4020, 0x5FFF),
                (OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
                (OpKind::InstallWrite as u8, HANDLER_CART_BW, 0x6000, 0x7FFF),
                (OpKind::CheatRam as u8, mem_cell(0), 8, 0x6000),
            ]
        );
        assert_eq!(b.bank(), 0, "Power clears bank");
        assert_eq!(
            (b.cmd(), b.mirror(), b.reg(2)),
            (2, 1, 7),
            "Power leaves cmd / mirror / regs untouched"
        );
        assert!(
            !ops(&{
                let mut p = Plan::new();
                b.power_into(&mut p).unwrap();
                p
            })
            .iter()
            .any(|op| op.0 == OpKind::SetMirror as u8),
            "Power does not Sync (no SetMirror op)"
        );
    }

    #[test]
    fn write_112_register_select_and_chr_bits() {
        let mut b = m112();
        power(&mut b);
        // $8000 selects cmd (masked to 3 bits) without a plan.
        assert!(write(&mut b, 0x8000, 0x00).is_empty());
        assert_eq!(b.cmd(), 0);
        // $A000 writes reg[cmd] and Syncs: 9 ops.
        let got = write(&mut b, 0xA000, 0x11);
        assert_eq!(b.reg(0), 0x11);
        assert_eq!(got.len(), 9);
        assert_eq!(
            got,
            vec![
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0000, 0),
                (OpKind::SetChr2 as u8, 0, 0x0800, 0),
                (OpKind::SetChr1 as u8, 0, 0x1000, 0),
                (OpKind::SetChr1 as u8, 0, 0x1400, 0),
                (OpKind::SetChr1 as u8, 0, 0x1800, 0),
                (OpKind::SetChr1 as u8, 0, 0x1C00, 0),
            ]
        );
        // cmd 1 -> reg[1]; chr2 pages are reg >> 1.
        write(&mut b, 0x8000, 0x01);
        let got = write(&mut b, 0xA000, 0x22);
        assert_eq!(got[2], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22));
        write(&mut b, 0x8000, 0x02);
        let got = write(&mut b, 0xA000, 0x07);
        assert_eq!(b.reg(2), 0x07);
        assert_eq!(got[3], (OpKind::SetChr2 as u8, 0, 0x0000, 3));
        write(&mut b, 0x8000, 0x03);
        let got = write(&mut b, 0xA000, 0x0D);
        assert_eq!(b.reg(3), 0x0D);
        assert_eq!(got[4], (OpKind::SetChr2 as u8, 0, 0x0800, 6));
        // cmd 4..7 -> the four 1 KiB CHR registers.
        for (cmd, val, addr) in [
            (0x04u8, 0x15u8, 0x1000u32),
            (0x05, 0x26, 0x1400),
            (0x06, 0x37, 0x1800),
            (0x07, 0x48, 0x1C00),
        ] {
            write(&mut b, 0x8000, cmd);
            let got = write(&mut b, 0xA000, val);
            let idx = 5 + (cmd as usize - 4);
            assert_eq!(got[idx], (OpKind::SetChr1 as u8, 0, addr, val as u32));
        }
        // cmd is masked with 7: 0x08 -> 0, 0x0F -> 7.
        assert!(write(&mut b, 0x8000, 0x08).is_empty());
        assert_eq!(b.cmd(), 0);
        write(&mut b, 0x8000, 0x0F);
        assert_eq!(b.cmd(), 7);
        let got = write(&mut b, 0xA000, 0x50);
        assert_eq!(got[8], (OpKind::SetChr1 as u8, 0, 0x1C00, 0x50));
        // $C000 sets bank: 0xFF lifts all four 1 KiB pages by 0x100.
        let got = write(&mut b, 0xC000, 0xFF);
        assert_eq!(b.bank(), 0xFF);
        assert_eq!(
            got,
            vec![
                (OpKind::SetMirror as u8, 0, 1, 0),
                (OpKind::SetPrg8 as u8, 0, 0x8000, 0x11),
                (OpKind::SetPrg8 as u8, 0, 0xA000, 0x22),
                (OpKind::SetChr2 as u8, 0, 0x0000, 3),
                (OpKind::SetChr2 as u8, 0, 0x0800, 6),
                (OpKind::SetChr1 as u8, 0, 0x1000, 0x115),
                (OpKind::SetChr1 as u8, 0, 0x1400, 0x126),
                (OpKind::SetChr1 as u8, 0, 0x1800, 0x137),
                (OpKind::SetChr1 as u8, 0, 0x1C00, 0x150),
            ]
        );
        // bank 0 clears the high bits again.
        let got = write(&mut b, 0xC000, 0x00);
        assert_eq!(got[5], (OpKind::SetChr1 as u8, 0, 0x1000, 0x15));
        assert_eq!(got[8], (OpKind::SetChr1 as u8, 0, 0x1C00, 0x50));
        // bank 0x50 sets bits 0x10 and 0x40 only.
        let got = write(&mut b, 0xC000, 0x50);
        assert_eq!(got[5], (OpKind::SetChr1 as u8, 0, 0x1000, 0x115));
        assert_eq!(got[6], (OpKind::SetChr1 as u8, 0, 0x1400, 0x26));
        assert_eq!(got[7], (OpKind::SetChr1 as u8, 0, 0x1800, 0x137));
        assert_eq!(got[8], (OpKind::SetChr1 as u8, 0, 0x1C00, 0x50));
        // $E000 sets mirror (masked to 1 bit) and Syncs.
        let got = write(&mut b, 0xE000, 0x01);
        assert_eq!(b.mirror(), 1);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 0, 0));
        let got = write(&mut b, 0xE000, 0x00);
        assert_eq!(b.mirror(), 0);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        let got = write(&mut b, 0xE000, 0xFF);
        assert_eq!(b.mirror(), 1);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 0, 0));
    }

    #[test]
    fn write_112_only_acts_on_the_four_exact_addresses() {
        let mut b = m112();
        power(&mut b);
        write(&mut b, 0x8000, 0x04);
        write(&mut b, 0xA000, 0x20);
        let before = (b.cmd(), b.mirror(), b.bank(), b.reg(0), b.reg(4));
        for addr in [
            0x8001u32, 0xA001, 0xC001, 0xE001, 0x4020, 0x4021, 0x5000, 0x5FFF, 0x6000, 0x7FFF,
            0xFFFF,
        ] {
            assert!(
                write(&mut b, addr, 0x99).is_empty(),
                "address {addr:#06x} must not emit a plan"
            );
        }
        assert_eq!(
            (b.cmd(), b.mirror(), b.bank(), b.reg(0), b.reg(4)),
            before
        );
    }

    #[test]
    fn resync_replays_sync_and_reset_is_empty() {
        let mut b = m112();
        power(&mut b);
        write(&mut b, 0x8000, 0x04);
        write(&mut b, 0xA000, 0x15);
        write(&mut b, 0xC000, 0x10);
        let got = resync(&b);
        assert_eq!(got.len(), 9);
        assert_eq!(got[0], (OpKind::SetMirror as u8, 0, 1, 0));
        assert_eq!(got[5], (OpKind::SetChr1 as u8, 0, 0x1000, 0x115));

        let mut plan = Plan::new();
        b.reset_into(&mut plan).unwrap();
        assert!(ops(&plan).is_empty(), "mapper 112 has no Reset");
    }

    #[test]
    fn snapshot_is_the_16_byte_strategy_a_body() {
        let mut b = m112();
        let mut snap = [0xAAu8; STATE_LEN];
        assert_eq!(b.snapshot_into(&mut snap).unwrap(), STATE_LEN);
        let mut want = [0u8; STATE_LEN];
        encode_snapshot(112, 0, 0, 0, &mut want);
        assert_eq!(snap, want);
        assert_eq!(b.state_len(), STATE_LEN);

        let mut plan = Plan::new();
        MapperBoard::power(&mut b, &mut plan).unwrap();
        assert!(!ops(&plan).is_empty());
        assert!(MapperBoard::cells_mut(&mut b).is_some());
    }

    /// Cross-language lock: the bridge's local `constexpr uint32_t` value
    /// must have the exact same name and value as this module's constant.
    #[test]
    fn bridge_handler_ids_match_this_module() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../mapper_p3f_rust.cpp"
        ))
        .expect("src/mapper_p3f_rust.cpp must be readable")
        .replace("\r\n", "\n");
        let expect = [("P3F_M112_WRITE", P3F_M112_WRITE as u32)];
        for (name, value) in expect {
            let needle = format!("constexpr uint32_t {name} = {value};");
            assert!(
                src.contains(&needle),
                "mapper_p3f_rust.cpp must declare `{needle}`"
            );
        }
        assert!(P3F_M112_WRITE != 0 && P3F_M112_WRITE <= 255);
    }
}
