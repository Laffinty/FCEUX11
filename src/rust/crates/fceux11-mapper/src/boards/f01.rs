//! Mapper family F01 (P3 batch 1): boards 62 / 71 / 72 / 75 / 79 / 88+154 /
//! 108 / 120 on the Rust backend.
//!
//! Plan: docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md (P3
//! batch 1, family F01).
//!
//! Each board is a line-by-line port of its legacy body:
//!
//! * 62 (700-in-1): `mode = A & 0x3FFF`, `bank = V & 3`; `sync` maps CHR8
//!   from `mode & 0x1F` and `bank`, PRG16 (mode bit 5 set) or PRG32 from
//!   `(mode & 0x40) | ((mode >> 8) & 0x3F)`, mirror `((mode >> 7) & 1) ^ 1`;
//!   the only board in the family with a Reset handler (bank = mode = 0).
//! * 71 (Camerica BF9093): `$9xxx` writes select `MIRR = MI_0 + ((V >> 4) &
//!   1)`, every other write latches `PREG = V`; PRG16 `PREG`/`~0`, CHR8 0,
//!   mirror `MIRR` or the hardwired `info->mirror` when `MIRR == 0`.
//! * 72 (Jaleco JF-17): write window starts at `$8000` (A7-3; not `$6000`);
//!   V bit 7 latches `PREG = V & 0xF`, bit 6 latches `CREG = V & 0xF`,
//!   independently; `sync` sets PRG16 `PREG`/`~0` and CHR8 `CREG`.
//! * 75 (Konami VRC1): six `$x000` register windows (`PREG[0..3]`, `MODE`,
//!   `CREG[0..2] & 0xF`); `sync` maps four PRG8 banks (last `~0`), splices
//!   MODE bits 1/2 into the two 4 KiB CHR banks, mirror `(MODE & 1) ^ 1`.
//! * 79: writes below `$8000` latch `PREG = (V >> 3) & 1` only at exactly
//!   `$4100`; `CREG = V & 7` on every matched write; `sync` sets PRG32
//!   `PREG` and CHR8 `CREG`; Power initialises `PREG = ~0`.
//! * 88 / 154 (Namco 3433): even writes latch `CMD = V & 7`, `MIRR = V >> 6`
//!   and call `MSync` (which mirrors only on board 154), odd writes latch
//!   `REG[CMD] = V` and call `Sync`; Power clears `REG[0..8)`.
//! * 108: write windows `$8000-$8FFF` and `$F000-$FFFF`, read `$6000-$FFFF`;
//!   `REG = V`; `sync` maps PRG8 `$6000 = REG`, PRG32 `$8000 = ~0`, CHR8 0.
//! * 120: write window `$4100-$5FFF` but only `A == $41FF` latches
//!   `REG = V & 7`; `sync` maps PRG8 `$6000 = REG`, fixed PRG32 `$8000 = 2`,
//!   CHR8 0.
//!
//! # Parity notes
//!
//! * The savestate cells mirror the legacy `SFORMAT StateRegs[]` arrays
//!   verbatim, in registration order and with the legacy `AddExState`
//!   lengths: 62 `BANK(1), MODE(2)`; 71 `PREG(1), MIRR(1)`; 72 `PREG(1),
//!   `CREG(1)`; 75 `MODE(1), CREG(2), PREG(3)`; 79 `CREG(1), PREG(1)`;
//!   88/154 `CMD(1), MIRR(1), REGS(8)`; 108 and 120 `REG(1)`.  `MODE` of
//!   board 62 is a 16-bit little-endian value (the legacy uint16 on the
//!   little-endian hosts this emulator targets).
//! * The legacy boards keep file-scope statics that Power sometimes does not
//!   reset (72 `preg`/`creg`, 75 all registers, 108 `reg`, 88 `cmd`/`mirror`).
//!   A fresh Rust context starts them at zero, which is what a fresh process
//!   sees in the fingerprint probe; the cross-load retention of legacy
//!   statics is the one documented difference (same as the P2 pilots).
//! * `info->mirror` is the hardwired mirror for mapper 71 (`hardmirr`), and
//!   the Rust spec field carries it; the legacy cart snapshot body keeps the
//!   same four little-endian u32 fields as `MapperStrategyA`.
//! * `~0` / `~1` are the unmasked "last bank" sentinels (`!0u32` / `!1u32`);
//!   the C++ executor masks them against the cartridge PRG size.

use crate::core::{MapperError, MapperSpec};
use crate::plan::{
	OpKind, Plan, PlanOp, HANDLER_CART_BR, HANDLER_F01_M108_WRITE, HANDLER_F01_M120_WRITE,
	HANDLER_F01_M62_WRITE, HANDLER_F01_M71_WRITE, HANDLER_F01_M72_WRITE,
	HANDLER_F01_M75_WRITE, HANDLER_F01_M79_WRITE, HANDLER_F01_M88_WRITE,
};
use crate::state_cells::StateCells;

/// The legacy StrategyA cart-state body length (16 bytes).
pub const STATE_LEN: usize = 16;

/// MI_0 = 2 (`fceu11::MirrorMode::Mode0`).
const MI_0: u32 = 2;

/// Whether this family owns `board`.
pub fn owns_board(board: u32) -> bool {
	matches!(board, 62 | 71 | 72 | 75 | 79 | 88 | 154 | 108 | 120)
}

#[inline]
fn rd(p: *mut u8) -> u8 {
	// SAFETY: every pointer here comes from a StateCells buffer owned by the
	// same F01 and stays valid for the context lifetime.
	unsafe { *p }
}

#[inline]
fn wr(p: *mut u8, v: u8) {
	// SAFETY: same as rd().
	unsafe { *p = v; }
}

#[inline]
fn off(p: *mut u8, i: usize) -> *mut u8 {
	// SAFETY: callers stay inside the cell they own.
	unsafe { p.add(i) }
}

fn emit(plan: &mut Plan, kind: OpKind, aux: u8, a: u32, b: u32) -> Result<(), MapperError> {
	plan.push(PlanOp::new(kind, aux, a, b))?;
	Ok(())
}

fn add_cell(cells: &mut StateCells, tag: &'static [u8], len: usize) -> Result<*mut u8, MapperError> {
	cells.add(tag, len).map_err(|_| MapperError::BadSpec)
}

/// Mapper family F01 state machine.
pub struct F01 {
	board: u32,
	spec: MapperSpec,
	cells: StateCells,
	/// Stable pointers to the cells in legacy registration order.
	ptrs: [*mut u8; 8],
}

impl F01 {
	/// Create the cartridge for a supported board, with the legacy cells.
	pub fn new(spec: MapperSpec) -> Result<Self, MapperError> {
		let board = spec.board;
		if !owns_board(board) {
			return Err(MapperError::BadSpec);
		}
		let mut cells = StateCells::new();
		let mut ptrs = [core::ptr::null_mut(); 8];
		match board {
		62 => {
			ptrs[0] = add_cell(&mut cells, b"BANK\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"MODE\0", 2)?;
		}
		71 => {
			ptrs[0] = add_cell(&mut cells, b"PREG\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
		}
		72 => {
			ptrs[0] = add_cell(&mut cells, b"PREG\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"CREG\0", 1)?;
		}
		75 => {
			ptrs[0] = add_cell(&mut cells, b"MODE\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"CREG\0", 2)?;
			ptrs[2] = add_cell(&mut cells, b"PREG\0", 3)?;
		}
		79 => {
			ptrs[0] = add_cell(&mut cells, b"CREG\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"PREG\0", 1)?;
		}
		88 | 154 => {
			ptrs[0] = add_cell(&mut cells, b"CMD\0", 1)?;
			ptrs[1] = add_cell(&mut cells, b"MIRR\0", 1)?;
			ptrs[2] = add_cell(&mut cells, b"REGS\0", 8)?;
		}
		108 => {
			ptrs[0] = add_cell(&mut cells, b"REG\0", 1)?;
		}
		120 => {
			ptrs[0] = add_cell(&mut cells, b"REG\0", 1)?;
		}
		_ => return Err(MapperError::BadSpec),
		}
		Ok(Self {
			board,
			spec,
			cells,
			ptrs,
		})
	}

	pub fn spec(&self) -> &MapperSpec {
		&self.spec
	}

	pub fn state_cells_mut(&mut self) -> &mut StateCells {
		&mut self.cells
	}

	pub fn state_len(&self) -> usize {
		STATE_LEN
	}

	// ---- cell accessors ----------------------------------------------------

	fn m62_mode(&self) -> u16 {
		let p = self.ptrs[1];
		u16::from_le_bytes([rd(p), rd(off(p, 1))])
	}

	fn set_m62_mode(&mut self, mode: u16) {
		let p = self.ptrs[1];
		let bytes = mode.to_le_bytes();
		wr(p, bytes[0]);
		wr(off(p, 1), bytes[1]);
	}

	fn reg75_preg(&self, i: usize) -> u8 {
		rd(off(self.ptrs[2], i & 3))
	}

	fn reg88(&self, i: usize) -> u8 {
		rd(off(self.ptrs[2], i & 7))
	}

	// ---- per-board sync bodies ---------------------------------------------

	fn sync62(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let bank = u32::from(rd(self.ptrs[0]) & 0x03);
		let mode = u32::from(self.m62_mode());
		emit(
			plan,
			OpKind::SetChr8,
			0,
			0,
			((mode & 0x1F) << 2) | bank,
		)?;
		let prg = (mode & 0x40) | ((mode >> 8) & 0x3F);
		if (mode & 0x20) != 0 {
			emit(plan, OpKind::SetPrg16, 0, 0x8000, prg)?;
			emit(plan, OpKind::SetPrg16, 0, 0xC000, prg)?;
		} else {
			emit(plan, OpKind::SetPrg32, 0, 0x8000, prg >> 1)?;
		}
		emit(plan, OpKind::SetMirror, 0, ((mode >> 7) & 1) ^ 1, 0)?;
		Ok(())
	}

	fn sync71(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let preg = u32::from(rd(self.ptrs[0]));
		let mirr = u32::from(rd(self.ptrs[1]));
		emit(plan, OpKind::SetPrg16, 0, 0x8000, preg)?;
		emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
		emit(plan, OpKind::SetChr8, 0, 0, 0)?;
		let m = if mirr != 0 { mirr } else { self.spec.mirror };
		emit(plan, OpKind::SetMirror, 0, m, 0)?;
		Ok(())
	}

	fn sync72(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let preg = u32::from(rd(self.ptrs[0]));
		let creg = u32::from(rd(self.ptrs[1]));
		emit(plan, OpKind::SetPrg16, 0, 0x8000, preg)?;
		emit(plan, OpKind::SetPrg16, 0, 0xC000, !0u32)?;
		emit(plan, OpKind::SetChr8, 0, 0, creg)?;
		Ok(())
	}

	fn sync75(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let mode = u32::from(rd(self.ptrs[0]));
		let creg0 = u32::from(rd(off(self.ptrs[1], 0)));
		let creg1 = u32::from(rd(off(self.ptrs[1], 1)));
		emit(plan, OpKind::SetPrg8, 0, 0x8000, u32::from(self.reg75_preg(0)))?;
		emit(plan, OpKind::SetPrg8, 0, 0xA000, u32::from(self.reg75_preg(1)))?;
		emit(plan, OpKind::SetPrg8, 0, 0xC000, u32::from(self.reg75_preg(2)))?;
		emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
		emit(plan, OpKind::SetChr4, 0, 0x0000, creg0 | ((mode & 2) << 3))?;
		emit(plan, OpKind::SetChr4, 0, 0x1000, creg1 | ((mode & 4) << 2))?;
		emit(plan, OpKind::SetMirror, 0, (mode & 1) ^ 1, 0)?;
		Ok(())
	}

	fn sync79(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let creg = u32::from(rd(self.ptrs[0]));
		let preg = u32::from(rd(self.ptrs[1]));
		emit(plan, OpKind::SetPrg32, 0, 0x8000, preg)?;
		emit(plan, OpKind::SetChr8, 0, 0, creg)?;
		Ok(())
	}

	fn sync88(&self, plan: &mut Plan) -> Result<(), MapperError> {
		emit(plan, OpKind::SetChr2, 0, 0x0000, u32::from(self.reg88(0) >> 1))?;
		emit(plan, OpKind::SetChr2, 0, 0x0800, u32::from(self.reg88(1) >> 1))?;
		emit(plan, OpKind::SetChr1, 0, 0x1000, u32::from(self.reg88(2) | 0x40))?;
		emit(plan, OpKind::SetChr1, 0, 0x1400, u32::from(self.reg88(3) | 0x40))?;
		emit(plan, OpKind::SetChr1, 0, 0x1800, u32::from(self.reg88(4) | 0x40))?;
		emit(plan, OpKind::SetChr1, 0, 0x1C00, u32::from(self.reg88(5) | 0x40))?;
		emit(plan, OpKind::SetPrg8, 0, 0x8000, u32::from(self.reg88(6)))?;
		emit(plan, OpKind::SetPrg8, 0, 0xA000, u32::from(self.reg88(7)))?;
		emit(plan, OpKind::SetPrg8, 0, 0xC000, !1u32)?;
		emit(plan, OpKind::SetPrg8, 0, 0xE000, !0u32)?;
		Ok(())
	}

	fn msync88(&self, plan: &mut Plan) -> Result<(), MapperError> {
		if self.board == 154 {
			let mirror = u32::from(rd(self.ptrs[1]));
			emit(plan, OpKind::SetMirror, 0, MI_0 + (mirror & 1), 0)?;
		}
		Ok(())
	}

	fn sync108(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let reg = u32::from(rd(self.ptrs[0]));
		emit(plan, OpKind::SetPrg8, 0, 0x6000, reg)?;
		emit(plan, OpKind::SetPrg32, 0, 0x8000, !0u32)?;
		emit(plan, OpKind::SetChr8, 0, 0, 0)?;
		Ok(())
	}

	fn sync120(&self, plan: &mut Plan) -> Result<(), MapperError> {
		let reg = u32::from(rd(self.ptrs[0]));
		emit(plan, OpKind::SetPrg8, 0, 0x6000, reg)?;
		emit(plan, OpKind::SetPrg32, 0, 0x8000, 2)?;
		emit(plan, OpKind::SetChr8, 0, 0, 0)?;
		Ok(())
	}

	// ---- phase entry points ------------------------------------------------

	pub fn power_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
		plan.len = 0;
		match self.board {
		62 => {
			wr(self.ptrs[0], 0);
			self.set_m62_mode(0);
			self.sync62(plan)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M62_WRITE, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			Ok(())
		}
		71 => {
			wr(self.ptrs[0], 0);
			wr(self.ptrs[1], 0);
			self.sync71(plan)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M71_WRITE, 0x8000, 0xFFFF)?;
			Ok(())
		}
		72 => {
			// Legacy M72Power does not reset preg/creg (fresh statics are 0).
			self.sync72(plan)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M72_WRITE, 0x8000, 0xFFFF)?;
			Ok(())
		}
		75 => {
			self.sync75(plan)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M75_WRITE, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			Ok(())
		}
		79 => {
			wr(self.ptrs[1], (!0u32) as u8); // preg = ~0 (uint8 0xFF)
			self.sync79(plan)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M79_WRITE, 0x4100, 0x5FFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M79_WRITE, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			Ok(())
		}
		88 | 154 => {
			for i in 0..8 {
				wr(off(self.ptrs[2], i), 0);
			}
			self.sync88(plan)?;
			self.msync88(plan)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M88_WRITE, 0x8000, 0xFFFF)?;
			Ok(())
		}
		108 => {
			self.sync108(plan)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0x7FFF)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x8000, 0xFFFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M108_WRITE, 0x8000, 0x8FFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M108_WRITE, 0xF000, 0xFFFF)?;
			Ok(())
		}
		120 => {
			wr(self.ptrs[0], 0);
			self.sync120(plan)?;
			emit(plan, OpKind::InstallRead, HANDLER_CART_BR, 0x6000, 0xFFFF)?;
			emit(plan, OpKind::InstallWrite, HANDLER_F01_M120_WRITE, 0x4100, 0x5FFF)?;
			Ok(())
		}
		_ => Err(MapperError::BadSpec),
		}
	}

	pub fn reset_into(&mut self, plan: &mut Plan) -> Result<(), MapperError> {
		plan.len = 0;
		if self.board == 62 {
			wr(self.ptrs[0], 0);
			self.set_m62_mode(0);
			return self.sync62(plan);
		}
		Ok(())
	}

	pub fn resync_into(&self, plan: &mut Plan) -> Result<(), MapperError> {
		plan.len = 0;
		match self.board {
		62 => self.sync62(plan),
		71 => self.sync71(plan),
		72 => self.sync72(plan),
		75 => self.sync75(plan),
		79 => self.sync79(plan),
		88 | 154 => {
			self.sync88(plan)?;
			self.msync88(plan)
		}
		108 => self.sync108(plan),
		120 => self.sync120(plan),
		_ => Err(MapperError::BadSpec),
		}
	}

	pub fn write_into(&mut self, addr: u32, val: u8, plan: &mut Plan) -> Result<(), MapperError> {
		plan.len = 0;
		match self.board {
		62 => {
			let mode = (addr & 0x3FFF) as u16;
			self.set_m62_mode(mode);
			wr(self.ptrs[0], val & 3);
			self.sync62(plan)
		}
		71 => {
			if (addr & 0xF000) == 0x9000 {
				wr(self.ptrs[1], (MI_0 + u32::from((val >> 4) & 1)) as u8);
			} else {
				wr(self.ptrs[0], val);
			}
			self.sync71(plan)
		}
		72 => {
			if (val & 0x80) != 0 {
				wr(self.ptrs[0], val & 0x0F);
			}
			if (val & 0x40) != 0 {
				wr(self.ptrs[1], val & 0x0F);
			}
			self.sync72(plan)
		}
		75 => match addr & 0xF000 {
			0x8000 => {
				wr(self.ptrs[2], val);
				self.sync75(plan)
			}
			0x9000 => {
				wr(self.ptrs[0], val);
				self.sync75(plan)
			}
			0xA000 => {
				wr(off(self.ptrs[2], 1), val);
				self.sync75(plan)
			}
			0xC000 => {
				wr(off(self.ptrs[2], 2), val);
				self.sync75(plan)
			}
			0xE000 => {
				wr(self.ptrs[1], val & 0x0F);
				self.sync75(plan)
			}
			0xF000 => {
				wr(off(self.ptrs[1], 1), val & 0x0F);
				self.sync75(plan)
			}
			_ => Ok(()),
		},
		79 => {
			if addr < 0x8000 && (addr ^ 0x4100) == 0 {
				wr(self.ptrs[1], ((val >> 3) & 1) as u8);
			}
			wr(self.ptrs[0], val & 7);
			self.sync79(plan)
		}
		88 | 154 => match addr & 0x8001 {
			0x8000 => {
				wr(self.ptrs[0], val & 7);
				wr(self.ptrs[1], val >> 6);
				self.msync88(plan)
			}
			0x8001 => {
				let cmd = usize::from(rd(self.ptrs[0]) & 7);
				wr(off(self.ptrs[2], cmd), val);
				self.sync88(plan)
			}
			_ => Ok(()),
		},
		108 => {
			wr(self.ptrs[0], val);
			self.sync108(plan)
		}
		120 => {
			if addr == 0x41FF {
				wr(self.ptrs[0], val & 7);
				self.sync120(plan)
			} else {
				Ok(())
			}
		}
		_ => Err(MapperError::BadSpec),
		}
	}

	// ---- snapshot (MapperStrategyA 16-byte default) ------------------------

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
	use crate::plan::{OpKind, Plan, HANDLER_CART_BR};

	fn spec(board: u32) -> MapperSpec {
		MapperSpec {
			board,
			mapper_number: board,
			prg_banks_16k: 32,
			chr_banks_8k: 16,
			mirror: 0,
			battery: 0,
			ines2: 0,
			submapper: 0,
			_pad: 0,
			wram_size_hdr: 0,
			bat_wram_hdr: 0,
			crc32: 0,
			prg_kb: 512,
			chr_kb: 128,
			wram_kb: 0,
			unif_chrram: 0,
			split_prg_chip: 0,
			split_chr_chip: 0,
			_pad2: 0,
		}
	}

	fn b(board: u32) -> F01 {
		F01::new(spec(board)).unwrap()
	}

	fn ops(p: &Plan) -> Vec<(u8, u8, u32, u32)> {
		p.as_slice().iter().map(|o| (o.kind, o.aux, o.a, o.b)).collect()
	}

	fn power(b: &mut F01) -> Vec<(u8, u8, u32, u32)> {
		let mut p = Plan::new();
		b.power_into(&mut p).unwrap();
		ops(&p)
	}

	fn write(b: &mut F01, addr: u32, val: u8) -> Vec<(u8, u8, u32, u32)> {
		let mut p = Plan::new();
		b.write_into(addr, val, &mut p).unwrap();
		ops(&p)
	}

	fn resync(b: &F01) -> Vec<(u8, u8, u32, u32)> {
		let mut p = Plan::new();
		b.resync_into(&mut p).unwrap();
		ops(&p)
	}

	fn cell_tag(b: &F01, idx: usize) -> String {
		let t = b.cells.tag_at(idx).unwrap();
		String::from_utf8_lossy(&t[..t.len() - 1]).to_string()
	}

	#[test]
	fn owns_board_claims_only_the_f01_boards() {
		for code in [62u32, 71, 72, 75, 79, 88, 154, 108, 120] {
			assert!(owns_board(code), "board {code}");
			assert!(F01::new(spec(code)).is_ok(), "create board {code}");
		}
		for code in [0u32, 1, 63, 74, 80, 89, 107, 109, 121, 209] {
			assert!(!owns_board(code), "board {code} must not be owned");
			assert_eq!(F01::new(spec(code)).err(), Some(MapperError::BadSpec));
		}
	}

	#[test]
	fn cells_match_the_legacy_state_regs_order_and_lengths() {
		let expected: [(u32, &[(&str, u32)]); 8] = [
			(62, &[("BANK", 1), ("MODE", 2)]),
			(71, &[("PREG", 1), ("MIRR", 1)]),
			(72, &[("PREG", 1), ("CREG", 1)]),
			(75, &[("MODE", 1), ("CREG", 2), ("PREG", 3)]),
			(79, &[("CREG", 1), ("PREG", 1)]),
			(88, &[("CMD", 1), ("MIRR", 1), ("REGS", 8)]),
			(154, &[("CMD", 1), ("MIRR", 1), ("REGS", 8)]),
			(108, &[("REG", 1)]),
		];
		for (board, cells) in expected {
			let m = b(board);
			assert_eq!(m.cells.len(), cells.len(), "board {board} cell count");
			for (i, (tag, len)) in cells.iter().enumerate() {
				assert_eq!(cell_tag(&m, i), *tag, "board {board} cell {i} tag");
				assert_eq!(m.cells.len_at(i).unwrap(), *len, "board {board} {tag} len");
			}
		}
		let m = b(120);
		assert_eq!(m.cells.len(), 1);
		assert_eq!(cell_tag(&m, 0), "REG");
		assert_eq!(m.cells.len_at(0).unwrap(), 1);
	}

	#[test]
	fn power_plans_install_the_legacy_windows_and_handlers() {
		let p62 = power(&mut b(62));
		assert_eq!(
			&p62[..],
			&[
				(OpKind::SetChr8 as u8, 0, 0, 0),
				(OpKind::SetPrg32 as u8, 0, 0x8000, 0),
				(OpKind::SetMirror as u8, 0, 1, 0),
				(OpKind::InstallWrite as u8, HANDLER_F01_M62_WRITE, 0x8000, 0xFFFF),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
			]
		);
		let p71 = power(&mut b(71));
		assert_eq!(p71[3], (OpKind::SetMirror as u8, 0, 0, 0));
		assert_eq!(
			&p71[4..],
			&[
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M71_WRITE, 0x8000, 0xFFFF),
			]
		);
		let p72 = power(&mut b(72));
		assert_eq!(
			p72[3],
			(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF)
		);
		assert_eq!(
			p72[4],
			(OpKind::InstallWrite as u8, HANDLER_F01_M72_WRITE, 0x8000, 0xFFFF)
		);
		// A7-3: the mapper 72 write window starts at $8000, never $6000.
		assert!(p72.iter().all(|o| o.2 != 0x6000));
		let p79 = power(&mut b(79));
		assert_eq!(p79[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 0xFF));
		assert_eq!(
			&p79[2..5],
			&[
				(OpKind::InstallWrite as u8, HANDLER_F01_M79_WRITE, 0x4100, 0x5FFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M79_WRITE, 0x8000, 0xFFFF),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
			]
		);
		let p88 = power(&mut b(88));
		assert!(p88.iter().all(|o| o.0 != OpKind::SetMirror as u8));
		assert_eq!(
			&p88[10..],
			&[
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M88_WRITE, 0x8000, 0xFFFF),
			]
		);
		let mut p154 = power(&mut b(154));
		assert_eq!(p154.pop(), Some((OpKind::InstallWrite as u8, HANDLER_F01_M88_WRITE, 0x8000, 0xFFFF)));
		assert_eq!(p154.pop(), Some((OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF)));
		assert_eq!(p154.pop(), Some((OpKind::SetMirror as u8, 0, MI_0, 0)));
		let p108 = power(&mut b(108));
		assert_eq!(
			&p108[3..],
			&[
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M108_WRITE, 0x8000, 0x8FFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M108_WRITE, 0xF000, 0xFFFF),
			]
		);
		let p120 = power(&mut b(120));
		assert_eq!(
			&p120[..],
			&[
				(OpKind::SetPrg8 as u8, 0, 0x6000, 0),
				(OpKind::SetPrg32 as u8, 0, 0x8000, 2),
				(OpKind::SetChr8 as u8, 0, 0, 0),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M120_WRITE, 0x4100, 0x5FFF),
			]
		);
	}

	#[test]
	fn m62_mode_and_bank_branches_and_reset() {
		let mut m = b(62);
		power(&mut m);
		// mode = A & 0x3FFF, bank = V & 3.
		let p = write(&mut m, 0x801F, 0x03);
		assert_eq!(m.m62_mode(), 0x001F);
		assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0x7F));
		assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0));
		assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 1, 0));
		// mode bit 5: PRG16 branch with the high bank from bits 6 / 8..13.
		let p = write(&mut m, 0x8260, 0x02);
		assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0x02));
		assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x42));
		assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x42));
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 1, 0));
		// mode bit 6 without bit 5: PRG32 high bank (0x40 >> 1 = 0x20).
		let p = write(&mut m, 0x8040, 0x01);
		assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 0x20));
		// mirror bit 7 flips the mirror; high bits feed the PRG bank.
		let p = write(&mut m, 0x8280, 0x01);
		assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
		assert_eq!(p[2], (OpKind::SetMirror as u8, 0, 0, 0));
		// max mode 0x3FFF: PRG16 0x7F, CHR8 0x7F, mirror horizontal.
		let p = write(&mut m, 0xFFFF, 0x03);
		assert_eq!(m.m62_mode(), 0x3FFF);
		assert_eq!(p[0], (OpKind::SetChr8 as u8, 0, 0, 0x7F));
		assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x7F));
		assert_eq!(p[2], (OpKind::SetPrg16 as u8, 0, 0xC000, 0x7F));
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
		// Reset clears bank and mode and resyncs.
		let mut p = Plan::new();
		m.reset_into(&mut p).unwrap();
		assert_eq!(m.m62_mode(), 0);
		assert_eq!(rd(m.ptrs[0]), 0);
		assert_eq!(
			ops(&p),
			vec![
				(OpKind::SetChr8 as u8, 0, 0, 0),
				(OpKind::SetPrg32 as u8, 0, 0x8000, 0),
				(OpKind::SetMirror as u8, 0, 1, 0),
			]
		);
		// Only board 62 has reset logic.
		for board in [71u32, 72, 75, 79, 88, 154, 108, 120] {
			let mut other = b(board);
			let mut op = Plan::new();
			op.len = 5;
			other.reset_into(&mut op).unwrap();
			assert_eq!(op.len, 0, "board {board} has no reset");
		}
	}

	#[test]
	fn m71_hardmirr_and_9xxx_mirror_writes() {
		let mut m = F01::new(spec(71)).unwrap();
		// hardmirr comes from info->mirror (spec.mirror).
		let p = power(&mut m);
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 0, 0));
		let mut s = spec(71);
		s.mirror = 1;
		let mut m1 = F01::new(s).unwrap();
		let p1 = power(&mut m1);
		assert_eq!(p1[3], (OpKind::SetMirror as u8, 0, 1, 0));
		// $9xxx writes select MIRR = MI_0 + ((V >> 4) & 1), keeping PREG.
		write(&mut m, 0xA000, 0x55);
		let p = write(&mut m, 0x9001, 0x10);
		assert_eq!(rd(m.ptrs[0]), 0x55);
		assert_eq!(rd(m.ptrs[1]), 3);
		assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0x55));
		assert_eq!(p[1], (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32));
		assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 3, 0));
		// Non-$9xxx writes latch PREG and leave MIRR alone.
		let p = write(&mut m, 0x8FFF, 0x07);
		assert_eq!(rd(m.ptrs[0]), 0x07);
		assert_eq!(rd(m.ptrs[1]), 3);
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, 3, 0));
		let p = write(&mut m, 0x9FFF, 0x20);
		assert_eq!(rd(m.ptrs[0]), 0x07);
		assert_eq!(rd(m.ptrs[1]), MI_0 as u8);
		assert_eq!(p[3], (OpKind::SetMirror as u8, 0, MI_0, 0));
		// resync uses MIRR when non-zero.
		assert_eq!(resync(&m)[3], (OpKind::SetMirror as u8, 0, MI_0, 0));
		// When MIRR == 0, resync restores the hardwired mirror.
		let mut m0 = F01::new(spec(71)).unwrap();
		power(&mut m0);
		let r = resync(&m0);
		assert_eq!(r[3], (OpKind::SetMirror as u8, 0, 0, 0));
		let mut m1b = F01::new({ let mut x = spec(71); x.mirror = 1; x }).unwrap();
		power(&mut m1b);
		assert_eq!(resync(&m1b)[3], (OpKind::SetMirror as u8, 0, 1, 0));
	}

	#[test]
	fn m72_bit7_and_bit6_are_independent() {
		let mut m = b(72);
		power(&mut m);
		// Neither bit: no register change; sync still runs.
		let p = write(&mut m, 0x8000, 0x00);
		assert_eq!(rd(m.ptrs[0]), 0);
		assert_eq!(rd(m.ptrs[1]), 0);
		assert_eq!(p.len(), 3);
		// bit 7 only: preg = V & 0xF, creg untouched.
		let p = write(&mut m, 0x9000, 0x85);
		assert_eq!(rd(m.ptrs[0]), 5);
		assert_eq!(rd(m.ptrs[1]), 0);
		assert_eq!(p[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 5));
		assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
		// bit 6 only: creg = V & 0xF, preg untouched.
		write(&mut m, 0xA000, 0x4C);
		assert_eq!(rd(m.ptrs[0]), 5);
		assert_eq!(rd(m.ptrs[1]), 0x0C);
		// Both bits.
		write(&mut m, 0xB000, 0xCF);
		assert_eq!(rd(m.ptrs[0]), 0x0F);
		assert_eq!(rd(m.ptrs[1]), 0x0F);
		// High bits of V are masked off.
		write(&mut m, 0xFFFF, 0x80);
		assert_eq!(rd(m.ptrs[0]), 0);
		assert_eq!(rd(m.ptrs[1]), 0x0F);
		// resync maps preg/creg.
		let r = resync(&m);
		assert_eq!(r[0], (OpKind::SetPrg16 as u8, 0, 0x8000, 0));
		assert_eq!(r[1], (OpKind::SetPrg16 as u8, 0, 0xC000, !0u32));
		assert_eq!(r[2], (OpKind::SetChr8 as u8, 0, 0, 0x0F));
	}

	#[test]
	fn m75_six_windows_and_chr4_splice_bits() {
		let mut m = b(75);
		let p = power(&mut m);
		assert_eq!(
			&p[..],
			&[
				(OpKind::SetPrg8 as u8, 0, 0x8000, 0),
				(OpKind::SetPrg8 as u8, 0, 0xA000, 0),
				(OpKind::SetPrg8 as u8, 0, 0xC000, 0),
				(OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
				(OpKind::SetChr4 as u8, 0, 0x0000, 0),
				(OpKind::SetChr4 as u8, 0, 0x1000, 0),
				(OpKind::SetMirror as u8, 0, 1, 0),
				(OpKind::InstallWrite as u8, HANDLER_F01_M75_WRITE, 0x8000, 0xFFFF),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
			]
		);
		write(&mut m, 0x8000, 0x05);
		write(&mut m, 0xA000, 0x0A);
		write(&mut m, 0xC000, 0x15);
		assert_eq!(resync(&m)[0], (OpKind::SetPrg8 as u8, 0, 0x8000, 5));
		assert_eq!(resync(&m)[1], (OpKind::SetPrg8 as u8, 0, 0xA000, 0x0A));
		assert_eq!(resync(&m)[2], (OpKind::SetPrg8 as u8, 0, 0xC000, 0x15));
		// CREG registers are masked to 4 bits.
		write(&mut m, 0xE000, 0xFF);
		write(&mut m, 0xF000, 0xF3);
		assert_eq!(rd(off(m.ptrs[1], 0)), 0x0F);
		assert_eq!(rd(off(m.ptrs[1], 1)), 0x03);
		// MODE bits 1/2 splice into the 4 KiB CHR banks; bit 0 mirrors.
		let p = write(&mut m, 0x9000, 0x06);
		assert_eq!(rd(m.ptrs[0]), 0x06);
		assert_eq!(p[4], (OpKind::SetChr4 as u8, 0, 0x0000, 0x0F | 0x10));
		assert_eq!(p[5], (OpKind::SetChr4 as u8, 0, 0x1000, 0x03 | 0x10));
		assert_eq!(p[6], (OpKind::SetMirror as u8, 0, 1, 0));
		let p = write(&mut m, 0x9FFF, 0x05);
		assert_eq!(p[4], (OpKind::SetChr4 as u8, 0, 0x0000, 0x0F));
		assert_eq!(p[5], (OpKind::SetChr4 as u8, 0, 0x1000, 0x03 | 0x10));
		assert_eq!(p[6], (OpKind::SetMirror as u8, 0, 0, 0));
		// $B000 and $D000 are not register windows: no change, empty plan.
		let p = write(&mut m, 0xB000, 0x77);
		assert!(p.is_empty());
		let p = write(&mut m, 0xD000, 0x77);
		assert!(p.is_empty());
		assert_eq!(rd(m.ptrs[0]), 0x05);
	}

	#[test]
	fn m79_preg_window_and_creg_always_updates() {
		let mut m = b(79);
		power(&mut m);
		assert_eq!(rd(m.ptrs[1]), 0xFF);
		// $4100 latches PREG = (V >> 3) & 1 and CREG = V & 7.
		let p = write(&mut m, 0x4100, 0xFF);
		assert_eq!(rd(m.ptrs[1]), 1);
		assert_eq!(rd(m.ptrs[0]), 7);
		assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
		assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 7));
		// Other $4100-$5FFF addresses update only CREG.
		write(&mut m, 0x4101, 0x00);
		assert_eq!(rd(m.ptrs[1]), 1);
		assert_eq!(rd(m.ptrs[0]), 0);
		write(&mut m, 0x5FFF, 0x0A);
		assert_eq!(rd(m.ptrs[1]), 1);
		assert_eq!(rd(m.ptrs[0]), 2);
		// $8000+ updates only CREG as well.
		let p = write(&mut m, 0x8000, 0x05);
		assert_eq!(rd(m.ptrs[1]), 1);
		assert_eq!(rd(m.ptrs[0]), 5);
		assert_eq!(p[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
		assert_eq!(p[1], (OpKind::SetChr8 as u8, 0, 0, 5));
		// (V >> 3) & 1 == 0 clears PREG.
		write(&mut m, 0x4100, 0x10);
		assert_eq!(rd(m.ptrs[1]), 0);
		assert_eq!(rd(m.ptrs[0]), 0);
		write(&mut m, 0x4100, 0x08);
		assert_eq!(rd(m.ptrs[1]), 1);
		assert_eq!(resync(&m)[0], (OpKind::SetPrg32 as u8, 0, 0x8000, 1));
		assert_eq!(resync(&m)[1], (OpKind::SetChr8 as u8, 0, 0, 0));
	}

	#[test]
	fn m88_and_m154_share_the_cells_but_only_154_mirrors() {
		let mut m88 = b(88);
		let mut m154 = b(154);
		let p88 = power(&mut m88);
		let p154 = power(&mut m154);
		assert!(p88.iter().all(|o| o.0 != OpKind::SetMirror as u8));
		assert_eq!(p154[10], (OpKind::SetMirror as u8, 0, MI_0, 0));
		// Even writes: cmd = V & 7, mirror = V >> 6, MSync only.
		let p = write(&mut m88, 0x8000, 0xC5);
		assert_eq!(rd(m88.ptrs[0]), 5);
		assert_eq!(rd(m88.ptrs[1]), 3);
		assert!(p.is_empty(), "board 88 MSync emits nothing");
		let p = write(&mut m154, 0x8000, 0xC5);
		assert_eq!(rd(m154.ptrs[0]), 5);
		assert_eq!(rd(m154.ptrs[1]), 3);
		assert_eq!(p, vec![(OpKind::SetMirror as u8, 0, MI_0 + 1, 0)]);
		// Odd writes: reg[cmd] = V and Sync (no MSync).
		write(&mut m88, 0x8001, 0x0B);
		assert_eq!(m88.reg88(5), 0x0B);
		let p = write(&mut m88, 0x8001, 0x2A);
		assert_eq!(m88.reg88(5), 0x2A);
		assert_eq!(
			&p[..],
			&[
				(OpKind::SetChr2 as u8, 0, 0x0000, 0),
				(OpKind::SetChr2 as u8, 0, 0x0800, 0),
				(OpKind::SetChr1 as u8, 0, 0x1000, 0x40),
				(OpKind::SetChr1 as u8, 0, 0x1400, 0x40),
				(OpKind::SetChr1 as u8, 0, 0x1800, 0x40),
				(OpKind::SetChr1 as u8, 0, 0x1C00, 0x6A),
				(OpKind::SetPrg8 as u8, 0, 0x8000, 0),
				(OpKind::SetPrg8 as u8, 0, 0xA000, 0),
				(OpKind::SetPrg8 as u8, 0, 0xC000, !1u32),
				(OpKind::SetPrg8 as u8, 0, 0xE000, !0u32),
			]
		);
		// Mirror is the full V >> 6 byte, masked to bit 0 only by 154 MSync.
		write(&mut m154, 0x8000, 0x80);
		assert_eq!(rd(m154.ptrs[1]), 2);
		let r = resync(&m154);
		assert_eq!(*r.last().unwrap(), (OpKind::SetMirror as u8, 0, MI_0, 0));
		assert!(resync(&m88).iter().all(|o| o.0 != OpKind::SetMirror as u8));
		// Power clears reg[0..8) but keeps the fresh cmd/mirror zero.
		assert_eq!(m88.reg88(5), 0x2A);
		let mut m2 = b(88);
		write(&mut m2, 0x8000, 0x07);
		write(&mut m2, 0x8001, 0x99);
		power(&mut m2);
		assert_eq!(m2.reg88(7), 0);
		assert_eq!(m2.reg88(0), 0);
	}

	#[test]
	fn m108_reg_maps_6000_and_two_write_windows() {
		let mut m = b(108);
		let p = power(&mut m);
		assert_eq!(
			&p[..],
			&[
				(OpKind::SetPrg8 as u8, 0, 0x6000, 0),
				(OpKind::SetPrg32 as u8, 0, 0x8000, !0u32),
				(OpKind::SetChr8 as u8, 0, 0, 0),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0x7FFF),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x8000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M108_WRITE, 0x8000, 0x8FFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M108_WRITE, 0xF000, 0xFFFF),
			]
		);
		// REG is the full byte (not masked) and maps PRG8 $6000.
		let p = write(&mut m, 0xF000, 0xC3);
		assert_eq!(rd(m.ptrs[0]), 0xC3);
		assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0xC3));
		assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, !0u32));
		assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
		write(&mut m, 0x8FFF, 0x0A);
		assert_eq!(rd(m.ptrs[0]), 0x0A);
		let r = resync(&m);
		assert_eq!(r[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 0x0A));
	}

	#[test]
	fn m120_only_41ff_latches_reg_and_prg32_is_fixed_at_2() {
		let mut m = b(120);
		let p = power(&mut m);
		assert_eq!(
			&p[..],
			&[
				(OpKind::SetPrg8 as u8, 0, 0x6000, 0),
				(OpKind::SetPrg32 as u8, 0, 0x8000, 2),
				(OpKind::SetChr8 as u8, 0, 0, 0),
				(OpKind::InstallRead as u8, HANDLER_CART_BR, 0x6000, 0xFFFF),
				(OpKind::InstallWrite as u8, HANDLER_F01_M120_WRITE, 0x4100, 0x5FFF),
			]
		);
		let p = write(&mut m, 0x41FF, 0xFF);
		assert_eq!(rd(m.ptrs[0]), 7);
		assert_eq!(p[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 7));
		assert_eq!(p[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 2));
		assert_eq!(p[2], (OpKind::SetChr8 as u8, 0, 0, 0));
		for addr in [0x4100u32, 0x41FE, 0x4200, 0x5FFF, 0x6000] {
			let p = write(&mut m, addr, 0x01);
			assert!(p.is_empty(), "addr {addr:#x} must not change the reg");
			assert_eq!(rd(m.ptrs[0]), 7);
		}
		write(&mut m, 0x41FF, 0xF8);
		assert_eq!(rd(m.ptrs[0]), 0);
		write(&mut m, 0x41FF, 0x0D);
		assert_eq!(rd(m.ptrs[0]), 5);
		let r = resync(&m);
		assert_eq!(r[0], (OpKind::SetPrg8 as u8, 0, 0x6000, 5));
		assert_eq!(r[1], (OpKind::SetPrg32 as u8, 0, 0x8000, 2));
	}

	#[test]
	fn snapshot_is_the_16_byte_strategy_a_body_for_every_board() {
		for board in [62u32, 71, 72, 75, 79, 88, 154, 108, 120] {
			let mut s = spec(board);
			s.mirror = 1;
			s.wram_size_hdr = 0x11223344;
			s.bat_wram_hdr = 0x55667788;
			let m = F01::new(s).unwrap();
			assert_eq!(m.state_len(), 16);
			let mut dst = [0xAAu8; 16];
			assert_eq!(m.snapshot_into(&mut dst).unwrap(), 16);
			assert_eq!(&dst[0..4], &board.to_le_bytes());
			assert_eq!(&dst[4..8], &1u32.to_le_bytes());
			assert_eq!(&dst[8..12], &0x11223344u32.to_le_bytes());
			assert_eq!(&dst[12..16], &0x55667788u32.to_le_bytes());
			let mut short = [0u8; 8];
			assert_eq!(m.snapshot_into(&mut short).err(), Some(MapperError::BadState));
		}
	}

	#[test]
	fn resync_reapplies_every_board_state() {
		for board in [62u32, 71, 72, 75, 79, 88, 154, 108, 120] {
			let m = b(board);
			let r = resync(&m);
			assert!(!r.is_empty(), "board {board} resync emits a plan");
			assert!(
				r.iter().all(|o| o.0 != OpKind::InstallWrite as u8 && o.0 != OpKind::InstallRead as u8),
				"board {board} resync installs no handlers"
			);
		}
	}
}
