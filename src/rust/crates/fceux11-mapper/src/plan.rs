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
pub const MAX_PLAN_OPS: usize = 32;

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
    /// `setmirrorw(a, b, c, d)` — the four page indices packed one per byte
    /// in argument order: `v0 | v1 << 8 | v2 << 16 | v3 << 24`.
    ///
    /// Wired by P1-4 (the executor refused this kind until then; see the P1-4
    /// delivery note for the explicit override of the earlier "keep refusing"
    /// ruling). Use [`PlanOp::set_mirror_w`] to pack it.
    SetMirrorW = 9,
    /// `setntamem(pointer, ram, page)` — the memory to map is a
    /// [memory source](MEM_WRAM): `aux` selects the source (wram / cell /
    /// CHR chip 0 / NTARAM), `a` is the byte offset inside it and `b` is
    /// `page | ram << 8` (page 0..=3). Use [`PlanOp::set_nta_mem`].
    ///
    /// Wired by P1-4 (see [`OpKind::SetMirrorW`]).
    SetNtaMem = 10,
    /// `SetReadHandler(a /*start*/, b /*end*/, handler(aux))`
    InstallRead = 11,
    /// `SetWriteHandler(a /*start*/, b /*end*/, handler(aux))`
    InstallWrite = 12,
    /// `FCEU_CheatAddRAM(a /*pages*/, b /*addr*/)` — since P1-4 `aux`
    /// is a [memory source](MEM_WRAM) (0 = the context WRAM, 1+k = cell k)
    /// and the high 24 bits of `a` carry a byte offset inside that buffer:
    /// `a = pages | offset << 8`. `aux == 0, offset == 0` is the pre-P1-4
    /// encoding, so every existing board emits byte-identical ops. Use
    /// [`PlanOp::cheat_ram`].
    CheatRam = 13,
    /// `setchr8r(aux /*chip*/, b /*bank*/)` — the 8 KiB CHR window of a chip
    /// other than the default, with no address argument.
    ///
    /// Added by P3-0 前置 A. It is the one engine call the remaining datalatch
    /// boards need that the original 13 kinds could not express (mapper 29's
    /// `M29Sync` is the only one in this family), and the "no legacy islands"
    /// rule leaves no room for keeping that board on the C++ side instead.
    SetChr8r = 14,
    /// `SetupCartCHRMapping(aux /*chip*/, a /*size*/, b /*writable*/)` —
    /// re-apply the CHR mapping of a chip with the buffer it already has,
    /// flipping the write-protection flag.
    ///
    /// Added by the addrlatch P1-e (D5). Mapper 227's `M227Sync` calls
    /// `SetupCartCHRMapping(0, chr_ptr[0], 0x2000, writable)` on **every**
    /// sync, with `writable` depending on the latch value and on the board's
    /// battery flag — the one engine call the family needs that the existing
    /// op table cannot express.
    SetChrMappingWritable = 15,
    /// `setchr1r(aux /*chip*/, a /*addr*/, b /*bank*/)`
    ///
    /// MMC3 framework expansion P1-a (Q3/Q4 = a): the four mapping kinds the
    /// MMC3 family needs that the 15-kind table could not express.
    SetChr1r = 16,
    /// `setchr2(a /*addr*/, b /*bank*/)`
    SetChr2 = 17,
    /// `setchr4r(aux /*chip*/, a /*addr*/, b /*bank*/)`
    SetChr4r = 18,
    /// `setprg4r(aux /*chip*/, a /*addr*/, b /*bank*/)`
    SetPrg4r = 19,
    /// `X6502_IRQBegin(aux)` — Rust asks the C++ executor to assert an IRQ
    /// line; it never calls the CPU directly (r3 = a: event channel in Rust).
    IrqBegin = 20,
    /// `X6502_IRQEnd(aux)`
    IrqEnd = 21,
    /// `SetupCartPRGMapping(chip, pointer, size, ram)` — (re)register a PRG
    /// chip over a buffer Rust owns (the context WRAM or a state cell).
    ///
    /// Added by P1-4 (G7: runtime chip / buffer allocation had no op). Legacy
    /// boards allocate their banked WRAM / Flash with `FCEU_gmalloc` and map
    /// it with `SetupCartPRGMapping(0x10, buf, size, 1)`; in Rust the buffer
    /// is the context WRAM or a `StateCells` cell, and this op points a chip
    /// at it. `aux` = chip, `a` = [memory source](MEM_WRAM) (wram or a
    /// cell only), `b` = `size | ram << 31`. Use
    /// [`PlanOp::setup_prg_mapping`].
    SetupPrgMapping = 22,
    /// `SetupCartCHRMapping(chip, pointer, size, ram)` — the CHR counterpart
    /// of [`OpKind::SetupPrgMapping`] (same field packing). Use
    /// [`PlanOp::setup_chr_mapping`].
    SetupChrMapping = 23,
    /// `setprg16r(aux /*chip*/, a /*addr*/, b /*bank*/)` — chip-selectable
    /// 16 KiB PRG mapping. Added by P3 batch 1 (F05 supervision, mapper 53)
    /// because op 3 (`SetPrg16`) only maps chip 0; additive numbering.
    SetPrg16r = 24,
    /// `setprg32r(aux /*chip*/, a /*addr*/, b /*bank*/)` — chip-selectable
    /// 32 KiB PRG mapping. Added by P3 batch 1 (F05 supervision, mapper 53);
    /// additive numbering.
    SetPrg32r = 25,
    /// `setchr2r(aux /*chip*/, a /*addr*/, b /*bank*/)` — chip-selectable
    /// 2 KiB CHR mapping. Added by P3 batch 2 prep (mapper 77); additive.
    SetChr2r = 26,
    /// `setprg2r(aux /*chip*/, a /*addr*/, b /*bank*/)` — chip-selectable
    /// 2 KiB PRG mapping. Added by P3 batch 2 (origF04); additive.
    SetPrg2r = 27,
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

/// Handler id for the shared C++ `CartBROB` open-bus read handler.
///
/// This is the addrlatch family's default read handler (and what legacy
/// `Latch_Init`'s `defread` falls back to when no custom read function is
/// given). It deliberately does **not** use id 0: the executor special-cases
/// id 0 to the engine's `CartBR` before consulting a family table, so an
/// open-bus handler has to be a real table entry.
pub const HANDLER_CART_BROB: u8 = 16;

/// Handler id for the addrlatch family's write handler.
///
/// The addrlatch boards install this on their `$8000-$FFFF` window: legacy
/// `LatchWrite` stores the **address** (not the value) in the 16-bit latch
/// and re-syncs through the board profile.
pub const HANDLER_ADDRLATCH_WRITE: u8 = 21;

/// Handler id for mapper 60 BMCD1038's read handler.
pub const HANDLER_ADDRLATCH_BMCD1038_READ: u8 = 17;

/// Handler id for UNIF `43272`'s read handler.
pub const HANDLER_ADDRLATCH_UNL43272_READ: u8 = 18;

/// Handler id for mapper 59's read handler.
pub const HANDLER_ADDRLATCH_M59_READ: u8 = 19;

/// Handler id for mapper 212's read handler.
pub const HANDLER_ADDRLATCH_M212_READ: u8 = 20;

/// Handler id for the engine's `ANull` open-bus read handler.
///
/// Mapper 49 installs it with `SetReadHandler(0x6000, 0x7FFF, 0)` (legacy
/// `fceu.cpp` turns a null function into `ANull`).  Additive: the 16+ segment
/// keeps every earlier id frozen.
pub const HANDLER_ANULL: u8 = 22;

/// MMC3 CMD write handler (`MMC3_CMDWrite`, $8000-$BFFF window).
pub const HANDLER_MMC3_CMD_WRITE: u8 = 23;
/// MMC3 IRQ write handler (`MMC3_IRQWrite`, $C000-$FFFF window).
pub const HANDLER_MMC3_IRQ_WRITE: u8 = 24;
/// MMC3 KT-008 hack write handler (`KT008HackWrite`, $5000-$5FFF window).
pub const HANDLER_MMC3_KT008_WRITE: u8 = 25;
/// Mapper 134 board write handler (`M134Write`, exact $6001).
pub const HANDLER_MMC3_M134_WRITE: u8 = 26;

// MMC3 framework expansion P3/P4: one handler id per legacy write / read
// handler function (27..=54). Keeping them distinct preserves the engine's
// handler identities (`GetWriteHandler` checks in mapper_load_test and the
// per-board handler tables in the C++ bridge).
pub const HANDLER_MMC3_M12_WRITE: u8 = 27;
pub const HANDLER_MMC3_M37_WRITE: u8 = 28;
pub const HANDLER_MMC3_M44_WRITE: u8 = 29;
pub const HANDLER_MMC3_M45_WRITE: u8 = 30;
pub const HANDLER_MMC3_M47_WRITE: u8 = 31;
pub const HANDLER_MMC3_M49_WRITE: u8 = 32;
pub const HANDLER_MMC3_M52_WRITE: u8 = 33;
pub const HANDLER_MMC3_M114_WRITE: u8 = 34;
pub const HANDLER_MMC3_M114_EX_WRITE: u8 = 35;
pub const HANDLER_MMC3_M115_WRITE: u8 = 36;
pub const HANDLER_MMC3_M196_WRITE: u8 = 37;
pub const HANDLER_MMC3_M196_WRITE_LO: u8 = 38;
pub const HANDLER_MMC3_UNLMALISB_WRITE: u8 = 39;
pub const HANDLER_MMC3_M205_WRITE: u8 = 40;
pub const HANDLER_MMC3_GN45_WRITE0: u8 = 41;
pub const HANDLER_MMC3_GN45_WRITE1: u8 = 42;
pub const HANDLER_MMC3_M249_WRITE: u8 = 43;
pub const HANDLER_MMC3_M250_WRITE: u8 = 44;
pub const HANDLER_MMC3_M250_IRQ_WRITE: u8 = 45;
pub const HANDLER_MMC3_M254_WRITE: u8 = 46;
pub const HANDLER_MMC3_M406_CMD_WRITE: u8 = 47;
pub const HANDLER_MMC3_M406_IRQ_WRITE: u8 = 48;
pub const HANDLER_MMC3_MMC6_WRITE: u8 = 49;
pub const HANDLER_MMC3_M12_READ: u8 = 50;
pub const HANDLER_MMC3_M45_READ: u8 = 51;
pub const HANDLER_MMC3_M115_READ: u8 = 52;
pub const HANDLER_MMC3_M254_WRAM_READ: u8 = 53;
pub const HANDLER_MMC3_MMC6_READ: u8 = 54;

// External MMC3-derived boards (external plan P1, 2026-12-23): the three
// group-1 boards' own handlers. 55..=59 are additive -- no existing id
// changes, and the C++ side asserts every id (mapper_rust_exec.cpp).
pub const HANDLER_MMC3_6035052_WRITE: u8 = 55;
pub const HANDLER_MMC3_6035052_READ: u8 = 56;
pub const HANDLER_MMC3_A9746_WRITE: u8 = 57;
pub const HANDLER_MMC3_KOF97_CMD_WRITE: u8 = 58;
pub const HANDLER_MMC3_KOF97_IRQ_WRITE: u8 = 59;

// External MMC3-derived boards (external plan P2, group 2): 60..=65.
pub const HANDLER_MMC3_158B_PROT_WRITE: u8 = 60;
pub const HANDLER_MMC3_158B_PROT_READ: u8 = 61;
pub const HANDLER_MMC3_189_WRITE: u8 = 62;
pub const HANDLER_MMC3_208_WRITE: u8 = 63;
pub const HANDLER_MMC3_208_PROT_WRITE: u8 = 64;
pub const HANDLER_MMC3_F15_WRITE: u8 = 65;

// External MMC3-derived boards (external plan P2b, group 2 remainder):
// 66..=71.
pub const HANDLER_MMC3_H2288_LO_WRITE: u8 = 66;
pub const HANDLER_MMC3_H2288_HI_WRITE: u8 = 67;
pub const HANDLER_MMC3_SA9602B_WRITE: u8 = 68;
pub const HANDLER_MMC3_SHERO_WRITE: u8 = 69;
pub const HANDLER_MMC3_SHERO_READ: u8 = 70;
pub const HANDLER_MMC3_SL1632_WRITE: u8 = 71;

// External MMC3-derived boards (external plan P3, group 3): 72..=73.
pub const HANDLER_MMC3_8IN1_WRITE: u8 = 72;
pub const HANDLER_MMC3_830118C_WRITE: u8 = 73;

// External MMC3-derived boards (external plan P3b): 74..=79.
pub const HANDLER_MMC3_M121_WRITE: u8 = 74;
pub const HANDLER_MMC3_M121_LO_WRITE: u8 = 75;
pub const HANDLER_MMC3_M187_LO_WRITE: u8 = 76;
pub const HANDLER_MMC3_M187_8000_WRITE: u8 = 77;
pub const HANDLER_MMC3_M187_8001_WRITE: u8 = 78;
pub const HANDLER_MMC3_M199_WRITE: u8 = 79;
pub const HANDLER_MMC3_M121_READ: u8 = 80;
pub const HANDLER_MMC3_M187_READ: u8 = 81;

// External MMC3-derived boards (external plan P3b2): 82..=86.
pub const HANDLER_MMC3_411120C_WRITE: u8 = 82;
pub const HANDLER_MMC3_1024CA1_WRITE: u8 = 83;
pub const HANDLER_MMC3_SUPER24_WRITE: u8 = 84;
pub const HANDLER_MMC3_8237_WRITE: u8 = 85;
pub const HANDLER_MMC3_8237_EX_WRITE: u8 = 86;

// External MMC3-derived boards (external plan P3c): 87..=89.
pub const HANDLER_MMC3_HPXX_WRITE: u8 = 87;
pub const HANDLER_MMC3_HPXX_HI_WRITE: u8 = 88;
pub const HANDLER_MMC3_HPXX_READ: u8 = 89;

// External MMC3-derived boards (external plan P3c-2): 90..=93.
pub const HANDLER_MMC3_T2271_LO_WRITE: u8 = 90;
pub const HANDLER_MMC3_T2271_READ: u8 = 91;
pub const HANDLER_MMC3_FK23C_WRITE: u8 = 92;
pub const HANDLER_MMC3_FK23C_HI_WRITE: u8 = 93;

// External MMC3-derived boards (external plan P3d-1): 94..=96.
pub const HANDLER_MMC3_BMC810131C_WRITE: u8 = 94;
pub const HANDLER_MMC3_BMW8544_WRITE: u8 = 95;
pub const HANDLER_MMC3_BMW8544_READ: u8 = 96;

// External MMC3-derived boards (external plan P3d-2a): 97..=98.
pub const HANDLER_MMC3_BS4XXXR_LO_WRITE: u8 = 97;
pub const HANDLER_MMC3_BS4XXXR_HI_WRITE: u8 = 98;

// External MMC3-derived boards (external plan P3d-2b): 99..=101.
pub const HANDLER_MMC3_AA6023_WRAM_WRITE: u8 = 99;
pub const HANDLER_MMC3_AA6023_WRITE: u8 = 100;
pub const HANDLER_MMC3_AA6023_FLASH_WRITE: u8 = 101;

// mapper 90 (P2-1): the 8 legacy write handlers, the 8+1 handler ids are a
// contiguous frozen block; 110 is reserved (no legacy handler exists for it)
// and 111 is M90TekRead.  Additive: ids 0..=101 never move.
pub const HANDLER_M90_TEK_WRITE: u8 = 102;
pub const HANDLER_M90_PRG_WRITE: u8 = 103;
pub const HANDLER_M90_CHRLOW_WRITE: u8 = 104;
pub const HANDLER_M90_CHRHI_WRITE: u8 = 105;
pub const HANDLER_M90_NT_WRITE: u8 = 106;
pub const HANDLER_M90_IRQ_WRITE: u8 = 107;
pub const HANDLER_M90_MODE_WRITE: u8 = 108;
pub const HANDLER_M90_DUMMY_WRITE: u8 = 109;
pub const HANDLER_M90_RESERVED: u8 = 110;
pub const HANDLER_M90_TEK_READ: u8 = 111;
/// Handler id for the vrc6 (mapper 24) write handler — legacy `VRC6Write`
/// plus `VRC6SW` (P2-2 pilot).
///
/// Additive only: the 102..=111 block is reserved for the mapper 90 family
/// (P2-1), and no existing handler id moves.  The handler is installed on
/// `$8000-$FFFF`; `$6000-$7FFF` keeps the engine `CartBW` (id 0) and
/// `$6000-$FFFF` reads stay `CartBR` (id 0).
pub const HANDLER_VRC6_WRITE: u8 = 112;

// mapper family F01 (P3 batch 1): the 8 board write handlers, ids 113..=120.
// Additive: no existing handler id moves; all F01 read windows use CartBR
// (id 0) and need no read handler.
pub const HANDLER_F01_M62_WRITE: u8 = 113;
pub const HANDLER_F01_M71_WRITE: u8 = 114;
pub const HANDLER_F01_M72_WRITE: u8 = 115;
pub const HANDLER_F01_M75_WRITE: u8 = 116;
pub const HANDLER_F01_M79_WRITE: u8 = 117;
pub const HANDLER_F01_M88_WRITE: u8 = 118;
pub const HANDLER_F01_M108_WRITE: u8 = 119;
pub const HANDLER_F01_M120_WRITE: u8 = 120;
// F05 family (P3 batch 1): mappers 27 / 36 / 41 / 46 / 51 / 53 / 57 / 170.
// The contiguous additive block 121..=136 (13 write ids, 3 read ids); the
// pre-existing 0..=112 ids never move.
pub const HANDLER_F05_M27_WRITE_A: u8 = 121;
pub const HANDLER_F05_M27_WRITE_B: u8 = 122;
pub const HANDLER_F05_M36_WRITE: u8 = 123;
pub const HANDLER_F05_M36_READ: u8 = 124;
pub const HANDLER_F05_M41_WRITE0: u8 = 125;
pub const HANDLER_F05_M41_WRITE1: u8 = 126;
pub const HANDLER_F05_M46_WRITE0: u8 = 127;
pub const HANDLER_F05_M46_WRITE1: u8 = 128;
pub const HANDLER_F05_M51_WRITE_MODE: u8 = 129;
pub const HANDLER_F05_M51_WRITE_BANK: u8 = 130;
pub const HANDLER_F05_M53_WRITE_LO: u8 = 131;
pub const HANDLER_F05_M53_WRITE_HI: u8 = 132;
pub const HANDLER_F05_M57_READ: u8 = 133;
pub const HANDLER_F05_M57_WRITE: u8 = 134;
pub const HANDLER_F05_M170_WRITE: u8 = 135;
pub const HANDLER_F05_M170_READ: u8 = 136;

// F15 (P3 batch 1): boards 33 / 48 / 91 / 116 (+ UNIF SL12).  Six write
// handlers, additive after the frozen 112; no custom read handler exists.
pub const HANDLER_F15_M33_WRITE: u8 = 137;
pub const HANDLER_F15_M48_WRITE: u8 = 138;
pub const HANDLER_F15_M91_WRITE0: u8 = 139;
pub const HANDLER_F15_M91_WRITE1: u8 = 140;
pub const HANDLER_F15_SL12_MODE_WRITE: u8 = 141;
pub const HANDLER_F15_SL12_WRITE: u8 = 142;

/// Handler id for mapper 168 (F47, P3 batch 1) B000 write handler.
///
/// Additive only: the 102..=142 block is already taken; 143 / 144 are the
/// F47 allocation and no existing handler id moves.
pub const HANDLER_F47_M168_WRITE: u8 = 143;
/// Handler id for mapper 168 (F47, P3 batch 1) shared dummy write handler
/// (4020-7FFF, F000, F080).
pub const HANDLER_F47_M168_DUMMY: u8 = 144;

/// Handler id for mapper 188 (F48) 8000-FFFF write - legacy M188Write
/// (latche = V; Sync()), P3 batch 1.  Globally pre-allocated ids 145 / 146;
/// the 113..=144 gap belongs to the other batch-1 families.
pub const HANDLER_F48_M188_WRITE: u8 = 145;
/// Handler id for mapper 188 (F48) 6000-7FFF read - legacy ExtDev
/// (always returns 3; implemented as a C++ thunk in mapper_f48_rust.cpp).
pub const HANDLER_F48_M188_EXTDEV_READ: u8 = 146;

/// Handler id for mapper 222 (origF40, P3 batch 2 pilot) $8000-$FFFF write -
/// legacy M222Write.  Globally pre-allocated id 225; additive.
pub const HANDLER_P3_F40_WRITE: u8 = 225;
/// Handler id for mapper 471 (origF41, P3 batch 2 pilot) $8000-$FFFF write -
/// legacy Write.  Globally pre-allocated id 226; additive.
pub const HANDLER_P3_F41_WRITE: u8 = 226;

// origF02 family (P3 batch 2 worker A): boards 151 / 166 / 167 / 206 / 226 /
// 233 / 230 / 244 / 354 / UNIF 600.  The contiguous additive block 147..=154
// (one write id per legacy Init body); 0..=146 and 225..=226 never move.
pub const HANDLER_F02_M151_WRITE: u8 = 147;
pub const HANDLER_F02_M166_WRITE: u8 = 148;
pub const HANDLER_F02_M206_WRITE: u8 = 149;
pub const HANDLER_F02_M226_WRITE: u8 = 150;
pub const HANDLER_F02_M230_WRITE: u8 = 151;
pub const HANDLER_F02_M244_WRITE: u8 = 152;
pub const HANDLER_F02_M354_WRITE: u8 = 153;
pub const HANDLER_F02_M12IN1_WRITE: u8 = 154;

/// origF03 (80013-B) handler id 155; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_80013B_WRITE: u8 = 155;

/// origF03 (ax5705) handler id 156; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_AX5705_WRITE: u8 = 156;

/// origF03 (bb) handler id 157; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_BB_WRITE: u8 = 157;

/// origF03 (bs-5) handler id 158; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_BS5_WRITE: u8 = 158;

/// origF03 (eh8813a) handler id 159; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_EH8813A_WRITE: u8 = 159;

/// origF03 (eh8813a read) handler id 160; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_EH8813A_READ: u8 = 160;

/// origF03 (gs-2004) handler id 161; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_GS2004_WRITE: u8 = 161;

/// origF03 (gs-2013) handler id 162; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_GS2013_WRITE: u8 = 162;

/// origF03 (hp898f) handler id 163; globally pre-allocated 155..=163.
pub const HANDLER_P3_F03_HP898F_WRITE: u8 = 163;

/// origF04 (KS7016) handler id 164; globally pre-allocated 164..=168.
pub const HANDLER_P3_F04_KS7016_WRITE: u8 = 164;

/// origF04 (KS7031) handler id 165; globally pre-allocated 164..=168.
pub const HANDLER_P3_F04_KS7031_WRITE: u8 = 165;

/// origF04 (KS7057) handler id 166; globally pre-allocated 164..=168.
pub const HANDLER_P3_F04_KS7057_WRITE: u8 = 166;

/// origF04 (LE05) handler id 167; globally pre-allocated 164..=168.
pub const HANDLER_P3_F04_LE05_WRITE: u8 = 167;

/// origF04 (T-262) handler id 168; globally pre-allocated 164..=168.
pub const HANDLER_P3_F04_T262_WRITE: u8 = 168;

// origF06 family (P3 batch 2 worker A): boards 175 / 193 / 221 / 232 / 234
// and UNIF sentinels 601 (AC08) / 602 (BMC 64-in-1 no-repeat) / 603 (KS7010).
// The contiguous additive block 169..=183 (15 ids: 3 read + 12 write);
// 0..=154 and 225..=226 never move.
pub const HANDLER_F06_M175_READ: u8 = 169;
pub const HANDLER_F06_M175_WRITE1: u8 = 170;
pub const HANDLER_F06_M175_WRITE2: u8 = 171;
pub const HANDLER_F06_M193_WRITE: u8 = 172;
pub const HANDLER_F06_M221_WRITE_CMD: u8 = 173;
pub const HANDLER_F06_M221_WRITE_BANK: u8 = 174;
pub const HANDLER_F06_M232_WRITE_BANK: u8 = 175;
pub const HANDLER_F06_M232_WRITE_PREG: u8 = 176;
pub const HANDLER_F06_M234_READ_BANK: u8 = 177;
pub const HANDLER_F06_M234_READ_PREG: u8 = 178;
pub const HANDLER_F06_AC08_MIRR: u8 = 179;
pub const HANDLER_F06_AC08_WRITE: u8 = 180;
pub const HANDLER_F06_BMC64_WRITE_LO: u8 = 181;
pub const HANDLER_F06_BMC64_WRITE_HI: u8 = 182;
pub const HANDLER_F06_KS7010_WRITE: u8 = 183;

// origF07 family (P3 batch 2 worker A): board 604 (UNIF KS7013B).  The
// contiguous additive block 184..=185; 0..=154 and 225..=226 never move.
pub const HANDLER_F07_KS7013B_LO_WRITE: u8 = 184;
pub const HANDLER_F07_KS7013B_HI_WRITE: u8 = 185;

// P3 batch 2 worker B, origF11 (current generator F09): pre-allocated handler
// ids 186..=199 (legacy boards 28 / 132 / 172 / 173 / 216 / 225 / 255 / 228).
// Additive: no existing handler id moves.
pub const HANDLER_P3B_F11_M28_WRITE_EXP: u8 = 186;
pub const HANDLER_P3B_F11_M28_WRITE_PRG: u8 = 187;
pub const HANDLER_P3B_F11_M22211_WRITE_LO: u8 = 188;
pub const HANDLER_P3B_F11_M22211_WRITE_HI: u8 = 189;
pub const HANDLER_P3B_F11_M22211_READ_LO: u8 = 190;
pub const HANDLER_P3B_F11_M216_WRITE_5000: u8 = 191;
pub const HANDLER_P3B_F11_M216_WRITE_HI: u8 = 192;
pub const HANDLER_P3B_F11_M216_READ_5000: u8 = 193;
pub const HANDLER_P3B_F11_M225_WRITE_LO: u8 = 194;
pub const HANDLER_P3B_F11_M225_WRITE: u8 = 195;
pub const HANDLER_P3B_F11_M225_READ_LO: u8 = 196;
pub const HANDLER_P3B_F11_M228_WRITE_RAM: u8 = 197;
pub const HANDLER_P3B_F11_M228_READ_RAM: u8 = 198;
pub const HANDLER_P3B_F11_M228_WRITE: u8 = 199;

// P3 batch 2 worker B, origF12 (current generator F10): pre-allocated handler
// ids 200..=206 (legacy boards 31 / 235 / 605 / 606 / 607).  Additive: no
// existing handler id moves.
pub const HANDLER_P3B_F12_M31_WRITE: u8 = 200;
pub const HANDLER_P3B_F12_M235_WRITE: u8 = 201;
pub const HANDLER_P3B_F12_M235_READ: u8 = 202;
pub const HANDLER_P3B_F12_UNL8157_WRITE: u8 = 203;
pub const HANDLER_P3B_F12_UNL8157_READ: u8 = 204;
pub const HANDLER_P3B_F12_BMC70IN1_WRITE: u8 = 205;
pub const HANDLER_P3B_F12_BMC70IN1_READ: u8 = 206;

// P3 batch 2 worker B, origF14 (current generator F12): pre-allocated handler
// ids 207..=209 (legacy boards 117 / 183 / 608 (UNIF TF1201)).  Additive: no
// existing handler id moves.
pub const HANDLER_P3B_F14_M117_WRITE: u8 = 207;
pub const HANDLER_P3B_F14_M183_WRITE: u8 = 208;
pub const HANDLER_P3B_F14_UNLTF1201_WRITE: u8 = 209;

/// Handler id for origF19 (P3 batch 2 worker C) $8000-$FFFF write -
/// legacy MWrite (181/185) / BMC13in1JY110Write (UNIF 13in1JY110, board
/// 609).  Globally pre-allocated id 210; additive.
pub const HANDLER_P3_F19_WRITE: u8 = 210;

/// Handler id for origF20 (P3 batch 2 worker C) iNES 77 $8000-$FFFF write -
/// legacy M77Write.  Globally pre-allocated id 211; additive.
pub const HANDLER_P3_F20_M77_WRITE: u8 = 211;

/// Handler id for origF20 (P3 batch 2 worker C) UNIF Ghostbusters63in1 (board
/// 610) $8000-$FFFF write - legacy BMCGhostbusters63in1Write.  Globally
/// pre-allocated id 212; additive.
pub const HANDLER_P3_F20_GHOST_WRITE: u8 = 212;

/// Handler id for origF20 (P3 batch 2 worker C) UNIF Ghostbusters63in1 (board
/// 610) $8000-$FFFF read - legacy BMCGhostbusters63in1Read (bank == 1 returns
/// the CPU data bus).  Globally pre-allocated id 213; additive.
pub const HANDLER_P3_F20_GHOST_READ: u8 = 213;

// origF21 (P3 batch 2 worker C): iNES 103 + UNIF KS7030 (board code 611).
// Pre-allocated ids 214..=224; additive.
/// iNES 103 RAM write `$6000-$7FFF` (legacy M103RamWrite0).
pub const HANDLER_P3_F21_M103_RAM_WRITE0: u8 = 214;
/// iNES 103 RAM write `$B800-$D7FF` (legacy M103RamWrite1).
pub const HANDLER_P3_F21_M103_RAM_WRITE1: u8 = 215;
/// iNES 103 register write `$8000-$8FFF` -> reg0 = V & 0xf (M103Write0).
pub const HANDLER_P3_F21_M103_WRITE0: u8 = 216;
/// iNES 103 register write `$E000-$EFFF` -> reg1 = (V >> 3) & 1 (M103Write1).
pub const HANDLER_P3_F21_M103_WRITE1: u8 = 217;
/// iNES 103 register write `$F000-$FFFF` -> reg2 = V (M103Write2).
pub const HANDLER_P3_F21_M103_WRITE2: u8 = 218;
/// UNIF KS7030 RAM/CartBW write `$6000-$7FFF` (UNLKS7030RamWrite0).
pub const HANDLER_P3_F21_KS7030_RAM_WRITE0: u8 = 219;
/// UNIF KS7030 RAM/CartBW write `$B800-$D7FF` (UNLKS7030RamWrite1).
pub const HANDLER_P3_F21_KS7030_RAM_WRITE1: u8 = 220;
/// UNIF KS7030 register write `$8000-$8FFF` -> reg0 = A & 7 (UNLKS7030Write0).
pub const HANDLER_P3_F21_KS7030_WRITE0: u8 = 221;
/// UNIF KS7030 register write `$9000-$9FFF` -> reg1 = A & 15 (UNLKS7030Write1).
pub const HANDLER_P3_F21_KS7030_WRITE1: u8 = 222;
/// UNIF KS7030 RAM/CartBR read `$6000-$7FFF` (UNLKS7030RamRead0).
pub const HANDLER_P3_F21_KS7030_RAM_READ0: u8 = 223;
/// UNIF KS7030 RAM/CartBR read `$B800-$D7FF` (UNLKS7030RamRead1).
pub const HANDLER_P3_F21_KS7030_RAM_READ1: u8 = 224;

// origF43 (P3 batch 2 worker C): UNIF RT-01 (board code 612).  Pre-allocated
// id 227; additive.
/// UNIF RT-01 `$8000-$FFFF` read handler (legacy UNLRT01Read: weak bits at
/// `$CE80-$CEFF` and `$FE80-$FEFF`, otherwise CartBR).
pub const HANDLER_P3_F43_READ: u8 = 227;

// origF44 (P3 batch 2 worker C): UNIF DREAMTECH01 (board code 613).
// Pre-allocated id 228; additive.
/// UNIF DREAMTECH01 `$5020` write handler (legacy DREAMWrite: latche = V & 7,
/// then Sync()).
pub const HANDLER_P3_F44_WRITE: u8 = 228;

// origF45 (P3 batch 2 worker C): UNIF NovelDiamond9999999in1 (board code 614).
// Pre-allocated id 229; additive.
/// UNIF NovelDiamond9999999in1 `$8000-$FFFF` write handler (legacy NovelWrite:
/// latch = A & 0xFF, then DoNovel()).
pub const HANDLER_P3_F45_WRITE: u8 = 229;

// origF49 (P3 batch 2 worker C): UNIF SB-2000 (board code 616).  Pre-allocated
// ids 230..=231; additive.  Within the pair READ = 230, WRITE = 231.
/// UNIF SB-2000 `$4020-$5FFF` read handler (legacy UNLSB2000Read: `$4033`
/// clears the frame-counter IRQ line and returns `$FF`; every other address
/// prints "unk read" and returns `$FF`).
pub const HANDLER_P3_F49_READ: u8 = 230;
/// UNIF SB-2000 `$4020-$5FFF` write handler (legacy UNLSB2000Write: `$4027`
/// PCM writes are a C++ thunk side effect on the APU bus; `$4032` masks
/// IRQa; `$4040-$4047` store preg[A & 7] and Sync(); everything else is an
/// empty plan).
pub const HANDLER_P3_F49_WRITE: u8 = 231;


/// Memory source id: the context's WRAM buffer (`MapperInit::wram`).
///
/// # Memory sources (P1-4)
///
/// The buffer-taking ops (10 `SetNtaMem`, 13 `CheatRam`, 22
/// `SetupPrgMapping`, 23 `SetupChrMapping`) carry a one-byte source id in
/// `aux` (op 22/23: in `a`) that the C++ executor resolves to a pointer:
///
/// | id | buffer | ops |
/// |---|---|---|
/// | 0 | context WRAM | 10, 13, 22, 23 |
/// | 1..=24 | per-context state cell `id - 1` | 10, 13, 22, 23 |
/// | 254 | CHR chip 0's current buffer | 10 |
/// | 255 | the engine's NTARAM (2 KiB) | 10 |
///
/// Any other id, an id naming a cell the context does not own, or an engine
/// buffer in an op that does not accept it is a hard error in the executor
/// (never a silent skip). This is how P1-4 replaces the old "keep refusing"
/// ruling on kinds 9 and 10 and closes the G7/G8 gaps without changing the
/// `PlanOp` layout.
pub const MEM_WRAM: u8 = 0;
/// First state-cell source id: cell `index` is `MEM_CELL_BASE + index`.
pub const MEM_CELL_BASE: u8 = 1;
/// Engine source: CHR chip 0's current buffer (`g_bus.chr_ptr()[0]`).
pub const MEM_CHR0: u8 = 254;
/// Engine source: the PPU's NTARAM (2 KiB).
pub const MEM_NTARAM: u8 = 255;

/// The memory source id naming state cell `index`.
///
/// Panics at compile time when the index is outside `0..MAX_CELLS`, which is
/// the same bound the executor checks: an out-of-range cell is a hard error,
/// never a pointer into a neighbour.
pub const fn mem_cell(index: u8) -> u8 {
    assert!(
        (index as usize) < crate::state_cells::MAX_CELLS,
        "state cell index out of range"
    );
    MEM_CELL_BASE + index
}

/// Pack a chip size and the `ram` flag into op 22/23's `b`.
const fn pack_chip_size(size: u32, ram: bool) -> u32 {
    assert!(size < 0x8000_0000, "chip size must fit in 31 bits");
    size | ((ram as u32) << 31)
}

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

    /// Op kind 9: `setmirrorw(v0, v1, v2, v3)` — one page index per byte of
    /// `a`, in argument order.
    pub const fn set_mirror_w(v0: u32, v1: u32, v2: u32, v3: u32) -> Self {
        assert!(
            v0 < 256 && v1 < 256 && v2 < 256 && v3 < 256,
            "set_mirror_w pages are bytes"
        );
        Self::new(
            OpKind::SetMirrorW,
            0,
            v0 | (v1 << 8) | (v2 << 16) | (v3 << 24),
            0,
        )
    }

    /// Op kind 10: `setntamem(source + offset, ram, page)`.
    ///
    /// `aux` = memory source, `a` = byte offset, `b` = `page | ram << 8`.
    pub const fn set_nta_mem(source: u8, offset: u32, ram: bool, page: u32) -> Self {
        assert!(page < 4, "SetNtaMem page must be 0..=3");
        Self::new(
            OpKind::SetNtaMem,
            source,
            offset,
            page | ((ram as u32) << 8),
        )
    }

    /// Op kind 13: `FCEU_CheatAddRAM(pages, addr, source + offset)`.
    ///
    /// `aux` = memory source (0 = WRAM, 1+k = cell k), `a = pages | offset << 8`,
    /// `b` = addr. `offset == 0, aux == 0` is the pre-P1-4 encoding.
    pub const fn cheat_ram(source: u8, offset: u32, pages: u32, addr: u32) -> Self {
        assert!(offset <= 0x00FF_FFFF, "CheatRam offset must fit in 24 bits");
        assert!(pages < 256, "CheatRam pages must fit in 8 bits");
        Self::new(OpKind::CheatRam, source, pages | (offset << 8), addr)
    }

    /// Op kind 22: `SetupCartPRGMapping(chip, source, size, ram)`.
    pub const fn setup_prg_mapping(chip: u8, source: u8, size: u32, ram: bool) -> Self {
        Self::new(
            OpKind::SetupPrgMapping,
            chip,
            source as u32,
            pack_chip_size(size, ram),
        )
    }

    /// Op kind 23: `SetupCartCHRMapping(chip, source, size, ram)`.
    pub const fn setup_chr_mapping(chip: u8, source: u8, size: u32, ram: bool) -> Self {
        Self::new(
            OpKind::SetupChrMapping,
            chip,
            source as u32,
            pack_chip_size(size, ram),
        )
    }

    /// Op kind 24: `setprg16r(chip, addr, bank)`.
    pub const fn set_prg16r(chip: u8, addr: u32, bank: u32) -> Self {
        Self::new(OpKind::SetPrg16r, chip, addr, bank)
    }

    /// Op kind 25: `setprg32r(chip, addr, bank)`.
    pub const fn set_prg32r(chip: u8, addr: u32, bank: u32) -> Self {
        Self::new(OpKind::SetPrg32r, chip, addr, bank)
    }

    /// Op kind 26: `setchr2r(chip, addr, bank)`.
    pub const fn set_chr2r(chip: u8, addr: u32, bank: u32) -> Self {
        Self::new(OpKind::SetChr2r, chip, addr, bank)
    }

    /// Op kind 27: `setprg2r(chip, addr, bank)`.
    pub const fn set_prg2r(chip: u8, addr: u32, bank: u32) -> Self {
        Self::new(OpKind::SetPrg2r, chip, addr, bank)
    }
}

/// A fixed-capacity plan. `len` ops are meaningful; the tail is zeroed.
///
/// The array length is written as a **literal** rather than as
/// [`MAX_PLAN_OPS`] on purpose. This declaration is generated from the
/// per-crate cbindgen header, and `src/rust/build.rs`'s `extract_body` drops
/// every `#define` while merging those headers — so `ops[MAX_PLAN_OPS]` would
/// arrive in `fceux11_rust.h` with the constant undefined. The merged header
/// does define `FCEUX11_MAPPER_MAX_PLAN_OPS`, but only further down, after the
/// mapper body, so the struct cannot use it. The literal keeps the generated
/// header self-contained; `plan_array_length_matches_the_constant` here and a
/// `static_assert` on the C++ side are what keep the two in step.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub len: u32,
    pub ops: [PlanOp; 32],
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
        // P3-0 前置 A: the 14th kind. Numbering only ever grows.
        assert_eq!(OpKind::SetChr8r as u8, 14);
        // addrlatch P1-e: the 15th kind.
        assert_eq!(OpKind::SetChrMappingWritable as u8, 15);
        // MMC3 framework expansion P1-a: kinds 16..=21 (four mapping ops and
        // the two IRQ-line ops). Numbering only ever grows.
        assert_eq!(OpKind::SetChr1r as u8, 16);
        assert_eq!(OpKind::SetChr2 as u8, 17);
        assert_eq!(OpKind::SetChr4r as u8, 18);
        assert_eq!(OpKind::SetPrg4r as u8, 19);
        assert_eq!(OpKind::IrqBegin as u8, 20);
        assert_eq!(OpKind::IrqEnd as u8, 21);
        // P1-4: kinds 22..=23 (the two chip-buffer setup ops).
        assert_eq!(OpKind::SetupPrgMapping as u8, 22);
        assert_eq!(OpKind::SetupChrMapping as u8, 23);
        // P3 batch 1: kinds 24..=25 (chip-selectable PRG16 / PRG32).
        assert_eq!(OpKind::SetPrg16r as u8, 24);
        assert_eq!(OpKind::SetPrg32r as u8, 25);
        // P3 batch 2 prep: kind 26 (chip-selectable CHR2).
        assert_eq!(OpKind::SetChr2r as u8, 26);
        // P3 batch 2: kind 27 (chip-selectable PRG2).
        assert_eq!(OpKind::SetPrg2r as u8, 27);
    }

    /// P1-4: the field packing of the five ops the framework could not express
    /// before (9 / 10 / 13 offset / 22 / 23) and the memory-source ids.
    ///
    /// The C++ executor unpacks exactly these bits, so the packing is the
    /// contract: a constructor change that silently moves a bit would turn a
    /// board's mapping into a different one with no compile error.
    #[test]
    fn p1_4_op_encodings_are_frozen() {
        // Memory source ids.
        assert_eq!(MEM_WRAM, 0);
        assert_eq!(MEM_CELL_BASE, 1);
        assert_eq!(MEM_CHR0, 254);
        assert_eq!(MEM_NTARAM, 255);
        assert_eq!(mem_cell(0), 1);
        assert_eq!(mem_cell(23), 24);
        assert_eq!(mem_cell(23) as usize, crate::state_cells::MAX_CELLS);
        // 254 / 255 collide with no cell id.
        assert!(mem_cell(crate::state_cells::MAX_CELLS as u8 - 1) < MEM_CHR0);

        // Op 9: four page bytes, low to high, in argument order.
        let m = PlanOp::set_mirror_w(0x12, 0x34, 0x56, 0x78);
        assert_eq!(m.kind, OpKind::SetMirrorW as u8);
        assert_eq!(m.aux, 0);
        assert_eq!(m.a, 0x7856_3412);
        assert_eq!(m.b, 0);

        // Op 10: aux = source, a = offset, b = page | ram << 8.
        let n = PlanOp::set_nta_mem(MEM_CHR0, 0x0000_0ABC, false, 2);
        assert_eq!(n.kind, OpKind::SetNtaMem as u8);
        assert_eq!(n.aux, MEM_CHR0);
        assert_eq!(n.a, 0xABC);
        assert_eq!(n.b, 2);
        let n = PlanOp::set_nta_mem(MEM_NTARAM, 0x400, true, 3);
        assert_eq!(n.b, 3 | (1 << 8));

        // Op 13: a = pages | offset << 8, b = addr; offset 0 is the old shape.
        let c = PlanOp::cheat_ram(MEM_WRAM, 0, 8, 0x6000);
        assert_eq!(c.kind, OpKind::CheatRam as u8);
        assert_eq!(c.aux, 0);
        assert_eq!(c.a, 8);
        assert_eq!(c.b, 0x6000);
        let c = PlanOp::cheat_ram(mem_cell(2), 0x1234, 1, 0x5C00);
        assert_eq!(c.aux, 3);
        assert_eq!(c.a, 1 | (0x1234 << 8));
        assert_eq!(c.b, 0x5C00);

        // Op 22 / 23: aux = chip, a = source, b = size | ram << 31.
        let p = PlanOp::setup_prg_mapping(0x10, mem_cell(0), 512 * 1024, true);
        assert_eq!(p.kind, OpKind::SetupPrgMapping as u8);
        assert_eq!(p.aux, 0x10);
        assert_eq!(p.a, 1);
        assert_eq!(p.b, (512 * 1024) | 0x8000_0000);
        let q = PlanOp::setup_chr_mapping(0x11, MEM_WRAM, 0x2000, false);
        assert_eq!(q.kind, OpKind::SetupChrMapping as u8);
        assert_eq!(q.aux, 0x11);
        assert_eq!(q.a, 0);
        assert_eq!(q.b, 0x2000);
    }

    /// P3 batch 1: op kinds 24 / 25 (chip-selectable PRG16 / PRG32).
    ///
    /// aux = chip, a = CPU address, b = bank.  The executor unpacks exactly
    /// these bits and passes them to the engine's setprg16r / setprg32r, so
    /// the packing is part of the ABI contract.
    #[test]
    fn p3_batch1_prg16r32r_op_encodings_are_frozen() {
        let p16 = PlanOp::set_prg16r(3, 0xC000, 0x21);
        assert_eq!(p16.kind, OpKind::SetPrg16r as u8);
        assert_eq!(p16.aux, 3);
        assert_eq!(p16.a, 0xC000);
        assert_eq!(p16.b, 0x21);
        let p32 = PlanOp::set_prg32r(4, 0x8000, 0x07);
        assert_eq!(p32.kind, OpKind::SetPrg32r as u8);
        assert_eq!(p32.aux, 4);
        assert_eq!(p32.a, 0x8000);
        assert_eq!(p32.b, 0x07);
        // The chip id is the whole u8: no masking, no overlap with the
        // address or bank fields.
        let full = PlanOp::set_prg16r(0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF);
        assert_eq!((full.kind, full.aux, full.a, full.b),
                   (OpKind::SetPrg16r as u8, 0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF));
    }

    /// P3 batch 2 prep: op kind 26 (chip-selectable CHR2).
    ///
    /// aux = chip, a = PPU address, b = bank. The executor passes exactly
    /// these fields to the engine's setchr2r.
    #[test]
    fn p3_batch2_chr2r_op_encoding_is_frozen() {
        let op = PlanOp::set_chr2r(3, 0x0800, 0x21);
        assert_eq!(op.kind, OpKind::SetChr2r as u8);
        assert_eq!(op.aux, 3);
        assert_eq!(op.a, 0x0800);
        assert_eq!(op.b, 0x21);
        let full = PlanOp::set_chr2r(0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF);
        assert_eq!((full.kind, full.aux, full.a, full.b),
                   (OpKind::SetChr2r as u8, 0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF));
    }

    /// P3 batch 2: op kind 27 (chip-selectable PRG2).
    ///
    /// aux = chip, a = CPU address, b = 2 KiB bank.
    #[test]
    fn p3_batch2_prg2r_op_encoding_is_frozen() {
        let op = PlanOp::set_prg2r(3, 0xA000, 0x15);
        assert_eq!(op.kind, OpKind::SetPrg2r as u8);
        assert_eq!(op.aux, 3);
        assert_eq!(op.a, 0xA000);
        assert_eq!(op.b, 0x15);
        let full = PlanOp::set_prg2r(0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF);
        assert_eq!((full.kind, full.aux, full.a, full.b),
                   (OpKind::SetPrg2r as u8, 0xFF, 0xFFFF_FFFF, 0xDEAD_BEEF));
    }

    /// The kinds must be exactly 1..=N with no gaps and no duplicates.
    ///
    /// The per-value assertions above pin each number; this one catches a new
    /// kind that lands on an existing number or leaves a hole, which the
    /// per-value list alone would not notice.
    #[test]
    fn the_op_kinds_are_contiguous_from_one() {
        let all = [
            OpKind::SetPrg8,
            OpKind::SetPrg8r,
            OpKind::SetPrg16,
            OpKind::SetPrg32,
            OpKind::SetChr1,
            OpKind::SetChr4,
            OpKind::SetChr8,
            OpKind::SetMirror,
            OpKind::SetMirrorW,
            OpKind::SetNtaMem,
            OpKind::InstallRead,
            OpKind::InstallWrite,
            OpKind::CheatRam,
            OpKind::SetChr8r,
            OpKind::SetChrMappingWritable,
            OpKind::SetChr1r,
            OpKind::SetChr2,
            OpKind::SetChr4r,
            OpKind::SetPrg4r,
            OpKind::IrqBegin,
            OpKind::IrqEnd,
            OpKind::SetupPrgMapping,
            OpKind::SetupChrMapping,
            OpKind::SetPrg16r,
            OpKind::SetPrg32r,
            OpKind::SetChr2r,
            OpKind::SetPrg2r,
        ];
        let mut seen: Vec<u8> = all.iter().map(|k| *k as u8).collect();
        seen.sort_unstable();
        assert_eq!(seen, (1u8..=27).collect::<Vec<u8>>());
    }

    /// `MAX_PLAN_OPS` headroom (MMC3 framework expansion P1-a, Q3 = a).
    ///
    /// `MAX_PLAN_OPS` went 16 -> 32 because an MMC3 board's power plan is
    /// 22–26 ops (P0: FixPRG 4 + FixCHR 8 + mwrap <= 1 + GenMMC3Power ~9–12).
    /// The P0 budget is "largest single plan <= MAX_PLAN_OPS - 4", i.e. at
    /// most 28 today. This test pins both ends: a 28-op plan fits with the
    /// four-op reserve still intact, and the 33rd push is refused (never
    /// truncated).
    #[test]
    fn the_plan_capacity_still_has_headroom() {
        // P2 measured the real MMC3 worst case: mapper 165's power plan is
        // 30 ops (5 generic + 4 WRAM + 4 FixPRG + 8 cwrap calls x 2 CHR ops +
        // 1 mwrap), so the earlier -4 estimate is revised to a -2 reserve.
        const HEADROOM: usize = 2;
        const BUDGET: usize = MAX_PLAN_OPS - HEADROOM;
        assert_eq!(MAX_PLAN_OPS, 32);
        assert_eq!(BUDGET, 30);
        assert!(30 <= BUDGET, "the MMC3 measured worst case (30) must fit the budget");

        let mut plan = Plan::new();
        for i in 0..BUDGET as u32 {
            plan.push(PlanOp::new(OpKind::SetPrg16, 0, 0x8000, i))
                .expect("the headroom budget must fit");
        }
        assert_eq!(plan.len as usize, BUDGET);
        // Fill the reserve as well; the 33rd op must still be refused.
        for _ in 0..HEADROOM {
            plan.push(PlanOp::new(OpKind::SetChr8r, 0, 0, 1))
                .expect("the reserve fits");
        }
        assert_eq!(plan.len as usize, MAX_PLAN_OPS);
        assert_eq!(
            plan.push(PlanOp::new(OpKind::SetChr8, 0, 0, 0)),
            Err(PlanFull)
        );
    }

    #[test]
    fn the_latch_write_handler_id_is_one() {
        // P1 made this constant reach C++ (see
        // `the_mapper_constants_reach_the_generated_header`), but the value
        // itself is still frozen: the C++ handler table and every frozen
        // fingerprint were captured against 1.
        assert_eq!(HANDLER_LATCH_WRITE, 1);
    }

    /// P1-c (D3): the addrlatch handler ids live in their own segment (16+),
    /// are distinct from each other and from the frozen 0/1 values, and their
    /// values are part of the ABI — the C++ executor's static_asserts pin the
    /// same numbers through the generated header.
    #[test]
    fn the_addrlatch_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_CART_BROB, 16);
        assert_eq!(HANDLER_ADDRLATCH_BMCD1038_READ, 17);
        assert_eq!(HANDLER_ADDRLATCH_UNL43272_READ, 18);
        assert_eq!(HANDLER_ADDRLATCH_M59_READ, 19);
        assert_eq!(HANDLER_ADDRLATCH_M212_READ, 20);
        assert_eq!(HANDLER_ADDRLATCH_WRITE, 21);

        // Id 0 is shared by CartBR (read) and CartBW (write) because the two
        // tables are looked up separately; one representative is enough here.
        assert_eq!(HANDLER_CART_BR, HANDLER_CART_BW);
        let all = [
            HANDLER_CART_BR,
            HANDLER_LATCH_WRITE,
            HANDLER_CART_BROB,
            HANDLER_ADDRLATCH_BMCD1038_READ,
            HANDLER_ADDRLATCH_UNL43272_READ,
            HANDLER_ADDRLATCH_M59_READ,
            HANDLER_ADDRLATCH_M212_READ,
            HANDLER_ADDRLATCH_WRITE,
            HANDLER_ANULL,
            HANDLER_MMC3_CMD_WRITE,
            HANDLER_MMC3_IRQ_WRITE,
            HANDLER_MMC3_KT008_WRITE,
            HANDLER_MMC3_M134_WRITE,
        ];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b, "handler ids must not collide");
            }
        }
        for id in [
            HANDLER_CART_BROB,
            HANDLER_ADDRLATCH_BMCD1038_READ,
            HANDLER_ADDRLATCH_UNL43272_READ,
            HANDLER_ADDRLATCH_M59_READ,
            HANDLER_ADDRLATCH_M212_READ,
            HANDLER_ADDRLATCH_WRITE,
            HANDLER_ANULL,
            HANDLER_MMC3_CMD_WRITE,
            HANDLER_MMC3_IRQ_WRITE,
            HANDLER_MMC3_KT008_WRITE,
            HANDLER_MMC3_M134_WRITE,
        ] {
            assert!(id >= 16, "new handlers must stay in the 16+ segment");
        }
        assert_eq!(HANDLER_ANULL, 22, "ANull keeps its frozen id");
    }

    /// P2-1: the mapper 90 handler ids are a frozen additive block
    /// 102..=111 (110 reserved) with no collision against any earlier id.
    #[test]
    fn the_m90_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_M90_TEK_WRITE, 102);
        assert_eq!(HANDLER_M90_PRG_WRITE, 103);
        assert_eq!(HANDLER_M90_CHRLOW_WRITE, 104);
        assert_eq!(HANDLER_M90_CHRHI_WRITE, 105);
        assert_eq!(HANDLER_M90_NT_WRITE, 106);
        assert_eq!(HANDLER_M90_IRQ_WRITE, 107);
        assert_eq!(HANDLER_M90_MODE_WRITE, 108);
        assert_eq!(HANDLER_M90_DUMMY_WRITE, 109);
        assert_eq!(HANDLER_M90_RESERVED, 110);
        assert_eq!(HANDLER_M90_TEK_READ, 111);
        // Additive: the highest pre-M90 id stays 101.
        assert_eq!(HANDLER_MMC3_AA6023_FLASH_WRITE, 101);
        let mut ids = vec![
            HANDLER_CART_BR,
            HANDLER_LATCH_WRITE,
            HANDLER_CART_BROB,
            HANDLER_ANULL,
            HANDLER_MMC3_AA6023_FLASH_WRITE,
            HANDLER_M90_TEK_WRITE,
            HANDLER_M90_PRG_WRITE,
            HANDLER_M90_CHRLOW_WRITE,
            HANDLER_M90_CHRHI_WRITE,
            HANDLER_M90_NT_WRITE,
            HANDLER_M90_IRQ_WRITE,
            HANDLER_M90_MODE_WRITE,
            HANDLER_M90_DUMMY_WRITE,
            HANDLER_M90_RESERVED,
            HANDLER_M90_TEK_READ,
        ];
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "M90 handler ids must not collide");
        for id in [
            HANDLER_M90_TEK_WRITE,
            HANDLER_M90_PRG_WRITE,
            HANDLER_M90_CHRLOW_WRITE,
            HANDLER_M90_CHRHI_WRITE,
            HANDLER_M90_NT_WRITE,
            HANDLER_M90_IRQ_WRITE,
            HANDLER_M90_MODE_WRITE,
            HANDLER_M90_DUMMY_WRITE,
            HANDLER_M90_RESERVED,
            HANDLER_M90_TEK_READ,
        ] {
            assert!(id >= 102, "M90 ids start after the frozen 101");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }

    #[test]
    fn the_f01_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F01_M62_WRITE, 113);
        assert_eq!(HANDLER_F01_M71_WRITE, 114);
        assert_eq!(HANDLER_F01_M72_WRITE, 115);
        assert_eq!(HANDLER_F01_M75_WRITE, 116);
        assert_eq!(HANDLER_F01_M79_WRITE, 117);
        assert_eq!(HANDLER_F01_M88_WRITE, 118);
        assert_eq!(HANDLER_F01_M108_WRITE, 119);
        assert_eq!(HANDLER_F01_M120_WRITE, 120);
        assert_eq!(HANDLER_VRC6_WRITE, 112);
        let f01 = [
            HANDLER_F01_M62_WRITE,
            HANDLER_F01_M71_WRITE,
            HANDLER_F01_M72_WRITE,
            HANDLER_F01_M75_WRITE,
            HANDLER_F01_M79_WRITE,
            HANDLER_F01_M88_WRITE,
            HANDLER_F01_M108_WRITE,
            HANDLER_F01_M120_WRITE,
        ];
        let mut ids = vec![
            HANDLER_CART_BR,
            HANDLER_LATCH_WRITE,
            HANDLER_CART_BROB,
            HANDLER_ANULL,
            HANDLER_MMC3_CMD_WRITE,
            HANDLER_VRC6_WRITE,
        ];
        ids.extend_from_slice(&f01);
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "F01 handler ids must not collide");
        for id in f01 {
            assert!(id >= 113, "F01 ids start after the frozen 112");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }

    /// P3 batch 1 (F05): the 16 family handler ids form the frozen additive
    /// block 121..=136 with no collision against any earlier id.
    #[test]
    fn the_f05_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F05_M27_WRITE_A, 121);
        assert_eq!(HANDLER_F05_M27_WRITE_B, 122);
        assert_eq!(HANDLER_F05_M36_WRITE, 123);
        assert_eq!(HANDLER_F05_M36_READ, 124);
        assert_eq!(HANDLER_F05_M41_WRITE0, 125);
        assert_eq!(HANDLER_F05_M41_WRITE1, 126);
        assert_eq!(HANDLER_F05_M46_WRITE0, 127);
        assert_eq!(HANDLER_F05_M46_WRITE1, 128);
        assert_eq!(HANDLER_F05_M51_WRITE_MODE, 129);
        assert_eq!(HANDLER_F05_M51_WRITE_BANK, 130);
        assert_eq!(HANDLER_F05_M53_WRITE_LO, 131);
        assert_eq!(HANDLER_F05_M53_WRITE_HI, 132);
        assert_eq!(HANDLER_F05_M57_READ, 133);
        assert_eq!(HANDLER_F05_M57_WRITE, 134);
        assert_eq!(HANDLER_F05_M170_WRITE, 135);
        assert_eq!(HANDLER_F05_M170_READ, 136);
        // Additive: the highest pre-F05 id stays 112.
        assert_eq!(HANDLER_VRC6_WRITE, 112);
        let f05 = [
            HANDLER_F05_M27_WRITE_A, HANDLER_F05_M27_WRITE_B, HANDLER_F05_M36_WRITE,
            HANDLER_F05_M36_READ, HANDLER_F05_M41_WRITE0, HANDLER_F05_M41_WRITE1,
            HANDLER_F05_M46_WRITE0, HANDLER_F05_M46_WRITE1, HANDLER_F05_M51_WRITE_MODE,
            HANDLER_F05_M51_WRITE_BANK, HANDLER_F05_M53_WRITE_LO, HANDLER_F05_M53_WRITE_HI,
            HANDLER_F05_M57_READ, HANDLER_F05_M57_WRITE, HANDLER_F05_M170_WRITE,
            HANDLER_F05_M170_READ,
        ];
        let mut ids = f05.to_vec();
        ids.push(HANDLER_CART_BR);
        ids.push(HANDLER_ANULL);
        ids.push(HANDLER_VRC6_WRITE);
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "F05 handler ids must not collide");
        for id in f05 {
            assert!(id >= 121 && id <= u8::MAX, "F05 ids are in 121..=255");
        }
    }

    /// P3 batch 1 (F15): the six family handler ids are a frozen additive
    /// block 137..=142 with no collision against any earlier id.
    #[test]
    fn the_f15_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F15_M33_WRITE, 137);
        assert_eq!(HANDLER_F15_M48_WRITE, 138);
        assert_eq!(HANDLER_F15_M91_WRITE0, 139);
        assert_eq!(HANDLER_F15_M91_WRITE1, 140);
        assert_eq!(HANDLER_F15_SL12_MODE_WRITE, 141);
        assert_eq!(HANDLER_F15_SL12_WRITE, 142);
        let mut ids = vec![
            HANDLER_CART_BR,
            HANDLER_LATCH_WRITE,
            HANDLER_CART_BROB,
            HANDLER_ANULL,
            HANDLER_MMC3_AA6023_FLASH_WRITE,
            HANDLER_M90_TEK_WRITE,
            HANDLER_M90_RESERVED,
            HANDLER_M90_TEK_READ,
            HANDLER_VRC6_WRITE,
            HANDLER_F15_M33_WRITE,
            HANDLER_F15_M48_WRITE,
            HANDLER_F15_M91_WRITE0,
            HANDLER_F15_M91_WRITE1,
            HANDLER_F15_SL12_MODE_WRITE,
            HANDLER_F15_SL12_WRITE,
        ];
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "F15 handler ids must not collide");
        for id in [
            HANDLER_F15_M33_WRITE,
            HANDLER_F15_M48_WRITE,
            HANDLER_F15_M91_WRITE0,
            HANDLER_F15_M91_WRITE1,
            HANDLER_F15_SL12_MODE_WRITE,
            HANDLER_F15_SL12_WRITE,
        ] {
            assert!(id >= 137, "F15 ids start after the frozen 112 segment");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }


    /// P3 batch 1 (F47): the two mapper 168 handler ids form the frozen
    /// additive block 143..=144 with no collision against any earlier id.
    #[test]
    fn the_f47_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F47_M168_WRITE, 143);
        assert_eq!(HANDLER_F47_M168_DUMMY, 144);
        assert_eq!(HANDLER_VRC6_WRITE, 112);
        assert_eq!(HANDLER_F15_SL12_WRITE, 142);
        let ids = [HANDLER_F47_M168_WRITE, HANDLER_F47_M168_DUMMY];
        assert_ne!(ids[0], ids[1]);
        for id in ids {
            assert!(id >= 143, "F47 ids start after the frozen 142");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }


    /// P3 batch 1 (F48): the two mapper 188 handler ids form the frozen
    /// additive block 145..=146 with no collision against any earlier id.
    #[test]
    fn the_f48_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F48_M188_WRITE, 145);
        assert_eq!(HANDLER_F48_M188_EXTDEV_READ, 146);
        assert_eq!(HANDLER_F47_M168_DUMMY, 144);
        let ids = [HANDLER_F48_M188_WRITE, HANDLER_F48_M188_EXTDEV_READ];
        assert_ne!(ids[0], ids[1]);
        for id in ids {
            assert!(id >= 145, "F48 ids start after the frozen 144");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }


    /// P3 batch 2 pilot (origF40 / origF41): the mapper 222 / 471 write
    /// handlers use the pre-allocated ids 225 / 226, disjoint from every
    /// earlier id and from each other.
    #[test]
    fn the_p3_pilot_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_P3_F40_WRITE, 225);
        assert_eq!(HANDLER_P3_F41_WRITE, 226);
        assert_eq!(HANDLER_F48_M188_EXTDEV_READ, 146);
        let ids = [HANDLER_P3_F40_WRITE, HANDLER_P3_F41_WRITE];
        assert_ne!(ids[0], ids[1]);
        for id in ids {
            assert!(id >= 225, "pilot ids are the pre-allocated 225..=226");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }

    /// P3 batch 2 worker B (origF11): the 14 handler ids occupy the
    /// pre-allocated 186..=199 block, frozen and pairwise distinct.
    #[test]
    fn the_p3b_f11_handler_ids_are_frozen_and_disjoint() {
        let ids = [
            HANDLER_P3B_F11_M28_WRITE_EXP,
            HANDLER_P3B_F11_M28_WRITE_PRG,
            HANDLER_P3B_F11_M22211_WRITE_LO,
            HANDLER_P3B_F11_M22211_WRITE_HI,
            HANDLER_P3B_F11_M22211_READ_LO,
            HANDLER_P3B_F11_M216_WRITE_5000,
            HANDLER_P3B_F11_M216_WRITE_HI,
            HANDLER_P3B_F11_M216_READ_5000,
            HANDLER_P3B_F11_M225_WRITE_LO,
            HANDLER_P3B_F11_M225_WRITE,
            HANDLER_P3B_F11_M225_READ_LO,
            HANDLER_P3B_F11_M228_WRITE_RAM,
            HANDLER_P3B_F11_M228_READ_RAM,
            HANDLER_P3B_F11_M228_WRITE,
        ];
        assert_eq!(ids.len(), 14);
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, 186 + i as u8, "F11 handler {i} must keep its pre-allocated id");
        }
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                assert_ne!(a, b, "F11 handler ids must be disjoint");
            }
        }
        assert_eq!(HANDLER_P3_F40_WRITE, 225);
        assert_eq!(HANDLER_P3_F41_WRITE, 226);
    }

    /// P3 batch 2 worker B (origF12): the 7 handler ids occupy the
    /// pre-allocated 200..=206 block, frozen and pairwise distinct.
    #[test]
    fn the_p3b_f12_handler_ids_are_frozen_and_disjoint() {
        let ids = [
            HANDLER_P3B_F12_M31_WRITE,
            HANDLER_P3B_F12_M235_WRITE,
            HANDLER_P3B_F12_M235_READ,
            HANDLER_P3B_F12_UNL8157_WRITE,
            HANDLER_P3B_F12_UNL8157_READ,
            HANDLER_P3B_F12_BMC70IN1_WRITE,
            HANDLER_P3B_F12_BMC70IN1_READ,
        ];
        assert_eq!(ids.len(), 7);
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, 200 + i as u8, "F12 handler {i} must keep its pre-allocated id");
        }
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                assert_ne!(a, b, "F12 handler ids must be disjoint");
            }
        }
    }

    /// P3 batch 2 worker B (origF14): the 3 handler ids occupy the
    /// pre-allocated 207..=209 block, frozen and pairwise distinct.
    #[test]
    fn the_p3b_f14_handler_ids_are_frozen_and_disjoint() {
        let ids = [
            HANDLER_P3B_F14_M117_WRITE,
            HANDLER_P3B_F14_M183_WRITE,
            HANDLER_P3B_F14_UNLTF1201_WRITE,
        ];
        assert_eq!(ids.len(), 3);
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, 207 + i as u8, "F14 handler {i} must keep its pre-allocated id");
        }
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                assert_ne!(a, b, "F14 handler ids must be disjoint");
            }
        }
    }


    /// P3 batch 2 worker D (origF03): the nine handler ids of the eight
    /// UNIF-only boards use the pre-allocated 155..=163 block and are
    /// pairwise disjoint.
    #[test]
    fn the_p3_f03_handler_ids_are_frozen_and_disjoint() {
        let ids = [HANDLER_P3_F03_80013B_WRITE, HANDLER_P3_F03_AX5705_WRITE, HANDLER_P3_F03_BB_WRITE, HANDLER_P3_F03_BS5_WRITE, HANDLER_P3_F03_EH8813A_WRITE, HANDLER_P3_F03_EH8813A_READ, HANDLER_P3_F03_GS2004_WRITE, HANDLER_P3_F03_GS2013_WRITE, HANDLER_P3_F03_HP898F_WRITE];
        for (i, want) in (155u8..=163).enumerate() {
            assert_eq!(ids[i], want, "F03 handler id slot {i}");
        }
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i], ids[j], "F03 handler ids must be disjoint");
            }
        }
        assert_eq!(HANDLER_P3_F03_EH8813A_READ, 160);
        assert_eq!(HANDLER_P3_F03_HP898F_WRITE, 163);
        for id in ids {
            assert!(id >= 155 && id <= 163, "F03 ids stay inside 155..=163");
        }
    }

    /// P3 batch 2 worker D (origF04): the five handler ids of the five
    /// UNIF-only boards use the pre-allocated 164..=168 block and are
    /// pairwise disjoint.
    #[test]
    fn the_p3_f04_handler_ids_are_frozen_and_disjoint() {
        let ids = [
            HANDLER_P3_F04_KS7016_WRITE,
            HANDLER_P3_F04_KS7031_WRITE,
            HANDLER_P3_F04_KS7057_WRITE,
            HANDLER_P3_F04_LE05_WRITE,
            HANDLER_P3_F04_T262_WRITE,
        ];
        for (i, want) in (164u8..=168).enumerate() {
            assert_eq!(ids[i], want, "F04 handler id slot {i}");
        }
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i], ids[j], "F04 handler ids must be disjoint");
            }
        }
        assert_eq!(HANDLER_P3_F04_KS7016_WRITE, 164);
        assert_eq!(HANDLER_P3_F04_T262_WRITE, 168);
        for id in ids {
            assert!(id >= 164 && id <= 168, "F04 ids stay inside 164..=168");
        }
    }


    /// P3 batch 2 worker C (origF19): the mapper 181/185/13in1JY110 write
    /// handler uses the pre-allocated id 210.
    #[test]
    fn the_p3_worker_c_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_P3_F19_WRITE, 210);
        assert_eq!(HANDLER_P3_F20_M77_WRITE, 211);
        assert_eq!(HANDLER_P3_F20_GHOST_WRITE, 212);
        assert_eq!(HANDLER_P3_F20_GHOST_READ, 213);
        assert_eq!(HANDLER_P3_F21_M103_RAM_WRITE0, 214);
        assert_eq!(HANDLER_P3_F21_M103_RAM_WRITE1, 215);
        assert_eq!(HANDLER_P3_F21_M103_WRITE0, 216);
        assert_eq!(HANDLER_P3_F21_M103_WRITE1, 217);
        assert_eq!(HANDLER_P3_F21_M103_WRITE2, 218);
        assert_eq!(HANDLER_P3_F21_KS7030_RAM_WRITE0, 219);
        assert_eq!(HANDLER_P3_F21_KS7030_RAM_WRITE1, 220);
        assert_eq!(HANDLER_P3_F21_KS7030_WRITE0, 221);
        assert_eq!(HANDLER_P3_F21_KS7030_WRITE1, 222);
        assert_eq!(HANDLER_P3_F21_KS7030_RAM_READ0, 223);
        assert_eq!(HANDLER_P3_F21_KS7030_RAM_READ1, 224);
        assert_eq!(HANDLER_P3_F43_READ, 227);
        assert_eq!(HANDLER_P3_F44_WRITE, 228);
        assert_eq!(HANDLER_P3_F45_WRITE, 229);
        assert_eq!(HANDLER_P3_F49_READ, 230);
        assert_eq!(HANDLER_P3_F49_WRITE, 231);
        let ids = [
            HANDLER_P3_F19_WRITE,
            HANDLER_P3_F20_M77_WRITE,
            HANDLER_P3_F20_GHOST_WRITE,
            HANDLER_P3_F20_GHOST_READ,
            HANDLER_P3_F21_M103_RAM_WRITE0,
            HANDLER_P3_F21_M103_RAM_WRITE1,
            HANDLER_P3_F21_M103_WRITE0,
            HANDLER_P3_F21_M103_WRITE1,
            HANDLER_P3_F21_M103_WRITE2,
            HANDLER_P3_F21_KS7030_RAM_WRITE0,
            HANDLER_P3_F21_KS7030_RAM_WRITE1,
            HANDLER_P3_F21_KS7030_WRITE0,
            HANDLER_P3_F21_KS7030_WRITE1,
            HANDLER_P3_F21_KS7030_RAM_READ0,
            HANDLER_P3_F21_KS7030_RAM_READ1,
            HANDLER_P3_F43_READ,
            HANDLER_P3_F44_WRITE,
            HANDLER_P3_F45_WRITE,
            HANDLER_P3_F49_READ,
            HANDLER_P3_F49_WRITE,
        ];
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            assert!(seen.insert(id), "worker C handler id {id} is duplicated");
            assert!(id >= 210, "worker C ids start at the pre-allocated 210");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }

    /// The generated header must carry the op kinds, the handler ids and the
    /// plan capacity the C++ executor switches on.
    ///
    /// `src/rust/build.rs` writes that list by hand — `extract_body` strips
    /// every `#define` while merging the per-crate headers, so cbindgen's own
    /// constants never reach the merged file — and this test is what keeps the
    /// two from drifting.
    ///
    /// ⚠️ The header is written by the **root** crate's build script, so
    /// `cargo test -p fceux11-mapper` on its own can read a stale one. Run it
    /// after (or in the same command as) a root-crate build; the failure
    /// message says so too.
    #[test]
    fn the_mapper_constants_reach_the_generated_header() {
        let header = header();
        for (name, value) in [
            ("FCEUX11_MAPPER_OP_SETPRG8", OpKind::SetPrg8 as u32),
            ("FCEUX11_MAPPER_OP_SETPRG8R", OpKind::SetPrg8r as u32),
            ("FCEUX11_MAPPER_OP_SETPRG16", OpKind::SetPrg16 as u32),
            ("FCEUX11_MAPPER_OP_SETPRG32", OpKind::SetPrg32 as u32),
            ("FCEUX11_MAPPER_OP_SETCHR1", OpKind::SetChr1 as u32),
            ("FCEUX11_MAPPER_OP_SETCHR4", OpKind::SetChr4 as u32),
            ("FCEUX11_MAPPER_OP_SETCHR8", OpKind::SetChr8 as u32),
            ("FCEUX11_MAPPER_OP_SETMIRROR", OpKind::SetMirror as u32),
            ("FCEUX11_MAPPER_OP_SETMIRRORW", OpKind::SetMirrorW as u32),
            ("FCEUX11_MAPPER_OP_SETNTAMEM", OpKind::SetNtaMem as u32),
            ("FCEUX11_MAPPER_OP_INSTALL_READ", OpKind::InstallRead as u32),
            ("FCEUX11_MAPPER_OP_INSTALL_WRITE", OpKind::InstallWrite as u32),
            ("FCEUX11_MAPPER_OP_CHEAT_RAM", OpKind::CheatRam as u32),
            ("FCEUX11_MAPPER_OP_SETCHR8R", OpKind::SetChr8r as u32),
            (
                "FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE",
                OpKind::SetChrMappingWritable as u32,
            ),
            ("FCEUX11_MAPPER_OP_SETCHR1R", OpKind::SetChr1r as u32),
            ("FCEUX11_MAPPER_OP_SETCHR2", OpKind::SetChr2 as u32),
            ("FCEUX11_MAPPER_OP_SETCHR4R", OpKind::SetChr4r as u32),
            ("FCEUX11_MAPPER_OP_SETPRG4R", OpKind::SetPrg4r as u32),
            ("FCEUX11_MAPPER_OP_IRQ_BEGIN", OpKind::IrqBegin as u32),
            ("FCEUX11_MAPPER_OP_IRQ_END", OpKind::IrqEnd as u32),
            // P1-4: the two chip-buffer setup kinds and the memory sources.
            (
                "FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING",
                OpKind::SetupPrgMapping as u32,
            ),
            (
                "FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING",
                OpKind::SetupChrMapping as u32,
            ),
            // P3 batch 1: chip-selectable PRG16 / PRG32 mapping.
            ("FCEUX11_MAPPER_OP_SETPRG16R", OpKind::SetPrg16r as u32),
            ("FCEUX11_MAPPER_OP_SETPRG32R", OpKind::SetPrg32r as u32),
            ("FCEUX11_MAPPER_OP_SETCHR2R", OpKind::SetChr2r as u32),
            ("FCEUX11_MAPPER_OP_SETPRG2R", OpKind::SetPrg2r as u32),
            ("FCEUX11_MAPPER_MEM_WRAM", MEM_WRAM as u32),
            ("FCEUX11_MAPPER_MEM_CELL_BASE", MEM_CELL_BASE as u32),
            ("FCEUX11_MAPPER_MEM_CHR0", MEM_CHR0 as u32),
            ("FCEUX11_MAPPER_MEM_NTARAM", MEM_NTARAM as u32),
            ("FCEUX11_MAPPER_HANDLER_CART_BR", HANDLER_CART_BR as u32),
            ("FCEUX11_MAPPER_HANDLER_CART_BW", HANDLER_CART_BW as u32),
            (
                "FCEUX11_MAPPER_HANDLER_LATCH_WRITE",
                HANDLER_LATCH_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_CART_BROB", HANDLER_CART_BROB as u32),
            (
                "FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ",
                HANDLER_ADDRLATCH_BMCD1038_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ",
                HANDLER_ADDRLATCH_UNL43272_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ",
                HANDLER_ADDRLATCH_M59_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ",
                HANDLER_ADDRLATCH_M212_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE",
                HANDLER_ADDRLATCH_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_ANULL", HANDLER_ANULL as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE",
                HANDLER_MMC3_CMD_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE",
                HANDLER_MMC3_IRQ_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE",
                HANDLER_MMC3_KT008_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE",
                HANDLER_MMC3_M134_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE", HANDLER_MMC3_M12_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE", HANDLER_MMC3_M37_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE", HANDLER_MMC3_M44_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE", HANDLER_MMC3_M45_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE", HANDLER_MMC3_M47_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE", HANDLER_MMC3_M49_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE", HANDLER_MMC3_M52_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE", HANDLER_MMC3_M114_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE", HANDLER_MMC3_M114_EX_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE", HANDLER_MMC3_M115_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE", HANDLER_MMC3_M196_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO", HANDLER_MMC3_M196_WRITE_LO as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE", HANDLER_MMC3_UNLMALISB_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE", HANDLER_MMC3_M205_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0", HANDLER_MMC3_GN45_WRITE0 as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1", HANDLER_MMC3_GN45_WRITE1 as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE", HANDLER_MMC3_M249_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE", HANDLER_MMC3_M250_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE", HANDLER_MMC3_M250_IRQ_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE", HANDLER_MMC3_M254_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE", HANDLER_MMC3_M406_CMD_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE", HANDLER_MMC3_M406_IRQ_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_MMC6_WRITE", HANDLER_MMC3_MMC6_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M12_READ", HANDLER_MMC3_M12_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M45_READ", HANDLER_MMC3_M45_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M115_READ", HANDLER_MMC3_M115_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M254_WRAM_READ", HANDLER_MMC3_M254_WRAM_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_MMC6_READ", HANDLER_MMC3_MMC6_READ as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE",
                HANDLER_MMC3_6035052_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_6035052_READ",
                HANDLER_MMC3_6035052_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE",
                HANDLER_MMC3_A9746_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE",
                HANDLER_MMC3_KOF97_CMD_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE",
                HANDLER_MMC3_KOF97_IRQ_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE",
                HANDLER_MMC3_158B_PROT_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_READ",
                HANDLER_MMC3_158B_PROT_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE",
                HANDLER_MMC3_189_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE",
                HANDLER_MMC3_208_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE",
                HANDLER_MMC3_208_PROT_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE",
                HANDLER_MMC3_F15_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE",
                HANDLER_MMC3_H2288_LO_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE",
                HANDLER_MMC3_H2288_HI_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE",
                HANDLER_MMC3_SA9602B_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE",
                HANDLER_MMC3_SHERO_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_SHERO_READ",
                HANDLER_MMC3_SHERO_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE",
                HANDLER_MMC3_SL1632_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE",
                HANDLER_MMC3_8IN1_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE",
                HANDLER_MMC3_830118C_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE", HANDLER_MMC3_M121_WRITE as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE",
                HANDLER_MMC3_M121_LO_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE", HANDLER_MMC3_M187_LO_WRITE as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE",
                HANDLER_MMC3_M187_8000_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE",
                HANDLER_MMC3_M187_8001_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE", HANDLER_MMC3_M199_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M121_READ", HANDLER_MMC3_M121_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_MMC3_M187_READ", HANDLER_MMC3_M187_READ as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE",
                HANDLER_MMC3_411120C_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE",
                HANDLER_MMC3_1024CA1_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE",
                HANDLER_MMC3_SUPER24_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE",
                HANDLER_MMC3_8237_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE",
                HANDLER_MMC3_8237_EX_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE", HANDLER_MMC3_HPXX_WRITE as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE",
                HANDLER_MMC3_HPXX_HI_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_MMC3_HPXX_READ", HANDLER_MMC3_HPXX_READ as u32),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE",
                HANDLER_MMC3_T2271_LO_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_T2271_READ",
                HANDLER_MMC3_T2271_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE",
                HANDLER_MMC3_FK23C_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE",
                HANDLER_MMC3_FK23C_HI_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE",
                HANDLER_MMC3_BMC810131C_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE",
                HANDLER_MMC3_BMW8544_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ",
                HANDLER_MMC3_BMW8544_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE",
                HANDLER_MMC3_BS4XXXR_LO_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE",
                HANDLER_MMC3_BS4XXXR_HI_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE",
                HANDLER_MMC3_AA6023_WRAM_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE",
                HANDLER_MMC3_AA6023_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE",
                HANDLER_MMC3_AA6023_FLASH_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE", HANDLER_M90_TEK_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE", HANDLER_M90_PRG_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE", HANDLER_M90_CHRLOW_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE", HANDLER_M90_CHRHI_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_NT_WRITE", HANDLER_M90_NT_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE", HANDLER_M90_IRQ_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE", HANDLER_M90_MODE_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE", HANDLER_M90_DUMMY_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_RESERVED", HANDLER_M90_RESERVED as u32),
            ("FCEUX11_MAPPER_HANDLER_M90_TEK_READ", HANDLER_M90_TEK_READ as u32),
            (
                "FCEUX11_MAPPER_HANDLER_VRC6_WRITE",
                HANDLER_VRC6_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_F01_M62_WRITE", HANDLER_F01_M62_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M71_WRITE", HANDLER_F01_M71_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M72_WRITE", HANDLER_F01_M72_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M75_WRITE", HANDLER_F01_M75_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M79_WRITE", HANDLER_F01_M79_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M88_WRITE", HANDLER_F01_M88_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M108_WRITE", HANDLER_F01_M108_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F01_M120_WRITE", HANDLER_F01_M120_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A", HANDLER_F05_M27_WRITE_A as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B", HANDLER_F05_M27_WRITE_B as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M36_WRITE", HANDLER_F05_M36_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M36_READ", HANDLER_F05_M36_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0", HANDLER_F05_M41_WRITE0 as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1", HANDLER_F05_M41_WRITE1 as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0", HANDLER_F05_M46_WRITE0 as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1", HANDLER_F05_M46_WRITE1 as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE", HANDLER_F05_M51_WRITE_MODE as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK", HANDLER_F05_M51_WRITE_BANK as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO", HANDLER_F05_M53_WRITE_LO as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI", HANDLER_F05_M53_WRITE_HI as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M57_READ", HANDLER_F05_M57_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M57_WRITE", HANDLER_F05_M57_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M170_WRITE", HANDLER_F05_M170_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F05_M170_READ", HANDLER_F05_M170_READ as u32),
            ("FCEUX11_MAPPER_HANDLER_F15_M33_WRITE", HANDLER_F15_M33_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F15_M48_WRITE", HANDLER_F15_M48_WRITE as u32),
            ("FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0", HANDLER_F15_M91_WRITE0 as u32),
            ("FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1", HANDLER_F15_M91_WRITE1 as u32),
            (
                "FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE",
                HANDLER_F15_SL12_MODE_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE", HANDLER_F15_SL12_WRITE as u32),
            (
                "FCEUX11_MAPPER_HANDLER_F47_M168_WRITE",
                HANDLER_F47_M168_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_F47_M168_DUMMY",
                HANDLER_F47_M168_DUMMY as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_F48_M188_WRITE",
                HANDLER_F48_M188_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ",
                HANDLER_F48_M188_EXTDEV_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F40_WRITE",
                HANDLER_P3_F40_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F41_WRITE",
                HANDLER_P3_F41_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP",
                HANDLER_P3B_F11_M28_WRITE_EXP as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG",
                HANDLER_P3B_F11_M28_WRITE_PRG as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO",
                HANDLER_P3B_F11_M22211_WRITE_LO as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI",
                HANDLER_P3B_F11_M22211_WRITE_HI as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO",
                HANDLER_P3B_F11_M22211_READ_LO as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000",
                HANDLER_P3B_F11_M216_WRITE_5000 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI",
                HANDLER_P3B_F11_M216_WRITE_HI as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000",
                HANDLER_P3B_F11_M216_READ_5000 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO",
                HANDLER_P3B_F11_M225_WRITE_LO as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE",
                HANDLER_P3B_F11_M225_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO",
                HANDLER_P3B_F11_M225_READ_LO as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM",
                HANDLER_P3B_F11_M228_WRITE_RAM as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM",
                HANDLER_P3B_F11_M228_READ_RAM as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE",
                HANDLER_P3B_F11_M228_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE",
                HANDLER_P3B_F12_M31_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE",
                HANDLER_P3B_F12_M235_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ",
                HANDLER_P3B_F12_M235_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE",
                HANDLER_P3B_F12_UNL8157_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ",
                HANDLER_P3B_F12_UNL8157_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE",
                HANDLER_P3B_F12_BMC70IN1_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ",
                HANDLER_P3B_F12_BMC70IN1_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE",
                HANDLER_P3B_F14_M117_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE",
                HANDLER_P3B_F14_M183_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE",
                HANDLER_P3B_F14_UNLTF1201_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE",
                HANDLER_P3_F03_80013B_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE",
                HANDLER_P3_F03_AX5705_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE",
                HANDLER_P3_F03_BB_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE",
                HANDLER_P3_F03_BS5_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE",
                HANDLER_P3_F03_EH8813A_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ",
                HANDLER_P3_F03_EH8813A_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE",
                HANDLER_P3_F03_GS2004_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE",
                HANDLER_P3_F03_GS2013_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE",
                HANDLER_P3_F03_HP898F_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE",
                HANDLER_P3_F04_KS7016_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE",
                HANDLER_P3_F04_KS7031_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE",
                HANDLER_P3_F04_KS7057_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE",
                HANDLER_P3_F04_LE05_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F19_WRITE",
                HANDLER_P3_F19_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE",
                HANDLER_P3_F20_M77_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE",
                HANDLER_P3_F20_GHOST_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ",
                HANDLER_P3_F20_GHOST_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0",
                HANDLER_P3_F21_M103_RAM_WRITE0 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1",
                HANDLER_P3_F21_M103_RAM_WRITE1 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0",
                HANDLER_P3_F21_M103_WRITE0 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1",
                HANDLER_P3_F21_M103_WRITE1 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2",
                HANDLER_P3_F21_M103_WRITE2 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0",
                HANDLER_P3_F21_KS7030_RAM_WRITE0 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1",
                HANDLER_P3_F21_KS7030_RAM_WRITE1 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0",
                HANDLER_P3_F21_KS7030_WRITE0 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1",
                HANDLER_P3_F21_KS7030_WRITE1 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0",
                HANDLER_P3_F21_KS7030_RAM_READ0 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1",
                HANDLER_P3_F21_KS7030_RAM_READ1 as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F43_READ",
                HANDLER_P3_F43_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F44_WRITE",
                HANDLER_P3_F44_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F45_WRITE",
                HANDLER_P3_F45_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F49_READ",
                HANDLER_P3_F49_READ as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F49_WRITE",
                HANDLER_P3_F49_WRITE as u32,
            ),
            (
                "FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE",
                HANDLER_P3_F04_T262_WRITE as u32,
            ),
            ("FCEUX11_MAPPER_MAX_PLAN_OPS", MAX_PLAN_OPS as u32),
            ("FCEUX11_MAPPER_ABI_REVISION", crate::ABI_REVISION),
            ("FCEUX11_MAPPER_EVENT_HBLANK", crate::events::EVENT_HBLANK),
            (
                "FCEUX11_MAPPER_EVENT_PPU_CHR_READ",
                crate::events::EVENT_PPU_CHR_READ,
            ),
            // Rev 6 (full mapper migration P1-0 ABI freeze).
            (
                "FCEUX11_MAPPER_EVENT_PPU_FULL",
                crate::events::EVENT_PPU_FULL,
            ),
            (
                "FCEUX11_MAPPER_EVENT_SCANLINE2",
                crate::events::EVENT_SCANLINE2,
            ),
            (
                "FCEUX11_MAPPER_HOOK_HB_NORMAL",
                crate::events::HOOK_HB_NORMAL as u32,
            ),
            (
                "FCEUX11_MAPPER_HOOK_HB_KICKMASTER",
                crate::events::HOOK_HB_KICKMASTER as u32,
            ),
            (
                "FCEUX11_MAPPER_HOOK_HB_PALSTARWARS",
                crate::events::HOOK_HB_PALSTARWARS as u32,
            ),
            (
                "FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS",
                crate::state_cells::PROCESS_CELL_MMC3OPTS,
            ),
            (
                "FCEUX11_MAPPER_PROCESS_CELL_ISREVB",
                crate::state_cells::PROCESS_CELL_ISREVB,
            ),
            (
                "FCEUX11_MAPPER_PROCESS_CELL_COUNT",
                crate::state_cells::PROCESS_CELL_COUNT,
            ),
            (
                "FCEUX11_MAPPER_MAX_CELLS",
                crate::state_cells::MAX_CELLS as u32,
            ),
        ] {
            let expected = format!("#define {name} {value}\n");
            assert!(
                header.contains(&expected),
                "the generated header is missing `{}`, or defines it differently -- \
                 src/rust/build.rs writes the list by hand and this test is what \
                 notices when the two disagree. If the header looks current in the \
                 repo but not here, it is stale: it is written by the ROOT crate's \
                 build script, so run a root-crate build first",
                expected.trim()
            );
        }

        // The signed rev-6 constants live in their own loop: the list above
        // is typed `u32` (it holds op kinds and handler ids), and the
        // "not wired" sentinel is negative on purpose.
        for (name, value) in [
            (
                "FCEUX11_MAPPER_ABI_REV6_NOT_WIRED",
                crate::ffi::ABI_REV6_NOT_WIRED,
            ),
            (
                "FCEUX11_MAPPER_TICK_RESULT_NO_IRQ",
                crate::ffi::TICK_RESULT_NO_IRQ,
            ),
            (
                "FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL",
                crate::ffi::TICK_RESULT_IRQ_EXTERNAL,
            ),
        ] {
            let expected = format!("#define {name} {value}\n");
            assert!(
                header.contains(&expected),
                "the generated header is missing `{}`, or defines it differently -- \
                 it is written by the ROOT crate's build script, so run a \
                 root-crate build first",
                expected.trim()
            );
        }
    }

    /// The merged header, as `src/rust/build.rs` wrote it.
    ///
    /// Line endings are normalised because the file is checked into the repo
    /// and `core.autocrlf` can hand the worktree a CRLF copy; only the
    /// constants matter here.
    fn header() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fceux11_rust.h");
        std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("the merged header at {path} must exist: {e}"))
            .replace("\r\n", "\n")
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
        assert_eq!(MAX_PLAN_OPS, 32);
        assert_eq!(Plan::new().ops.len(), MAX_PLAN_OPS);
        assert_eq!(std::mem::size_of::<Plan>(), 4 + 32 * 12);
        assert_eq!(std::mem::size_of::<Plan>(), 388);
        assert_eq!(
            std::mem::size_of::<Plan>(),
            4 + MAX_PLAN_OPS * std::mem::size_of::<PlanOp>()
        );
    }
    #[test]
    fn the_f02_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F02_M151_WRITE, 147);
        assert_eq!(HANDLER_F02_M166_WRITE, 148);
        assert_eq!(HANDLER_F02_M206_WRITE, 149);
        assert_eq!(HANDLER_F02_M226_WRITE, 150);
        assert_eq!(HANDLER_F02_M230_WRITE, 151);
        assert_eq!(HANDLER_F02_M244_WRITE, 152);
        assert_eq!(HANDLER_F02_M354_WRITE, 153);
        assert_eq!(HANDLER_F02_M12IN1_WRITE, 154);
        assert_eq!(HANDLER_F48_M188_EXTDEV_READ, 146);
        let ids = [
            HANDLER_F02_M151_WRITE,
            HANDLER_F02_M166_WRITE,
            HANDLER_F02_M206_WRITE,
            HANDLER_F02_M226_WRITE,
            HANDLER_F02_M230_WRITE,
            HANDLER_F02_M244_WRITE,
            HANDLER_F02_M354_WRITE,
            HANDLER_F02_M12IN1_WRITE,
        ];
        let n = ids.len();
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), n, "F02 handler ids must not collide");
        for id in ids {
            assert!(id >= 147, "F02 ids start after the frozen 146");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }
    #[test]
    fn the_f06_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F06_M175_READ, 169);
        assert_eq!(HANDLER_F06_M175_WRITE1, 170);
        assert_eq!(HANDLER_F06_M175_WRITE2, 171);
        assert_eq!(HANDLER_F06_M193_WRITE, 172);
        assert_eq!(HANDLER_F06_M221_WRITE_CMD, 173);
        assert_eq!(HANDLER_F06_M221_WRITE_BANK, 174);
        assert_eq!(HANDLER_F06_M232_WRITE_BANK, 175);
        assert_eq!(HANDLER_F06_M232_WRITE_PREG, 176);
        assert_eq!(HANDLER_F06_M234_READ_BANK, 177);
        assert_eq!(HANDLER_F06_M234_READ_PREG, 178);
        assert_eq!(HANDLER_F06_AC08_MIRR, 179);
        assert_eq!(HANDLER_F06_AC08_WRITE, 180);
        assert_eq!(HANDLER_F06_BMC64_WRITE_LO, 181);
        assert_eq!(HANDLER_F06_BMC64_WRITE_HI, 182);
        assert_eq!(HANDLER_F06_KS7010_WRITE, 183);
        assert_eq!(HANDLER_F02_M12IN1_WRITE, 154);
        let ids = [
            HANDLER_F06_M175_READ,
            HANDLER_F06_M175_WRITE1,
            HANDLER_F06_M175_WRITE2,
            HANDLER_F06_M193_WRITE,
            HANDLER_F06_M221_WRITE_CMD,
            HANDLER_F06_M221_WRITE_BANK,
            HANDLER_F06_M232_WRITE_BANK,
            HANDLER_F06_M232_WRITE_PREG,
            HANDLER_F06_M234_READ_BANK,
            HANDLER_F06_M234_READ_PREG,
            HANDLER_F06_AC08_MIRR,
            HANDLER_F06_AC08_WRITE,
            HANDLER_F06_BMC64_WRITE_LO,
            HANDLER_F06_BMC64_WRITE_HI,
            HANDLER_F06_KS7010_WRITE,
        ];
        let n = ids.len();
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), n, "F06 handler ids must not collide");
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, 169 + i as u8, "F06 ids are the frozen block 169..=183");
        }
    }
    #[test]
    fn the_f07_handler_ids_are_frozen_and_disjoint() {
        assert_eq!(HANDLER_F07_KS7013B_LO_WRITE, 184);
        assert_eq!(HANDLER_F07_KS7013B_HI_WRITE, 185);
        assert_eq!(HANDLER_F06_KS7010_WRITE, 183);
        assert_ne!(HANDLER_F07_KS7013B_LO_WRITE, HANDLER_F07_KS7013B_HI_WRITE);
        for id in [HANDLER_F07_KS7013B_LO_WRITE, HANDLER_F07_KS7013B_HI_WRITE] {
            assert!(id >= 184, "F07 ids start after the frozen F06 block 183");
            assert!(id <= u8::MAX, "handler ids are u8");
        }
    }
}
