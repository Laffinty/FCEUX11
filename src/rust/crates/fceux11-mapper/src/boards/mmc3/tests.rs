use super::*;

fn wram_kb_for(board: u32) -> u32 {
    match board {
        4 | 12 | 37 | 44 | 45 | 47 | 52 | 74 | 118 | 165 | 191 | 192 | 194 | 197 | 245 | 249
        | 250 | 254 | 361 | 366 | BOARD_TKROM | BOARD_TSROM | BOARD_TLSROM => 8,
        BOARD_FK23C | BOARD_FK23CA | BOARD_T2271 | BOARD_BMC810131C => 8,
        BOARD_BS400R | BOARD_BS4040R => 8,
        BOARD_COOLBOY | BOARD_MINDKIDS | BOARD_AA6023 => 8,
        195 | 198 => 16,
        BOARD_HKROM => 1,
        _ => 0,
    }
}

fn spec(board: u32, crc: u32) -> Mmc3Spec {
    Mmc3Spec {
        board,
        mapper_number: board,
        mirror: 0,
        battery: 0,
        crc32: crc,
        wram_size_hdr: 0,
        bat_wram_hdr: 0,
        wram_kb: wram_kb_for(board),
        unif_chrram: 0,
        split_prg_chip: 0,
        split_chr_chip: 0,
        prg_banks_16k: 0,
        submapper: 0,
        chr_kb: 0,
    }
}

struct ProcGuard {
    opts: u8,
    rev: i32,
}
impl ProcGuard {
    /// Save the process cells and start the test from the documented
    /// initial values (0 / 1). Tests hold PROCESS_TEST_LOCK themselves.
    fn new() -> Self {
        let old_opts = unsafe { *mmc3opts_ptr() };
        let old_rev = unsafe { *(isrevb_ptr() as *const i32) };
        unsafe {
            *mmc3opts_ptr() = 0;
            *(isrevb_ptr() as *mut i32) = 1;
        }
        Self {
            opts: old_opts,
            rev: old_rev,
        }
    }
}
impl Drop for ProcGuard {
    fn drop(&mut self) {
        unsafe {
            *mmc3opts_ptr() = self.opts;
            *(isrevb_ptr() as *mut i32) = self.rev;
        }
    }
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::state_cells::PROCESS_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[test]
fn board_cells_order_and_lengths() {
    let _l = lock();
    let _g = ProcGuard::new();
    let m4 = Mmc3::new(spec(4, 0)).unwrap();
    assert_eq!(m4.state_len(), 17);
    assert_eq!(m4.cells.len(), 9);
    assert_eq!(m4.cells.tag_at(0), Some(&b"KTEX\0"[..]));
    assert_eq!(m4.cells.tag_at(1), Some(&b"REGS\0"[..]));
    assert_eq!(m4.cells.tag_at(2), Some(&b"CMD\0"[..]));
    assert_eq!(m4.cells.tag_at(8), Some(&b"IRQA\0"[..]));
    assert_eq!(m4.cells.len_at(1), Some(8));
    assert_eq!(m4.wram_len(), 8192);
    assert!(m4.wram_enabled());

    let m165 = Mmc3::new(spec(165, 0)).unwrap();
    assert_eq!(m165.state_len(), 16);
    assert_eq!(m165.cells.len(), 11);
    assert_eq!(m165.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(m165.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(m165.cells.len_at(9), Some(4096));
    assert_eq!(m165.cells.len_at(10), Some(4));
    assert_eq!(m165.cells.capacity_at(10), Some(8));
    assert!(!m165.chrr_ptr().is_null());
    assert!(!m165.expr_ptr().is_null());

    let m134 = Mmc3::new(spec(134, 0)).unwrap();
    assert_eq!(m134.state_len(), 16);
    assert_eq!(m134.cells.len(), 10);
    assert_eq!(m134.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m134.cells.len_at(9), Some(4));
    assert!(!m134.wram_enabled());
    assert_eq!(m134.wram_len(), 0);
    assert!(m134.chrr_ptr().is_null());
    // Exact cell tag sequence per board.
    let tags: Vec<&[u8]> = (0..m165.cells.len())
        .map(|i| m165.cells.tag_at(i).unwrap())
        .collect();
    assert_eq!(
        tags,
        vec![
            &b"KTEX\0"[..],
            &b"REGS\0"[..],
            &b"CMD\0"[..],
            &b"A000\0"[..],
            &b"A001\0"[..],
            &b"IRQR\0"[..],
            &b"IRQC\0"[..],
            &b"IRQL\0"[..],
            &b"IRQA\0"[..],
            &b"CHRR\0"[..],
            &b"EXPR\0"[..],
        ]
    );

    // P3 extras: exposed length stays legacy, backing capacity is always 8.
    let m12 = Mmc3::new(spec(12, 0)).unwrap();
    assert_eq!(m12.cells.len(), 10);
    assert_eq!(m12.cells.len_at(9), Some(2));
    assert_eq!(m12.cells.capacity_at(9), Some(8));
    assert_eq!(m12.expr_len(), 2);

    let m45 = Mmc3::new(spec(45, 0)).unwrap();
    assert_eq!(m45.cells.len_at(9), Some(5));
    assert_eq!(m45.cells.capacity_at(9), Some(8));
    assert_eq!(m45.expr_len(), 5);

    let m114 = Mmc3::new(spec(114, 0)).unwrap();
    assert_eq!(m114.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m114.cells.tag_at(10), Some(&b"CMDI\0"[..]));
    assert_eq!(m114.cells.len_at(9), Some(1));

    let m118 = Mmc3::new(spec(118, 0)).unwrap();
    assert_eq!(m118.cells.tag_at(9), Some(&b"PPUC\0"[..]));
    assert_eq!(m118.cells.len(), 10);

    let m119 = Mmc3::new(spec(119, 0)).unwrap();
    assert_eq!(m119.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(m119.cells.len_at(9), Some(8192));

    // M196 has no EXPR cell but still owns an 8-byte EXPREGS store.
    let m196 = Mmc3::new(spec(196, 0)).unwrap();
    assert_eq!(m196.cells.len(), 9);
    assert_eq!(m196.expr_len(), 0);
    assert!(!m196.expr_ptr().is_null());
}

#[test]
fn hook_variant_selection_is_frozen() {
    assert_eq!(hook_variant_for_crc(0x5104833e), HOOK_HB_KICKMASTER);
    assert_eq!(hook_variant_for_crc(0x5a6860f1), HOOK_HB_KICKMASTER);
    assert_eq!(hook_variant_for_crc(0xae280e20), HOOK_HB_KICKMASTER);
    assert_eq!(hook_variant_for_crc(0xfcd772eb), HOOK_HB_PALSTARWARS);
    assert_eq!(hook_variant_for_crc(0x12345678), HOOK_HB_NORMAL);
}

#[test]
fn mapper4_power_matches_the_hand_copied_legacy_sequence() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(4, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    assert_eq!(plan.len as usize, 23);
    // engine handlers
    assert_eq!(plan.ops[0].kind, OpKind::InstallWrite as u8);
    assert_eq!(plan.ops[0].aux, HANDLER_MMC3_CMD_WRITE);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0xBFFF));
    assert_eq!(plan.ops[1].aux, HANDLER_MMC3_IRQ_WRITE);
    assert_eq!(plan.ops[1].kind, OpKind::InstallWrite as u8);
    assert_eq!(plan.ops[2].kind, OpKind::InstallRead as u8);
    assert_eq!(plan.ops[3].aux, HANDLER_MMC3_KT008_WRITE);
    assert_eq!(plan.ops[4].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[4].a, 1);
    // WRAM window
    assert_eq!(plan.ops[5].kind, OpKind::CheatRam as u8);
    assert_eq!((plan.ops[5].a, plan.ops[5].b), (8, 0x6000));
    assert_eq!(plan.ops[6].kind, OpKind::InstallWrite as u8);
    assert_eq!((plan.ops[6].a, plan.ops[6].b), (0x6000, 0x7FFF));
    assert_eq!(plan.ops[7].kind, OpKind::InstallRead as u8);
    assert_eq!(plan.ops[8].kind, OpKind::SetPrg8r as u8);
    assert_eq!((plan.ops[8].aux, plan.ops[8].a, plan.ops[8].b), (0x10, 0x6000, 0));
    // FixMMC3PRG(0)
    assert_eq!(plan.ops[9].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[9].a, plan.ops[9].b), (0x8000, 0));
    assert_eq!((plan.ops[10].a, plan.ops[10].b), (0xC000, 0x7E));
    assert_eq!((plan.ops[11].a, plan.ops[11].b), (0xA000, 1));
    assert_eq!((plan.ops[12].a, plan.ops[12].b), (0xE000, 0x7F));
    // FixMMC3CHR(0): 8 SetChr1 + mwrap SetMirror(1)
    let chr_expected = [
        (0x0000, 0), (0x0400, 1), (0x0800, 2), (0x0C00, 3),
        (0x1000, 4), (0x1400, 5), (0x1800, 6), (0x1C00, 7),
    ];
    for (i, (a, b)) in chr_expected.iter().enumerate() {
        let op = &plan.ops[13 + i];
        assert_eq!(op.kind, OpKind::SetChr1 as u8);
        assert_eq!((op.a, op.b), (*a, *b));
    }
    assert_eq!(plan.ops[21].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[21].a, 1);
    // M4Power final mirror hack (hack_m4 = mirror = 0)
    assert_eq!(plan.ops[22].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[22].a, 0);
    assert_eq!(m.a000(), 1);
    // State after power + golden body check.
    let mut body = [0u8; 17];
    assert_eq!(m.snapshot_into(&mut body).unwrap(), 17);
    assert_eq!(
        body,
        [
            0x00, 0x02, 0x04, 0x05, 0x06, 0x07, 0x00, 0x01, 0x00, 0x01, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x01, 0x00
        ]
    );
}

#[test]
fn mapper4_low_g_man_disables_wram() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(4, 0x93991433)).unwrap();
    assert!(!m.wram_enabled());
    assert_eq!(m.wram_len(), 0);
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    assert!(!plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::CheatRam as u8));
    // 5 base + 4 FixPRG + 8 SetChr1 + 1 mwrap + 1 M4Power mirror
    assert_eq!(plan.len as usize, 19);
    assert_eq!(unsafe { *mmc3opts_ptr() } & 1, 0, "no WRAM bit for Low-G-Man");
}

#[test]
fn mapper165_power_plan_is_thirty_ops_and_matches_golden_body() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(165, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    assert_eq!(plan.len as usize, 30);
    assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);
    // 5 base + 4 WRAM + 4 FixPRG = 13, then 8 cwrap calls * 2 ops each.
    for call in 0..8 {
        let fd = &plan.ops[13 + call * 2];
        assert_eq!(fd.kind, OpKind::SetChr4r as u8);
        assert_eq!((fd.aux, fd.a, fd.b), (0x10, 0x0000, 0));
        let rom = &plan.ops[14 + call * 2];
        assert_eq!(rom.kind, OpKind::SetChr4 as u8);
        assert_eq!((rom.a, rom.b), (0x1000, 1));
    }
    assert_eq!(plan.ops[29].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[29].a, 1);
    assert_eq!(m.expr0(), 0xFD);
    let mut body = [0u8; 16];
    assert_eq!(m.snapshot_into(&mut body).unwrap(), 16);
    assert_eq!(
        body,
        [
            0xA5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]
    );
}

#[test]
fn mapper134_power_uses_its_wraps_and_installs_the_6001_handler() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(134, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    assert_eq!(plan.len as usize, 19);
    // generic 5, then FixPRG with M134PW (EXPREGS[0]=0): &0x1F
    assert_eq!(plan.ops[5].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[5].a, plan.ops[5].b), (0x8000, 0));
    assert_eq!((plan.ops[6].a, plan.ops[6].b), (0xC000, 0x1E));
    assert_eq!((plan.ops[7].a, plan.ops[7].b), (0xA000, 1));
    assert_eq!((plan.ops[8].a, plan.ops[8].b), (0xE000, 0x1F));
    // FixCHR with M134CW (EXPREGS[0]=0) → 8 SetChr1
    for i in 0..8 {
        let op = &plan.ops[9 + i];
        assert_eq!(op.kind, OpKind::SetChr1 as u8);
    }
    assert_eq!(plan.ops[17].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[17].a, 1);
    assert_eq!(plan.ops[18].kind, OpKind::InstallWrite as u8);
    assert_eq!(plan.ops[18].aux, HANDLER_MMC3_M134_WRITE);
    assert_eq!((plan.ops[18].a, plan.ops[18].b), (0x6001, 0x6001));
    // 16-byte MapperStrategyA body
    let mut body = [0u8; 16];
    assert_eq!(m.snapshot_into(&mut body).unwrap(), 16);
    assert_eq!(&body[0..4], &134u32.to_le_bytes());
    assert_eq!(&body[4..16], &[0u8; 12]);
}

#[test]
fn write_dispatch_matches_legacy_handlers() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(4, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();

    // $8000: bit7 changes → FixCHR(cbase=0x1000); cmd becomes 0x80
    m.write_into(0x8000, 0x80, 0, &mut plan).unwrap();
    assert_eq!(plan.len as usize, 9);
    assert_eq!(m.cmd(), 0x80);
    // ops 0..8 are SetChr1 at cbase=0x1000; op 8 mwrap SetMirror(1)
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 0));
    assert_eq!((plan.ops[7].a, plan.ops[7].b), (0x0C00, 7));
    assert_eq!(plan.ops[8].kind, OpKind::SetMirror as u8);

    // $8001 with cmd&7==0: DRegBuf[0]=5 → two cwrap ops
    m.write_into(0x8001, 5, 0, &mut plan).unwrap();
    assert_eq!(plan.len as usize, 2);
    assert_eq!(m.dreg(0), 5);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 4));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1400, 5));

    // $A000: mwrap → A000B=1, SetMirror((1&1)^1)=0
    m.write_into(0xA000, 1, 0, &mut plan).unwrap();
    assert_eq!(m.a000(), 1);
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[0].a, 0);

    // $A001: state only
    m.write_into(0xA001, 0x5A, 0, &mut plan).unwrap();
    assert_eq!(m.a001(), 0x5A);
    assert_eq!(plan.len, 0);

    // $8000 with bit6 change triggers FixPRG (4 ops, no mwrap)
    m.write_into(0x8000, 0xC0, 0, &mut plan).unwrap();
    assert_eq!(plan.len as usize, 4);
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!(m.cmd(), 0xC0);

    // KT008 hack write: A&3==0 → fix_prg (4 ops)
    m.write_into(0x5000, 0x04, 0, &mut plan).unwrap();
    assert_eq!(m.kt_extra(), 4);
    assert_eq!(plan.len as usize, 4);
    m.write_into(0x5001, 0x08, 0, &mut plan).unwrap();
    assert_eq!(m.kt_extra(), 4);
    assert_eq!(plan.len, 0);

    // IRQ writes
    m.write_into(0xC000, 0x33, 0, &mut plan).unwrap();
    assert_eq!(m.irql(), 0x33);
    m.write_into(0xC001, 1, 0, &mut plan).unwrap();
    assert_eq!(m.irqr(), 1);
    m.write_into(0xE001, 1, 0, &mut plan).unwrap();
    assert_eq!(m.irqa(), 1);
    // status helper $A001 shouldn't be reached on 134-only address 0x6001
    m.write_into(0x6001, 0x77, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0);
    m.write_into(0xE000, 0, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].kind, OpKind::IrqEnd as u8);
    assert_eq!(plan.ops[0].aux, 1);
    assert_eq!(m.irqa(), 0);
}

#[test]
fn board134_6001_write_uses_expr_bits_in_chr_then_prg_order() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(134, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    m.write_into(0x6001, 0x22, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x22);
    // CHR first: 8 SetChr1 with (V|((0x22&0x20)<<3)=0x100) applied to even/odd masks
    assert_eq!(plan.ops[0].kind, OpKind::SetChr1 as u8);
    assert_eq!(plan.ops[0].b, 0x100);
    assert_eq!(plan.ops[1].b, 0x101);
    assert_eq!(plan.ops[7].b, 0x107);
    // FixCHR ends with mwrap SetMirror (op 8), then 4 FixPRG ops.
    assert_eq!(plan.ops[8].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[9].kind, OpKind::SetPrg8 as u8);
    assert_eq!(plan.ops[9].b, 0x20);
    assert_eq!(plan.ops[10].b, 0x3E);
    assert_eq!(plan.ops[11].b, 0x21);
    assert_eq!(plan.ops[12].b, 0x3F);
    assert_eq!(plan.len as usize, 13);
}

#[test]
fn hblank_clock_and_hook_variants() {
    let _l = lock();
    let _g = ProcGuard::new();
    // Normal: one clock per event.
    let mut m = Mmc3::new(spec(4, 0)).unwrap();
    let mut plan = Plan::new();
    m.set_irql(2);
    m.set_irqc(0);
    m.set_irqr(1);
    m.set_irqa(1);
    m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
    assert_eq!(m.irqc(), 2);
    assert_eq!(plan.len, 0);
    m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
    assert_eq!(m.irqc(), 1);
    assert_eq!(plan.len, 0);
    m.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
    assert_eq!(m.irqc(), 0);
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].kind, OpKind::IrqBegin as u8);
    assert_eq!(plan.ops[0].aux, 1);

    // KickMaster: two clocks on scanline_ref==238
    let mut kick = Mmc3::new(spec(4, 0x5104833e)).unwrap();
    assert_eq!(kick.hook_variant(), HOOK_HB_KICKMASTER);
    kick.set_irqc(5);
    kick.event_into(EVENT_HBLANK, 238, 238, &mut plan).unwrap();
    assert_eq!(kick.irqc(), 3, "two clocks on line 238");
    kick.event_into(EVENT_HBLANK, 100, 100, &mut plan).unwrap();
    assert_eq!(kick.irqc(), 2, "one clock elsewhere");

    // PAL Star Wars: two clocks on scanline_ref==240
    let mut pal = Mmc3::new(spec(165, 0xfcd772eb)).unwrap();
    assert_eq!(pal.hook_variant(), HOOK_HB_PALSTARWARS);
    pal.set_irqc(5);
    pal.event_into(EVENT_HBLANK, 240, 240, &mut plan).unwrap();
    assert_eq!(pal.irqc(), 3);
    pal.event_into(EVENT_HBLANK, 238, 238, &mut plan).unwrap();
    assert_eq!(pal.irqc(), 2);
}

#[test]
fn ppu_chr_read_hook_drives_board165_only() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(165, 0)).unwrap();
    let mut plan = Plan::new();
    // Power leaves (0,4) in DRegBuf[0], DRegBuf[2] and EXPREGS[0]=0xFD.
    m.power_into(&mut plan).unwrap();
    // FD event: DRegBuf[0]=0 → SetChr4r(0x10,0,0); DRegBuf[2]=4 → SetChr4(0x1000,1)
    m.event_into(EVENT_PPU_CHR_READ, 0x1FD0, 0, &mut plan).unwrap();
    assert_eq!(plan.len as usize, 2);
    assert_eq!(plan.ops[0].kind, OpKind::SetChr4r as u8);
    assert_eq!((plan.ops[0].aux, plan.ops[0].a, plan.ops[0].b), (0x10, 0, 0));
    assert_eq!(plan.ops[1].kind, OpKind::SetChr4 as u8);
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1000, 1));

    // FE event uses DRegBuf[1]=2 -> 2>>2=0 -> SetChr4(0,0)
    m.event_into(EVENT_PPU_CHR_READ, 0x1FE0, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0xFE);
    assert_eq!(plan.len as usize, 2);
    assert_eq!(plan.ops[0].kind, OpKind::SetChr4 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0, 0));
    // DRegBuf[4]=6 -> 6>>2=1
    assert_eq!(plan.ops[1].kind, OpKind::SetChr4 as u8);
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1000, 1));

    // Non-matching address: empty.
    m.event_into(EVENT_PPU_CHR_READ, 0x1FC0, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0);

    // Board 4 ignores PpuChrRead.
    let mut m4 = Mmc3::new(spec(4, 0)).unwrap();
    m4.event_into(EVENT_PPU_CHR_READ, 0x1FD0, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0);
}

#[test]
fn reset_and_resync_plans() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(134, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    // dirty state
    m.set_expr0(0x5A);
    m.set_dreg(3, 0x77);
    m.set_cmd(0x40);
    m.reset_into(&mut plan).unwrap();
    assert_eq!(m.expr0(), 0);
    assert_eq!(m.cmd(), 0);
    assert_eq!(m.dreg(3), 5);
    assert_eq!(plan.len as usize, 13); // FixPRG 4 + FixCHR 8 + mwrap 1

    // Resync uses current cmd: set cmd=0x40 → FixPRG(0x40) branches bit0x40
    m.set_cmd(0x40);
    m.resync_into(&mut plan).unwrap();
    assert_eq!(plan.len as usize, 13);
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0xC000, 0)); // dreg[6] with 0x40 branch
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x8000, 0x1E));
}

#[test]
fn snapshot_refuses_short_buffers() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(4, 0)).unwrap();
    let mut dst = [0xAAu8; 16];
    assert_eq!(m.snapshot_into(&mut dst), Err(MapperError::BadState));
    assert_eq!(dst, [0xAAu8; 16]);
    assert_eq!(m.snapshot_into(&mut dst[..]), Err(MapperError::BadState));
}

// ---------------------------------------------------------------------------
// P3 / P4 coverage: all 41 Init boards, wrap / write / reset / event / state
// ---------------------------------------------------------------------------

#[test]
fn all_board_plans_fit_the_32_op_capacity() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();
    for &code in ALL_BOARD_CODES {
        // Start from the worst case: leaked mmc3opts forces the WRAM window
        // branch in GenMMC3Power even for wram=0 boards.
        unsafe { *mmc3opts_ptr() = 0xFF };
        let mut m = Mmc3::new(spec(code, 0)).unwrap();
        m.power_into(&mut plan).unwrap();
        assert!(
            plan.len as usize <= crate::plan::MAX_PLAN_OPS,
            "board {code} power plan is {} ops",
            plan.len
        );
        assert!(plan.len > 0, "board {code} power plan is empty");
        m.reset_into(&mut plan).unwrap();
        assert!(
            plan.len as usize <= crate::plan::MAX_PLAN_OPS,
            "board {code} reset plan is {} ops",
            plan.len
        );
        m.resync_into(&mut plan).unwrap();
        assert!(
            plan.len as usize <= crate::plan::MAX_PLAN_OPS,
            "board {code} resync plan is {} ops",
            plan.len
        );
    }
}

#[test]
fn all_boards_snapshot_is_16_bytes_with_their_board_code() {
    let _l = lock();
    let _g = ProcGuard::new();
    for &code in ALL_BOARD_CODES {
        let m = Mmc3::new(spec(code, 0)).unwrap();
        let mut body = [0u8; 17];
        let n = m.snapshot_into(&mut body).unwrap();
        if code == 4 {
            assert_eq!(n, 17);
        } else {
            assert_eq!(n, 16, "board {code} state body length");
            assert_eq!(&body[0..4], &code.to_le_bytes(), "board {code} mapper field");
            assert_eq!(&body[4..16], &[0u8; 12], "board {code} header fields");
        }
    }
}

#[test]
fn init_process_cells_follow_legacy() {
    let _l = lock();
    let _g = ProcGuard::new();
    // Mapper 12: wram 8 → mmc3opts bit0; Init sets isRevB=0.
    let _m12 = Mmc3::new(spec(12, 0)).unwrap();
    assert_eq!(unsafe { *mmc3opts_ptr() } & 1, 1);
    assert_eq!(unsafe { *(isrevb_ptr() as *const i32) }, 0);
    assert_eq!(unsafe { *mmc3opts_ptr() } & 2, 0, "battery arg is 0 in spec");

    let _g2 = ProcGuard::new();
    // Mapper 114: wram 0, Init sets isRevB=0.
    let _m114 = Mmc3::new(spec(114, 0)).unwrap();
    assert_eq!(unsafe { *mmc3opts_ptr() } & 1, 0);
    assert_eq!(unsafe { *(isrevb_ptr() as *const i32) }, 0);

    let _g3 = ProcGuard::new();
    // Mapper 165 leaves isRevB at 1 and sets bit0 for its 8 KiB WRAM.
    let _m165 = Mmc3::new(spec(165, 0)).unwrap();
    assert_eq!(unsafe { *mmc3opts_ptr() } & 1, 1);
    assert_eq!(unsafe { *(isrevb_ptr() as *const i32) }, 1);
}

#[test]
fn board_write_handlers_p1() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 37: $6000-7FFF sets EXPREGS[0]=(V&6)>>1 then FixPRG/FixCHR.
    let mut m37 = Mmc3::new(spec(37, 0)).unwrap();
    m37.power_into(&mut plan).unwrap();
    m37.write_into(0x6000, 0x04, 0, &mut plan).unwrap();
    assert_eq!(m37.expr0(), 2);
    assert_eq!(plan.len as usize, 13);
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0x10));

    // 44: $A000-$BFFF odd/even split.
    let mut m44 = Mmc3::new(spec(44, 0)).unwrap();
    m44.power_into(&mut plan).unwrap();
    m44.write_into(0xA001, 0x05, 0, &mut plan).unwrap();
    assert_eq!(m44.expr0(), 5);
    assert_eq!(plan.len as usize, 13);
    assert_eq!(plan.ops[0].b, 0x50);
    // even address delegates to MMC3_CMDWrite: $A000 -> mwrap (1 op)
    m44.write_into(0xA000, 0x00, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].kind, OpKind::SetMirror as u8);
    assert_eq!(m44.a000(), 0);

    // 47: $6000-7FFF sets EXPREGS[0]=V&1 then FixPRG/FixCHR.
    let mut m47 = Mmc3::new(spec(47, 0)).unwrap();
    m47.power_into(&mut plan).unwrap();
    m47.write_into(0x6000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m47.expr0(), 1);
    assert_eq!(plan.ops[0].b, 0x10);

    // 49: write only takes effect when A001 bit7 is set; $6000 read is ANull.
    let mut m49 = Mmc3::new(spec(49, 0)).unwrap();
    m49.power_into(&mut plan).unwrap();
    assert!(plan
        .ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::InstallRead as u8 && op.aux == HANDLER_ANULL));
    m49.write_into(0x6000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m49.expr0(), 0, "A001 bit7 clear ignores the write");
    m49.write_into(0xA001, 0x80, 0, &mut plan).unwrap();
    assert_eq!(m49.a001(), 0x80);
    m49.write_into(0x6000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m49.expr0(), 1);
    // EXPREGS[0]&1 => setprg8 with V&0xF | (EXPREGS[0]&0xC0)>>2
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);

    // 52: WRAM lock path and register path.
    let mut m52 = Mmc3::new(spec(52, 0)).unwrap();
    m52.power_into(&mut plan).unwrap();
    m52.write_into(0x6000, 0x80, 0, &mut plan).unwrap();
    assert_eq!(m52.expr_at(0), 0x80);
    assert_eq!(m52.expr_at(1), 0x80);
    m52.write_into(0x6123, 0x55, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0, "EXPREGS[1] nonzero locks the window to WRAM");
    assert_eq!(m52.wram.as_ref().unwrap()[0x123], 0x55);
}

#[test]
fn board_write_handlers_p2() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 45: write window $6000-$7FFF, EXPREGS rotator + WRAM lock, reset counter.
    let mut m45 = Mmc3::new(spec(45, 0)).unwrap();
    m45.power_into(&mut plan).unwrap();
    for i in 0..6 {
        assert_eq!(m45.expr_at(i), 0, "M45Power clears EXPREGS[0..6]");
    }
    m45.write_into(0x6000, 0x11, 0, &mut plan).unwrap();
    assert_eq!(m45.expr_at(0), 0x11);
    assert_eq!(m45.expr_at(4), 1);
    m45.write_into(0x6000, 0x22, 0, &mut plan).unwrap();
    assert_eq!(m45.expr_at(1), 0x22);
    assert_eq!(m45.expr_at(4), 2);
    m45.set_expr_at(3, 0x40);
    m45.write_into(0x6123, 0x77, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0);
    assert_eq!(m45.wram.as_ref().unwrap()[0x123], 0x77);
    m45.set_expr_at(5, 0xFF);
    m45.reset_into(&mut plan).unwrap();
    for i in 0..5 {
        assert_eq!(m45.expr_at(i), 0, "M45Reset zeroes EXPREGS[0..5]");
    }
    assert_eq!(m45.expr_at(5), 0, "0xFF + 1 wraps to 0 & 7");
    m45.reset_into(&mut plan).unwrap();
    assert_eq!(m45.expr_at(5), 1);

    // 12: write $4100-$5FFF sets EXPREGS[0]=V&1, EXPREGS[1]=(V&0x10)>>4;
    // reset toggles EXPREGS[2] and clears 0/1.
    let mut m12 = Mmc3::new(spec(12, 0)).unwrap();
    m12.power_into(&mut plan).unwrap();
    assert_eq!(m12.expr_at(2), 1);
    m12.write_into(0x4100, 0x11, 0, &mut plan).unwrap();
    assert_eq!((m12.expr_at(0), m12.expr_at(1)), (1, 1));
    m12.reset_into(&mut plan).unwrap();
    assert_eq!((m12.expr_at(0), m12.expr_at(1)), (0, 0));
    assert_eq!(m12.expr_at(2), 0);
    m12.reset_into(&mut plan).unwrap();
    assert_eq!(m12.expr_at(2), 1);

    // 115: write at $5080/$6000/$6001 plus unconditional FixPRG.
    let mut m115 = Mmc3::new(spec(115, 0)).unwrap();
    m115.power_into(&mut plan).unwrap();
    m115.write_into(0x5080, 0xAB, 0, &mut plan).unwrap();
    assert_eq!(m115.expr_at(2), 0xAB);
    assert_eq!(plan.len as usize, 4, "FixMMC3PRG only");
    m115.write_into(0x6000, 0x80, 0, &mut plan).unwrap();
    assert_eq!(m115.expr0(), 0x80);
    // Handle the 0x80 bit: pwrap emits two SetPrg16 ops per call.
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg16 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0));
    assert_eq!(plan.ops[1].kind, OpKind::SetPrg16 as u8);
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0xC000, 0));
    m115.write_into(0x6001, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m115.expr_at(1), 1);

    // 114: permuted command writes + cmdin latch + ExWrite.
    let mut m114 = Mmc3::new(spec(114, 0)).unwrap();
    m114.power_into(&mut plan).unwrap();
    assert_eq!(unsafe { *(isrevb_ptr() as *const i32) }, 0);
    m114.write_into(0x5080, 0x5A, 0, &mut plan).unwrap();
    // Only $5000-$7FFF is M114ExWrite; $5080 falls in that window.
    assert_eq!(m114.expr0(), 0x5A);
    m114.write_into(0xA000, 0x03, 0, &mut plan).unwrap();
    assert_eq!(m114.cmd(), M114_PERM[3]);
    assert_eq!(m114.cmdin(), 1);
    m114.write_into(0xC000, 0x07, 0, &mut plan).unwrap();
    assert_eq!(m114.cmdin(), 0);
    assert_eq!(m114.dreg(5), 7);
    m114.write_into(0x8001, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m114.a000(), 0x01, "0x8001 maps to MMC3_CMDWrite(0xA000,V)");
}

#[test]
fn board_write_handlers_p3() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 196: $6000-$6FFF WriteLo switches PRG to the 32K bank in EXPREGS[1].
    let mut m196 = Mmc3::new(spec(196, 0)).unwrap();
    m196.power_into(&mut plan).unwrap();
    m196.write_into(0x6000, 0xAB, 0, &mut plan).unwrap();
    assert_eq!(m196.expr0(), 1);
    assert_eq!(m196.expr_at(1), 0x0B);
    assert_eq!(plan.len as usize, 4);
    for i in 0..4 {
        assert_eq!(plan.ops[i].kind, OpKind::SetPrg32 as u8);
        assert_eq!((plan.ops[i].a, plan.ops[i].b), (0x8000, 0x0B));
    }
    // $8002 -> permuted to $8003 -> cmd handler 0x8001 writes DRegBuf[0].
    m196.write_into(0x8002, 0x5A, 0, &mut plan).unwrap();
    // (cmd is 0) A becomes 0x8002|0|1|1 = 0x8003; 0x8003&0xE001 = 0x8001.
    assert_eq!(m196.dreg(0), 0x5A);

    // UNLMaliSB: custom $8000-$FFFF translation.
    let mut mali = Mmc3::new(spec(BOARD_UNL_MALISB, 0)).unwrap();
    mali.power_into(&mut plan).unwrap();
    mali.write_into(0x8002, 0x01, 0, &mut plan).unwrap();
    // A = (0x8002 & 0xFFFE) | ((0x8002>>3)&1) = 0x8002 -> cmd 0x8000 (bit6/7 0)
    assert_eq!(mali.cmd(), 1);
    assert_eq!(plan.len, 0, "cmd write with unchanged bit6/bit7 emits no mapping op");

    // 205: register write + split-chip mapping.
    let mut m205 = Mmc3::new(spec(205, 0)).unwrap();
    m205.power_into(&mut plan).unwrap();
    m205.write_into(0x6000, 0x03, 0, &mut plan).unwrap();
    assert_eq!(m205.expr0(), 3);
    let mut p205_split = spec(205, 0);
    p205_split.split_prg_chip = 1;
    p205_split.split_chr_chip = 1;
    let mut m205s = Mmc3::new(p205_split).unwrap();
    m205s.power_into(&mut plan).unwrap();
    m205s.write_into(0x6000, 0x02, 0, &mut plan).unwrap();
    assert_eq!(m205s.expr0(), 2);
    // first FixPRG pwrap: e0=2 → chip 1, bank 0
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8r as u8);
    assert_eq!((plan.ops[0].aux, plan.ops[0].a, plan.ops[0].b), (1, 0x8000, 0));
    // first FixCHR cwrap: chip 1 (SetChr1r)
    let first_chr = plan
        .ops
        .iter()
        .position(|op| op.kind == OpKind::SetChr1r as u8)
        .expect("split CHR mapping emitted SetChr1r");
    assert_eq!(plan.ops[first_chr].aux, 1);

    // 249: $5000 exact register write; 5001 still KT008.
    let mut m249 = Mmc3::new(spec(249, 0)).unwrap();
    m249.power_into(&mut plan).unwrap();
    let n_power = plan.len;
    m249.write_into(0x5000, 0x02, 0, &mut plan).unwrap();
    assert_eq!(m249.expr0(), 2);
    assert_eq!(plan.len as usize, 13);
    m249.write_into(0x5004, 0x04, 0, &mut plan).unwrap();
    assert_eq!(m249.expr0(), 2, "$5004 stays on the KT008 handler");
    assert_eq!(m249.kt_extra(), 4, "KT008HackWrite only reacts to A&3==0");
    let _ = n_power;

    // 250: address defines both the command value and the mangled address.
    let mut m250 = Mmc3::new(spec(250, 0)).unwrap();
    m250.power_into(&mut plan).unwrap();
    m250.write_into(0x80FF, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m250.cmd(), 0xFF);
    assert_eq!(m250.dreg(0), 0);

    // 254: $8000 sets EXPREGS[0]=0xFF, $A001 sets EXPREGS[1], then CMDWrite.
    let mut m254 = Mmc3::new(spec(254, 0)).unwrap();
    m254.power_into(&mut plan).unwrap();
    m254.write_into(0x8000, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m254.expr0(), 0xFF);
    m254.write_into(0xA001, 0x55, 0, &mut plan).unwrap();
    assert_eq!(m254.expr_at(1), 0x55);
    assert_eq!(m254.a001(), 0x55);

    // 406: address permutation $8002 -> $8003 writes DRegBuf[0].
    let mut m406 = Mmc3::new(spec(406, 0)).unwrap();
    m406.power_into(&mut plan).unwrap();
    m406.write_into(0x8002, 0x5A, 0, &mut plan).unwrap();
    assert_eq!(m406.cmd(), 0x00);
    assert_eq!(m406.dreg(0), 0x5A);

    // GN45: write0 takes bank bits from the ADDRESS and latches mode from A&0x80.
    let mut gn = Mmc3::new(spec(361, 0)).unwrap();
    gn.power_into(&mut plan).unwrap();
    gn.write_into(0x6030, 0x00, 0, &mut plan).unwrap();
    assert_eq!(gn.expr0(), 0x30);
    assert_eq!(gn.expr_at(2), 0);
    gn.write_into(0x6080, 0x00, 0, &mut plan).unwrap();
    assert_eq!(gn.expr_at(2), 0x80);
    gn.write_into(0x6123, 0x77, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 0);
    assert_eq!(gn.wram.as_ref().unwrap()[0x123], 0x77);
    gn.reset_into(&mut plan).unwrap();
    assert_eq!((gn.expr0(), gn.expr_at(2)), (0, 0));
    gn.write_into(0x7000, 0x25, 0, &mut plan).unwrap();
    assert_eq!(gn.expr0(), 0x20, "write1 takes bank bits from the VALUE");
}

#[test]
fn board_245_write_and_power_stay_inside_capacity() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(245, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    assert!(plan.len as usize <= crate::plan::MAX_PLAN_OPS);
    // Final EXPREGS[0] is DRegBuf[5] (default 7) after the reset FixCHR.
    assert_eq!(m.expr0(), 7);
    // 8 SetChr1 + one deferred FixPRG (4 pwrap) + mwrap mirror = 13.
    m.set_cmd(0);
    m.resync_into(&mut plan).unwrap();
    // FixPRG (4) + FixCHR: 8 SetChr1 + deferred FixPRG (4) + mwrap mirror (1).
    assert_eq!(plan.len as usize, 17);
    // A $8001 write with cmd&7=0 calls M245CW twice: each emits SetChr1 plus
    // FixPRG (4 pwrap) = 10 ops, still below capacity.
    let mut m2 = Mmc3::new(spec(245, 0)).unwrap();
    m2.power_into(&mut plan).unwrap();
    m2.write_into(0x8001, 0x05, 0, &mut plan).unwrap();
    assert_eq!(plan.len as usize, 10);
    assert_eq!(m2.expr0(), 5);
}

#[test]
fn tks_ppu_event_and_mwrap_mode() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut m = Mmc3::new(spec(118, 0)).unwrap();
    let mut plan = Plan::new();
    m.power_into(&mut plan).unwrap();
    // TKSWRAP during power wrote TKSMIR[0..8]=0; mwrap is GENNOM (no mirror
    // op from mwrap in FixCHR).
    assert_eq!(m.tksmir_get(4), 0);
    // $1000 read: PPUCHRBus=4, mirror = MI_0 + TKSMIR[4] = 2.
    m.event_into(EVENT_PPU_CHR_READ, 0x1000, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[0].a, MI_0);
    // cwrap at A=0x1000 with V=0x80 latches TKSMIR[4]=1 and mirrors MI_0+1.
    m.tksmir_set(4, 0);
    m.write_into(0x8000, 0x00, 0, &mut plan).unwrap();
    m.write_into(0x8001, 0x02, 0, &mut plan).unwrap(); // cmd=0: cwrap(0,DReg0=2)...
    // Directly exercise the wrap through write 0x8001 with cmd low 3 == 2:
    m.write_into(0x8000, 0x02, 0, &mut plan).unwrap();
    m.write_into(0x8001, 0x80, 0, &mut plan).unwrap();
    assert_eq!(m.tksmir_get(4), 1);
    let last = (plan.len - 1) as usize;
    assert_eq!(plan.ops[last].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[last].a, MI_0 + 1);
    assert_eq!(plan.ops[last - 1].kind, OpKind::SetChr1 as u8);
    assert_eq!(plan.ops[last - 1].b, 0x00, "TKSWRAP masks the CHR bank to 7 bits");
    // The PPU read event re-applies the mirror latched for that bank.
    m.event_into(EVENT_PPU_CHR_READ, 0x1000, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 1);
    assert_eq!(plan.ops[0].a, MI_0 + 1);
}

#[test]
fn m119_tqwrap_and_mother_chr_banks() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();
    // 119/TQROM: TQWRAP -> setchr1r((V&0x40)>>2, A, V&0x3F)
    let mut m119 = Mmc3::new(spec(119, 0)).unwrap();
    m119.power_into(&mut plan).unwrap();
    m119.write_into(0x8000, 0x00, 0, &mut plan).unwrap();
    m119.write_into(0x8001, 0x45, 0, &mut plan).unwrap();
    assert_eq!(plan.len, 2, "cmd&7==0 calls TQWRAP twice (even/odd)");
    assert_eq!(plan.ops[0].kind, OpKind::SetChr1r as u8);
    assert_eq!((plan.ops[0].aux, plan.ops[0].a, plan.ops[0].b), (0x10, 0x0000, 0x04));

    // 76: M76CW only maps A >= 0x1000 with setchr2((A & 0xC00) << 1, V)
    let mut m76 = Mmc3::new(spec(76, 0)).unwrap();
    m76.power_into(&mut plan).unwrap();
    m76.resync_into(&mut plan).unwrap();
    assert_eq!(plan.len as usize, 4 + 4 + 1);
    let mut chr2 = plan.ops.iter().filter(|op| op.kind == OpKind::SetChr2 as u8);
    let first = chr2.next().unwrap();
    assert_eq!((first.a, first.b), (0, 4), "DRegBuf[2] = 4");
    assert_eq!(chr2.next().unwrap().a, 0x800);

    // 191/192/194/195 chip selection.
    for &(code, val, chip, expect_bank) in &[
        (191u32, 0x80u8, 0x10u32, 0x80u32),
        (191, 0x06, 0, 0x06),
        (192, 0x08, 0x10, 0x08),
        (192, 0x0A, 0x10, 0x0A),
        (192, 0x0C, 0, 0x0C),
        (194, 0x00, 0x10, 0x00),
        (194, 0x02, 0, 0x02),
        (195, 0x02, 0x10, 0x02),
        (195, 0x04, 0, 0x04),
    ] {
        let mut m = Mmc3::new(spec(code, 0)).unwrap();
        m.power_into(&mut plan).unwrap();
        m.write_into(0x8000, 0x00, 0, &mut plan).unwrap();
        // Reg 0 is the first cwrap of $8001 with cmd&7 == 0: two calls.
        m.write_into(0x8001, val, 0, &mut plan).unwrap();
        assert_eq!(plan.ops[0].kind, OpKind::SetChr1r as u8, "board {code} v {val:#x}");
        assert_eq!((plan.ops[0].aux, plan.ops[0].b), (chip as u8, expect_bank));
    }
}

#[test]
fn reset_semantics_cover_clear_toggle_and_counter() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 12: clears EXPREGS[0..1], toggles EXPREGS[2], resets the core registers.
    let mut m12 = Mmc3::new(spec(12, 0)).unwrap();
    m12.power_into(&mut plan).unwrap();
    m12.write_into(0x4100, 0x11, 0, &mut plan).unwrap();
    assert_eq!((m12.expr_at(0), m12.expr_at(1), m12.expr_at(2)), (1, 1, 1));
    m12.reset_into(&mut plan).unwrap();
    assert_eq!((m12.expr_at(0), m12.expr_at(1), m12.expr_at(2)), (0, 0, 0));
    assert_eq!(m12.dreg(3), 5);
    m12.reset_into(&mut plan).unwrap();
    assert_eq!(m12.expr_at(2), 1);

    // 37 / 49 / 52 / 114: reset clears the listed EXPREGS bytes.
    let mut m37 = Mmc3::new(spec(37, 0)).unwrap();
    m37.power_into(&mut plan).unwrap();
    m37.write_into(0x6000, 0x06, 0, &mut plan).unwrap();
    assert_eq!(m37.expr0(), 3);
    m37.reset_into(&mut plan).unwrap();
    assert_eq!(m37.expr0(), 0);

    let mut m49 = Mmc3::new(spec(49, 0)).unwrap();
    m49.power_into(&mut plan).unwrap();
    m49.write_into(0xA001, 0x80, 0, &mut plan).unwrap();
    m49.write_into(0x6000, 0x42, 0, &mut plan).unwrap();
    assert_eq!(m49.expr0(), 0x42);
    m49.reset_into(&mut plan).unwrap();
    assert_eq!(m49.expr0(), 0);

    let mut m52 = Mmc3::new(spec(52, 0)).unwrap();
    m52.power_into(&mut plan).unwrap();
    m52.write_into(0x6000, 0x80, 0, &mut plan).unwrap();
    assert_eq!((m52.expr_at(0), m52.expr_at(1)), (0x80, 0x80));
    m52.reset_into(&mut plan).unwrap();
    assert_eq!((m52.expr_at(0), m52.expr_at(1)), (0, 0));

    let mut m114 = Mmc3::new(spec(114, 0)).unwrap();
    m114.power_into(&mut plan).unwrap();
    m114.write_into(0x5000, 0x5A, 0, &mut plan).unwrap();
    assert_eq!(m114.expr0(), 0x5A);
    m114.reset_into(&mut plan).unwrap();
    assert_eq!(m114.expr0(), 0);

    // 45: clears EXPREGS[0..4] and advances the unsaved counter (5).
    let mut m45 = Mmc3::new(spec(45, 0)).unwrap();
    m45.power_into(&mut plan).unwrap();
    for i in 0..4 {
        m45.write_into(0x6000, 0x11 * (i as u8 + 1), 0, &mut plan).unwrap();
    }
    assert_eq!(m45.expr_at(0), 0x11);
    assert_eq!(m45.expr_at(5), 0);
    m45.reset_into(&mut plan).unwrap();
    for i in 0..5 {
        assert_eq!(m45.expr_at(i), 0);
    }
    assert_eq!(m45.expr_at(5), 1);
    m45.reset_into(&mut plan).unwrap();
    assert_eq!(m45.expr_at(5), 2);
    // 0xFF wraps to 0 before incrementing, then advances to 1.
    m45.set_expr_at(5, 0xFF);
    m45.reset_into(&mut plan).unwrap();
    assert_eq!(m45.expr_at(5), 0);
    m45.reset_into(&mut plan).unwrap();
    assert_eq!(m45.expr_at(5), 1);

    // 205: clears EXPREGS[0] and flips the solder-pad bit EXPREGS[1] ^= 2.
    let mut m205 = Mmc3::new(spec(205, 0)).unwrap();
    m205.power_into(&mut plan).unwrap();
    m205.write_into(0x6000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m205.expr0(), 1);
    m205.reset_into(&mut plan).unwrap();
    assert_eq!((m205.expr_at(0), m205.expr_at(1)), (0, 2));
    m205.reset_into(&mut plan).unwrap();
    assert_eq!((m205.expr_at(0), m205.expr_at(1)), (0, 0));

    // GN45: reset clears EXPREGS[0] and the runtime-only EXPREGS[2].
    let mut gn = Mmc3::new(spec(361, 0)).unwrap();
    gn.power_into(&mut plan).unwrap();
    gn.write_into(0x60B0, 0x00, 0, &mut plan).unwrap();
    assert_eq!((gn.expr0(), gn.expr_at(2)), (0x30, 0x80));
    gn.reset_into(&mut plan).unwrap();
    assert_eq!((gn.expr0(), gn.expr_at(2)), (0, 0));
}
// ---------------------------------------------------------------------------
// External MMC3-derived boards (external plan P1): the three group-1 boards.
// ---------------------------------------------------------------------------

#[test]
fn external_6035052_protection_register_matches_legacy() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(238, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    // AddExState(EXPREGS, 6, 0, "EXPR") -> one EXPR cell after the nine
    // generic MMC3 cells.
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m.cells.len_at(9), Some(6));
    assert_eq!(m.cells.capacity_at(9), Some(8));
    // The board installs its own window AFTER the kernel's, so $4020-$7FFF
    // (which contains the KT-008 window $5000-$5FFF) is the board's.
    let installs: Vec<(u8, u32, u32)> = plan.ops[..plan.len as usize]
        .iter()
        .filter(|op| op.kind == OpKind::InstallWrite as u8)
        .map(|op| (op.aux, op.a, op.b))
        .collect();
    assert!(
        installs.contains(&(HANDLER_MMC3_6035052_WRITE, 0x4020, 0x7FFF)),
        "the board's write window is not installed: {installs:?}"
    );
    assert!(
        plan.ops[..plan.len as usize]
            .iter()
            .any(|op| op.kind == OpKind::InstallRead as u8
                && op.aux == HANDLER_MMC3_6035052_READ
                && op.a == 0x4020
                && op.b == 0x7FFF),
        "the board's read window is not installed"
    );

    // lut[V & 3] = {0x00, 0x02, 0x02, 0x03}
    for (value, want) in [(0x00u8, 0x00u8), (0x01, 0x02), (0x02, 0x02), (0x03, 0x03)] {
        m.write_into(0x4020, value, 0, &mut plan).unwrap();
        assert_eq!(m.expr0(), want, "write {value:#04x}");
    }
    // $5000-$5FFF belongs to the board as well, so the KT-008 hack must not
    // run on it.
    m.write_into(0x5000, 0x02, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x02);
    assert_eq!(m.kt_extra(), 0, "the KT-008 handler must not run on 603-5052");
}

#[test]
fn external_a9746_decoder_matches_legacy() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(219, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(6));
    // The board replaces the kernel's command window.
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_A9746_WRITE
            && op.a == 0x8000
            && op.b == 0xBFFF
    }));

    // $8000 -> EXPREGS[1] = V, EXPREGS[0] = 0.
    m.write_into(0x8000, 0x26, 0, &mut plan).unwrap();
    assert_eq!((m.expr0(), m.expr_at(1)), (0, 0x26));
    // $8002 -> EXPREGS[0] = V, EXPREGS[1] = 0.
    m.write_into(0x8002, 0x23, 0, &mut plan).unwrap();
    assert_eq!((m.expr0(), m.expr_at(1)), (0x23, 0));
    // $8001 with EXPREGS[0] == 0x23 -> setprg8($E000, bits_rev).
    m.write_into(0x8001, 0x04, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0xE000, 0x08));
    // $8001 with EXPREGS[1] == 0x09 -> setchr1($0000, EXPREGS[2] | (V >> 1)).
    m.write_into(0x8000, 0x09, 0, &mut plan).unwrap();
    assert_eq!((m.expr0(), m.expr_at(1)), (0, 0x09));
    m.write_into(0x8001, 0x06, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetChr1 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x0000, 0x03));
}

#[test]
fn external_kof97_permutation_matches_legacy() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(BOARD_KOF97, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    // KOF97 registers no EXPR chunk.
    assert_eq!(m.cells.len(), 9);
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_KOF97_CMD_WRITE
            && op.a == 0x8000
            && op.b == 0xA000
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_KOF97_IRQ_WRITE
            && op.a == 0xC000
            && op.b == 0xF000
    }));

    // V = (V & 0xD8) | ((V & 0x20) >> 4) | ((V & 4) << 3) | ((V & 2) >> 1)
    //     | ((V & 1) << 2): 0x46 -> 0x61.
    m.write_into(0x8000, 0x46, 0, &mut plan).unwrap();
    assert_eq!(m.cmd(), 0x61);
    // $9000 folds onto $8001 (a data write into DRegBuf[cmd & 7]).
    m.write_into(0x9000, 0x0A, 0, &mut plan).unwrap();
    assert_eq!(m.dreg(1), 0x09, "0x0A -> 0x09");
    // $D000 folds onto $C001 (reload) and $F000 onto $E001 (enable).
    m.write_into(0xD000, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m.irqr(), 1);
    m.write_into(0xF000, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m.irqa(), 1);
}
// ---------------------------------------------------------------------------
// External plan P2 (group 2): 158B / 189 / 208 / F-15.
// ---------------------------------------------------------------------------

#[test]
fn external_158b_protection_register_and_modes() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(258, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(8));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_158B_PROT_WRITE
            && op.a == 0x5000
            && op.b == 0x5FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallRead as u8
            && op.aux == HANDLER_MMC3_158B_PROT_READ
            && op.a == 0x5000
            && op.b == 0x5FFF
    }));

    // A write to $5000 lands in EXPREGS[0] and re-runs the PRG fix.
    m.write_into(0x5000, 0x03, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x03);
    assert!(plan.len > 0, "the index-0 write re-runs the PRG fix");
    // Any other index only stores the byte.
    m.write_into(0x5007, 0x5A, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(7), 0x5A);

    // 32 KiB mode (EXPREGS[0] bit 7 AND bit 5): one SetPrg32.
    m.set_cmd(0x06);
    m.set_expr0(0xA2);
    m.write_into(0x8001, 0x00, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg32 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 1), "bank 2 >> 1");

    // 16 KiB mode (bit 7 clear): the plain 8 KiB window.
    m.set_expr0(0x02);
    m.write_into(0x8001, 0x07, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 7));
}

#[test]
fn external_189_write_and_wrap() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(189, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(2));
    // The power clears EXPREGS[0..1].
    assert_eq!((m.expr0(), m.expr_at(1)), (0, 0));
    // The write window $4120-$7FFF replaces the kernel's $5000-$5FFF window.
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_189_WRITE
            && op.a == 0x4120
            && op.b == 0x7FFF
    }));

    // The write stores V | (V >> 4).
    m.write_into(0x5000, 0x21, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x23);

    // The wrap is a 32 KiB window behind EXPREGS[0] & 7.
    m.set_cmd(0x06);
    m.write_into(0x8001, 0x00, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg32 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 3));
}

#[test]
fn external_208_write_and_protection() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(208, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(6));
    // The power seeds EXPREGS[5] = 3.
    assert_eq!(m.expr_at(5), 3);
    for (lo, hi) in [(0x4800u32, 0x4FFFu32), (0x6800, 0x6FFF)] {
        assert!(plan.ops[..plan.len as usize].iter().any(|op| {
            op.kind == OpKind::InstallWrite as u8
                && op.aux == HANDLER_MMC3_208_WRITE
                && op.a == lo
                && op.b == hi
        }));
    }
    // Legacy's read window is inverted ($5800-$5FFF), so nothing is installed.
    assert!(!plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::InstallRead as u8 && op.a == 0x5800));

    // The bank write: EXPREGS[5] = (V & 1) | ((V >> 3) & 2).
    m.write_into(0x4800, 0x09, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(5), 1);

    // The protection write: below $5800 it stores the xor key, above it the
    // xor'ed value.
    m.write_into(0x5000, 0x12, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(4), 0x12);
    m.write_into(0x5801, 0x34, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0x34 ^ M208_LUT[0x12]);
}

#[test]
fn external_f15_write_needs_a001_bit7() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(259, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(1));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_F15_WRITE
            && op.a == 0x6000
            && op.b == 0x7FFF
    }));

    // Without A001 bit 7 the write is ignored.
    m.write_into(0x6000, 0x0A, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0);
    m.set_a001(0x80);
    m.write_into(0x6000, 0x0A, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x0A);

    // The wrap: two 16 KiB windows, the second one offset by the mode bit.
    m.set_cmd(0x06);
    m.set_expr0(0x0B);
    m.write_into(0x8001, 0x00, 0, &mut plan).unwrap();
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg16 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0x0A));
    assert_eq!(plan.ops[1].kind, OpKind::SetPrg16 as u8);
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0xC000, 0x0B));
}
#[test]
fn external_p3c_hpxx_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(BOARD_HPXX, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 13);
    assert_eq!(m.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m.cells.len_at(9), Some(8));
    assert_eq!(m.cells.tag_at(10), Some(&b"UCHR\0"[..]));
    assert_eq!(m.cells.tag_at(11), Some(&b"DPSW\0"[..]));
    assert_eq!(m.cells.tag_at(12), Some(&b"LOCK\0"[..]));
    // The low write latches EXPREGS[A & 3]; bit 7 of the value locks.
    m.write_into(0x5001, 0x22, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0x22);
    assert_eq!(m.lock(), 0);
    m.write_into(0x5002, 0x80, 0, &mut plan).unwrap();
    assert_eq!(m.lock(), 0x80);
    m.write_into(0x5000, 0x11, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(0), 0, "the lock blocks the low writes");
    // UOROM-mode cwrap maps the whole window to the selected CHR8 bank.
    m.set_expr_at(2, 0x2A);
    m.set_expr0(4);
    plan.clear();
    m.cwrap(&mut plan, 0x0400, 0).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr8 as u8, 0x2A));
    // The Reset clears the lock and advances the DPSW byte.
    m.reset_into(&mut plan).unwrap();
    assert_eq!(m.lock(), 0);
    assert_eq!(m.dpsw(), 1);
}
#[test]
fn external_p3d2b_coolboy_family_state_and_flash() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // COOLBOY (submapper 0): registers at $6000-$6FFF, CartBW at $5000.
    let mut c = Mmc3::new(spec(BOARD_COOLBOY, 0)).unwrap();
    c.power_into(&mut plan).unwrap();
    assert_eq!(c.cells.len(), 10);
    assert_eq!(c.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(c.cells.len_at(9), Some(4));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8 && op.aux == HANDLER_CART_BW && op.a == 0x5000 && op.b == 0x5FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8 && op.aux == HANDLER_MMC3_AA6023_WRITE && op.a == 0x6000 && op.b == 0x6FFF
    }));
    // MINDKIDS (submapper 1): registers at $5000-$5FFF (no CartBW there).
    let mut k = Mmc3::new(spec(BOARD_MINDKIDS, 0)).unwrap();
    k.power_into(&mut plan).unwrap();
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8 && op.aux == HANDLER_MMC3_AA6023_WRITE && op.a == 0x5000 && op.b == 0x5FFF
    }));
    assert!(!plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8 && op.aux == HANDLER_CART_BW && op.a == 0x5000
    }));
    k.set_a001(0);
    k.write_into(0x5000, 0x05, 0, &mut plan).unwrap();
    assert_eq!(k.expr0(), 0x05);
    // AA6023 with NES 2.0 submapper 2: registers at $7000-$7FFF; $6000 is WRAM.
    let spec_a2 = Mmc3Spec { submapper: 2, ..spec(BOARD_AA6023, 0) };
    let mut a = Mmc3::new(spec_a2).unwrap();
    a.power_into(&mut plan).unwrap();
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8 && op.aux == HANDLER_MMC3_AA6023_WRITE && op.a == 0x7000 && op.b == 0x7FFF
    }));
    a.set_a001(0x80);
    a.write_into(0x6000, 0x77, 0, &mut plan).unwrap();
    assert_eq!(a.expr0(), 0);
    assert_eq!(a.wram.as_ref().unwrap()[0], 0x77);
    a.write_into(0x7010, 0x33, 0, &mut plan).unwrap();
    assert_eq!(a.expr_at(0), 0x33); // $7010 & 3 == 0, written to E0
    assert_eq!(a.wram.as_ref().unwrap()[0x1010], 0x33);

    // Battery cart: EXPR + FLST/FLBA/FLBV/CFIM/FLAS (flash length = PRG size).
    let spec_b = Mmc3Spec { battery: 1, prg_banks_16k: 2, ..spec(BOARD_COOLBOY, 0) };
    let mut b = Mmc3::new(spec_b).unwrap();
    b.power_into(&mut plan).unwrap();
    assert_eq!(b.cells.len(), 15);
    assert_eq!(b.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(b.cells.tag_at(10), Some(&b"FLST\0"[..]));
    assert_eq!(b.cells.tag_at(11), Some(&b"FLBA\0"[..]));
    assert_eq!(b.cells.tag_at(12), Some(&b"FLBV\0"[..]));
    assert_eq!(b.cells.tag_at(13), Some(&b"CFIM\0"[..]));
    assert_eq!(b.cells.tag_at(14), Some(&b"FLAS\0"[..]));
    assert_eq!(b.cells.len_at(11), Some(20));
    assert_eq!(b.cells.len_at(12), Some(10));
    assert_eq!(b.cells.len_at(14), Some(32768));
    // CFI entry command: 0x8AAA <- 0x98 sets CFI mode and resets the state.
    b.write_into(0x8AAA, 0x98, 0, &mut plan).unwrap();
    assert_eq!(b.cfi_mode(), 1);
    assert_eq!(b.flash_state(), 0);
    plan.clear();
    b.pwrap(&mut plan, 0x8000, 0).unwrap();
    assert_eq!(plan.len, 4);
    assert_eq!((plan.ops[0].kind, plan.ops[0].aux, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg8r as u8, 0x11, 0x8000, 0));
    assert_eq!((plan.ops[3].aux, plan.ops[3].a, plan.ops[3].b), (0x11, 0xE000, 3));
    // 0xF0 exits CFI mode.
    b.write_into(0x8AAA, 0xF0, 0, &mut plan).unwrap();
    assert_eq!(b.cfi_mode(), 0);
    // Fill the flash buffer and erase it with the 6-write sector command.
    for i in 0..b.flash_len { b.set_flash_byte(i, 0x55); }
    for (addr, val) in [
        (0x8AAAu32, 0xAAu8), (0x8555, 0x55), (0x8AAA, 0x80),
        (0x8AAA, 0xAA), (0x8555, 0x55), (0x8AAA, 0x30),
    ] {
        b.write_into(addr, val, 0, &mut plan).unwrap();
    }
    assert_eq!(b.flash_state(), 0);
    assert!(b.flash_byte(0) == 0xFF && b.flash_byte(100) == 0xFF);
    // Byte program: 3 unlock writes then the data write (addr low12 not AAA/555).
    b.write_into(0x8AAA, 0xAA, 0, &mut plan).unwrap();
    b.write_into(0x8555, 0x55, 0, &mut plan).unwrap();
    b.write_into(0x8AAA, 0xA0, 0, &mut plan).unwrap();
    b.write_into(0x9000, 0x12, 0, &mut plan).unwrap();
    assert_eq!(b.flash_state(), 0);
    let hits = (0..b.flash_len).filter(|&i| b.flash_byte(i) == 0x12).count();
    assert_eq!(hits, 1, "one flash byte programmed");
    // Reset clears EXPREGS and the flash/cfi runtime bytes.
    b.set_cmd(0);
    b.set_expr_at(1, 0x22);
    b.set_flash_state(5);
    b.set_cfi_mode(1);
    b.reset_into(&mut plan).unwrap();
    assert_eq!(b.expr_at(1), 0);
    assert_eq!((b.flash_state(), b.cfi_mode()), (0, 0));
    // CHR wrap: E3 bit4 mixes E2 bits 3..0, E0 bits 5..3 and window bits.
    let mut w = Mmc3::new(spec(BOARD_COOLBOY, 0)).unwrap();
    w.power_into(&mut plan).unwrap();
    w.set_expr_at(0, 0x00);
    w.set_expr_at(2, 0x05);
    w.set_expr_at(3, 0x10);
    plan.clear();
    w.cwrap(&mut plan, 0x0400, 0x80).unwrap();
    assert_eq!(plan.ops[0].b, 0x80 | ((0x05u32 << 3) | ((0x0400u32 >> 10) & 7)));
    w.set_expr_at(3, 0x00);
    w.set_expr_at(0, 0x08);
    plan.clear();
    w.cwrap(&mut plan, 0x0400, 0x15).unwrap();
    assert_eq!(plan.ops[0].b, 0x15);
    w.set_expr_at(0, 0x88); // mask=0x7F: bit 3 supplies the top bit
    plan.clear();
    w.cwrap(&mut plan, 0x0400, 0x95).unwrap();
    assert_eq!(plan.ops[0].b, 0x95);
}

#[test]
fn external_p3d2a_bs4xxxr_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(BOARD_BS400R, 0)).unwrap();
    m.set_expr_at(6, 0x66);
    m.set_expr_at(7, 0x77);
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 11);
    assert_eq!(m.cells.tag_at(9), Some(&b"WRAM\0"[..]));
    assert_eq!(m.cells.len_at(9), Some(8192));
    assert_eq!(m.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(m.cells.len_at(10), Some(8));
    assert_eq!(m.cells.capacity_at(10), Some(8));
    assert!(!m.wram2.is_null());
    assert_eq!((m.expr_at(0), m.expr_at(5)), (0, 0));
    assert_eq!((m.expr_at(6), m.expr_at(7)), (0x66, 0x77), "Power clears only E0..E5");
    for op in &plan.ops[..plan.len as usize] {
        let _ = op;
    }
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_BS4XXXR_LO_WRITE
            && op.a == 0x6000
            && op.b == 0x7FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_BS4XXXR_HI_WRITE
            && op.a == 0x8000
            && op.b == 0x9FFF
    }));
    // MMC3 PRG mode: the mask select bit comes from E0 bit 1 (BS-400R) or
    // bit 6 (BS-4040R).
    m.set_expr0(0x02);
    m.set_expr_at(3, 0);
    plan.clear();
    m.pwrap(&mut plan, 0x8000, 0xFE).unwrap();
    assert_eq!(plan.len, 2);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg8 as u8, 0x8000, 0x2E));
    assert_eq!((plan.ops[1].kind, plan.ops[1].aux, plan.ops[1].a, plan.ops[1].b), (OpKind::SetPrg8r as u8, 0x10, 0x6000, 0));
    let mut m40 = Mmc3::new(spec(BOARD_BS4040R, 0)).unwrap();
    m40.power_into(&mut plan).unwrap();
    m40.set_expr0(0x02);
    m40.set_expr_at(3, 0);
    plan.clear();
    m40.pwrap(&mut plan, 0x8000, 0xFE).unwrap();
    assert_eq!(plan.ops[0].b, 0x3E, "offset 6 does not select the 0x0F mask");
    // Special mode (E3 bit 4): 16K/32K ladders and the pointer bit-6 swap.
    m.set_expr0(0x02);
    m.set_expr_at(2, 0x2A);
    m.set_expr_at(3, 0x10);
    m.set_expr_at(4, 0x44);
    m.set_expr_at(5, 0x55);
    m.set_bs_pointer(0x40);
    plan.clear();
    m.pwrap(&mut plan, 0x8000, 0).unwrap();
    assert_eq!(plan.len, 5);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0x2E));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0xA000, 0x25));
    assert_eq!((plan.ops[2].a, plan.ops[2].b), (0xC000, 0x2E));
    assert_eq!((plan.ops[3].a, plan.ops[3].b), (0xE000, 0x25));
    assert_eq!((plan.ops[4].kind, plan.ops[4].aux), (OpKind::SetPrg8r as u8, 0x10));
    m.set_bs_pointer(0);
    m.set_expr_at(3, 0x12); // bit 1: 32K mode
    plan.clear();
    m.pwrap(&mut plan, 0x8000, 0).unwrap();
    assert_eq!((plan.ops[0].b, plan.ops[2].b, plan.ops[3].b), (0x24, 0x26, 0x27));
    // CHR wrap: E3 bit 4 selects setchr8 (E2 low nibble | E0 bits 5:3 << 4);
    // otherwise setchr1 with E0 bits 5:3 << 7.
    m.set_expr0(0x08);
    m.set_expr_at(2, 0x2A);
    m.set_expr_at(3, 0x00);
    plan.clear();
    m.cwrap(&mut plan, 0x0400, 0x15).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr1 as u8, 0x95));
    m.set_expr_at(3, 0x10);
    plan.clear();
    m.cwrap(&mut plan, 0x0400, 0x15).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr8 as u8, 0x1A));
    // LoWrite: A bit 11 clear writes the board WRAM; bit 11 set latches
    // EXPREGS[A & 3] unless E3 bit 7 is set without bit 4.
    m.set_expr_at(3, 0);
    plan.clear();
    m.write_into(0x6000, 0xAB, 0, &mut plan).unwrap();
    assert_eq!(m.wram2_byte(0), 0xAB);
    assert_eq!(plan.len, 0);
    m.write_into(0x6840, 0x02, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x02);
    assert!(plan.len > 0);
    m.set_expr_at(3, 0x80);
    plan.clear();
    m.write_into(0x6841, 0xCC, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0);
    assert_eq!(m.wram2_byte(0x841), 0xCC, "E3 bit 7 without bit 4 routes to WRAM");
    m.set_expr_at(3, 0x90);
    plan.clear();
    m.write_into(0x6841, 0xDD, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0xDD, "E3 bit 4 re-enables the latch");
    // HiWrite: $8000 captures pointer = cmd ^ V before the command write;
    // $8001 updates E4/E5 only when cmd & 7 > 5.
    m.set_expr_at(3, 0);
    m.set_cmd(0x42);
    plan.clear();
    m.write_into(0x8000, 0x05, 0, &mut plan).unwrap();
    assert_eq!(m.bs_pointer(), 0x47);
    assert_eq!(m.cmd(), 0x05);
    m.set_cmd(0x05);
    m.write_into(0x8001, 0xAA, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(4), 0x44, "cmd & 7 == 5 does not latch E4/E5");
    assert_eq!(m.expr_at(5), 0x55, "E5 is untouched for cmd & 7 == 5");
    m.set_cmd(0x06);
    m.write_into(0x8001, 0x77, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(4), 0x77);
    m.set_cmd(0x07);
    m.write_into(0x8001, 0x88, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(5), 0x88);
    // Reset (default MMC3RegReset) leaves EXPREGS and the pointer alone.
    m.set_expr0(0x33);
    m.reset_into(&mut plan).unwrap();
    assert_eq!(m.expr0(), 0x33);
    assert_eq!(m.bs_pointer(), 0x47);
}

#[test]
fn external_p3d1_bmc810131c_and_bmw8544_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // ---- et-4320 (BMC810131C) -------------------------------------------
    let mut e = Mmc3::new(spec(BOARD_BMC810131C, 0)).unwrap();
    e.power_into(&mut plan).unwrap();
    assert_eq!(e.cells.len(), 11);
    assert_eq!(e.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(e.cells.len_at(9), Some(8192));
    assert_eq!(e.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(e.cells.len_at(10), Some(1));
    assert!(!e.chrr_ptr().is_null());
    assert_eq!(e.expr0(), 0);
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_BMC810131C_WRITE
            && op.a == 0x6000
            && op.b == 0x7FFF
    }));
    // The register accepts only when $A001 bits 7:6 == 10 and E0 & 7 == 0;
    // otherwise the write is CartBW (WRAM).
    e.write_into(0x6021, 0xAA, 0, &mut plan).unwrap();
    assert_eq!(e.expr0(), 0, "A001 gate closed");
    assert_eq!(e.wram.as_ref().unwrap()[0x21], 0xAA);
    e.set_a001(0x80);
    e.write_into(0x6021, 0x00, 0, &mut plan).unwrap();
    assert_eq!(e.expr0(), 0x21);
    e.write_into(0x6022, 0x55, 0, &mut plan).unwrap();
    assert_eq!(e.expr0(), 0x21, "E0 & 7 locks the register");
    assert_eq!(e.wram.as_ref().unwrap()[0x22], 0x55);
    e.reset_into(&mut plan).unwrap();
    assert_eq!(e.expr0(), 0, "Reset clears EXPREGS[0]");
    e.write_into(0x6030, 0x00, 0, &mut plan).unwrap();
    assert_eq!(e.expr0(), 0x30);
    // PRG wrap: bit 3 widens the V mask; bits 2:0 are the high base bits.
    e.set_expr0(0x20);
    plan.clear();
    e.pwrap(&mut plan, 0x8000, 0x35).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetPrg8 as u8, 0x05));
    e.set_expr0(0x28);
    plan.clear();
    e.pwrap(&mut plan, 0x8000, 0x15).unwrap();
    assert_eq!(plan.ops[0].b, 0x15);
    e.set_expr0(0x21);
    plan.clear();
    e.pwrap(&mut plan, 0x8000, 0x00).unwrap();
    assert_eq!(plan.ops[0].b, 0x10);
    // CHR wrap branches: bit 4 -> CHR-RAM chip 0x10; bit 5 + bit 3 -> V|(low<<7);
    // otherwise (V & 0x7F)|(low<<7).  TKSMIR records V bit 7.
    e.set_expr0(0x10);
    plan.clear();
    e.cwrap(&mut plan, 0x0400, 0x80).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].aux), (OpKind::SetChr1r as u8, 0x10));
    assert_eq!(e.tksmir_get(1), 1);
    e.set_expr0(0x2B);
    plan.clear();
    e.cwrap(&mut plan, 0x0400, 0x05).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr1 as u8, 0x185));
    e.set_expr0(0x08);
    plan.clear();
    e.cwrap(&mut plan, 0x0400, 0x85).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr1 as u8, 0x05));
    assert_eq!(e.tksmir_get(1), 1);
    // The PPU hook updates PPUCHRBus and mirrors when E0 bit 3 is set.
    e.set_expr0(0x08);
    plan.clear();
    e.event_into(EVENT_PPU_CHR_READ, 0x0400, 0, &mut plan).unwrap();
    assert_eq!(e.rt_ppubus(), 1);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a), (OpKind::SetMirror as u8, 3));
    plan.clear();
    e.event_into(EVENT_PPU_CHR_READ, 0x0C00, 0, &mut plan).unwrap();
    assert_eq!(e.rt_ppubus(), 3);
    assert_eq!(plan.len, 1);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a), (OpKind::SetMirror as u8, MI_0));
    // cwrap mirrors too when PPUCHRBus matches the window and bit 3 is set.
    e.set_rt_ppubus(2);
    e.set_expr0(0x08);
    plan.clear();
    e.cwrap(&mut plan, 0x0800, 0x80).unwrap();
    assert_eq!(plan.len, 2);
    assert_eq!((plan.ops[1].kind, plan.ops[1].a), (OpKind::SetMirror as u8, 3));

    // ---- BMW8544 ---------------------------------------------------------
    let mut b = Mmc3::new(spec(BOARD_BMW8544, 0)).unwrap();
    b.power_into(&mut plan).unwrap();
    assert_eq!(b.cells.len(), 10);
    assert_eq!(b.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(b.cells.len_at(9), Some(3));
    assert_eq!(b.cells.capacity_at(9), Some(8));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_BMW8544_WRITE
            && op.a == 0x6000
            && op.b == 0x6FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallRead as u8
            && op.aux == HANDLER_MMC3_BMW8544_READ
            && op.a == 0x6000
            && op.b == 0x6FFF
    }));
    // PRG wrap: $8000 uses EXPREGS[0] & 0x1F, every other window maps V.
    b.set_expr0(0xE7);
    plan.clear();
    b.pwrap(&mut plan, 0x8000, 0x45).unwrap();
    assert_eq!(plan.ops[0].b, 0x07);
    plan.clear();
    b.pwrap(&mut plan, 0xC000, 0x45).unwrap();
    assert_eq!(plan.ops[0].b, 0x45);
    // CHR wrap: the three fixed windows are mutated by EXPREGS[1]/[2];
    // other addresses emit nothing.
    b.set_expr_at(1, 0x55);
    b.set_expr_at(2, 0xC5);
    plan.clear();
    b.cwrap(&mut plan, 0x0000, 0x20).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr2 as u8, 0x45));
    plan.clear();
    b.cwrap(&mut plan, 0x0800, 0x20).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetChr2 as u8, 0x0800, 0x90));
    plan.clear();
    b.cwrap(&mut plan, 0x1000, 0x20).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr4 as u8, 0x05));
    plan.clear();
    b.cwrap(&mut plan, 0x0400, 0x20).unwrap();
    assert_eq!(plan.len, 0);
    // Protection write: even addresses latch E0 and run FixPRG.
    b.write_into(0x6000, 0xE0, 0, &mut plan).unwrap();
    assert_eq!(b.expr0(), 0xE0);
    b.write_into(0x6001, 0x11, 0, &mut plan).unwrap();
    assert_eq!(b.expr0(), 0xE0, "odd address ignored");
    // Read effects: E0 & 0xE0 == 0xC0 latches into E1; otherwise E2; both
    // re-run FixCHR(cmd & 0x7F).
    b.set_cmd(0);
    b.set_expr_at(1, 0);
    b.set_expr_at(2, 0);
    b.set_expr0(0xC0);
    b.read_into(0x6000, 0xAB, &mut plan).unwrap();
    assert_eq!((b.expr_at(1), b.expr_at(2)), (0xAB, 0));
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr2 as u8 && op.a == 0x0000 && op.b == 0xAB));
    b.set_expr0(0x00);
    b.read_into(0x6000, 0xCD, &mut plan).unwrap();
    assert_eq!((b.expr_at(1), b.expr_at(2)), (0xAB, 0xCD));
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr2 as u8 && op.a == 0x0800 && op.b == 0x81));
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr4 as u8 && op.a == 0x1000 && op.b == 0x0D));
    b.read_into(0x6001, 0x99, &mut plan).unwrap();
    assert_eq!((b.expr_at(1), b.expr_at(2)), (0xAB, 0xCD));
    assert_eq!(plan.len, 0, "odd read address has no side effect");
    // FixMMC3CHR receives cmd & 0x7F: bit 7 never moves cbase here, so the
    // A==0 window still takes V = dreg0 & ~1 = 0 (bank = E1, not 2 ^ E1).
    b.set_expr_at(1, 0x0F);
    b.set_expr_at(2, 0);
    b.set_expr0(0);
    b.set_cmd(0x80);
    plan.clear();
    b.read_into(0x6000, 0x41, &mut plan).unwrap();
    assert_eq!(b.expr_at(2), 0x41);
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr2 as u8 && op.a == 0x0000 && op.b == 0x0F));
    b.set_cmd(0);
    // Reset leaves the EXP registers alone (MMC3RegReset only).
    b.reset_into(&mut plan).unwrap();
    assert_eq!(b.expr0(), 0x00);
    assert_eq!(b.expr_at(1), 0x0F);
    assert_eq!(b.expr_at(2), 0x41);
}

#[test]
fn external_p3c2_t2271_and_fk23c_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // ---- t-227-1 ---------------------------------------------------------
    let mut t = Mmc3::new(spec(BOARD_T2271, 0)).unwrap();
    t.power_into(&mut plan).unwrap();
    assert_eq!(t.cells.len(), 10);
    assert_eq!(t.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(t.cells.len_at(9), Some(1));
    assert_eq!(t.cells.capacity_at(9), Some(8));
    assert_eq!(t.runtime_reset_flag(), 0x07, "t-227-1 initial reset flag");
    assert_eq!(t.expr0(), 0);
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_T2271_LO_WRITE
            && op.a == 0x6000
            && op.b == 0x7FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallRead as u8
            && op.aux == HANDLER_MMC3_T2271_READ
            && op.a == 0x8000
            && op.b == 0xFFFF
    }));
    // Reset clears EXPREGS[0], advances the runtime flag and wraps mod 16.
    t.set_expr0(0x55);
    t.reset_into(&mut plan).unwrap();
    assert_eq!(t.expr0(), 0);
    assert_eq!(t.runtime_reset_flag(), 0x08);
    for _ in 0..8 {
        t.reset_into(&mut plan).unwrap();
    }
    assert_eq!(t.runtime_reset_flag(), 0x00, "the flag wraps mod 16");
    // Low write: latches A & 0xFF unless bit 7 is set; both fixes run.
    t.set_expr0(0xFF);
    t.write_into(0x6040, 0, 0, &mut plan).unwrap();
    assert_eq!(t.expr0(), 0xFF, "bit 7 locks the latch");
    t.set_expr0(0);
    t.write_into(0x6040, 0, 0, &mut plan).unwrap();
    assert_eq!(t.expr0(), 0x40);
    // PRG wrap modes.
    t.set_expr0(0x00);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x1F).unwrap();
    assert_eq!(plan.len, 1);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg8 as u8, 0x8000, 0x0F));
    t.set_expr0(0x20);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x7F).unwrap();
    assert_eq!(plan.ops[0].b, 0x5F);
    t.set_expr0(0x30);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x7F).unwrap();
    assert_eq!(plan.ops[0].b, 0x7F);
    t.set_expr0(0x02);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x05).unwrap();
    assert_eq!(plan.len, 2);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg16 as u8, 0x8000, 2));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0xC000, 2));
    plan.clear();
    t.pwrap(&mut plan, 0xC000, 0x05).unwrap();
    assert_eq!(plan.len, 0, "mode 2 ignores the high windows");
    t.set_expr0(0x06);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x05).unwrap();
    assert_eq!(plan.ops[0].b, 3, "mode 2 folds EXPREGS[0] bit 2 into bit 1");
    t.set_expr0(0x01);
    plan.clear();
    t.pwrap(&mut plan, 0x8000, 0x05).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg32 as u8, 0x8000, 1));
    plan.clear();
    t.pwrap(&mut plan, 0xC000, 0x05).unwrap();
    assert_eq!(plan.len, 0, "mode 1 ignores the high windows");
    // CHR wrap modes.
    t.set_expr0(0x00);
    plan.clear();
    t.cwrap(&mut plan, 0x0400, 0x95).unwrap();
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x0400, 0x15));
    t.set_expr0(0x08);
    plan.clear();
    t.cwrap(&mut plan, 0x0400, 0x95).unwrap();
    assert_eq!(plan.ops[0].b, 0x95);
    t.set_expr0(0x20);
    plan.clear();
    t.cwrap(&mut plan, 0x0400, 0x83).unwrap();
    assert_eq!(plan.ops[0].b, 0x283);
    t.set_expr0(0x30);
    plan.clear();
    t.cwrap(&mut plan, 0x0400, 0x83).unwrap();
    assert_eq!(plan.ops[0].b, 0x383);

    // ---- FK23C / FK23CA --------------------------------------------------
    let mut f = Mmc3::new(spec(BOARD_FK23C, 0)).unwrap();
    f.power_into(&mut plan).unwrap();
    assert_eq!(f.cells.len(), 12);
    assert_eq!(f.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(f.cells.len_at(9), Some(8));
    assert_eq!(f.cells.tag_at(10), Some(&b"UCHR\0"[..]));
    assert_eq!(f.cells.tag_at(11), Some(&b"DPSW\0"[..]));
    assert!(f.chrr_ptr().is_null());
    assert_eq!((f.expr_at(0), f.expr_at(4), f.dpsw(), f.unromchr()), (0, 0xFF, 0, 0));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_FK23C_WRITE
            && op.a == 0x5000
            && op.b == 0x5FFF
    }));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_FK23C_HI_WRITE
            && op.a == 0x8000
            && op.b == 0xFFFF
    }));
    let mut fa = Mmc3::new(spec(BOARD_FK23CA, 0)).unwrap();
    fa.power_into(&mut plan).unwrap();
    assert_eq!(fa.cells.len(), 13);
    assert_eq!(fa.cells.tag_at(9), Some(&b"CRAM\0"[..]));
    assert_eq!(fa.cells.len_at(9), Some(8192));
    assert_eq!(fa.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(fa.cells.tag_at(11), Some(&b"UCHR\0"[..]));
    assert_eq!(fa.cells.tag_at(12), Some(&b"DPSW\0"[..]));
    assert!(!fa.chrr_ptr().is_null());
    // The low write is gated by address bit (dipswitch + 4).
    f.write_into(0x5011, 0x22, 0, &mut plan).unwrap();
    assert_eq!(f.expr_at(1), 0x22);
    f.write_into(0x5001, 0x77, 0, &mut plan).unwrap();
    assert_eq!(f.expr_at(1), 0x22, "the gate rejects the write");
    // Reset advances DPSW mod 8 and re-seeds the EXP registers, not UCHR.
    f.set_unromchr(2);
    f.reset_into(&mut plan).unwrap();
    assert_eq!(f.dpsw(), 1);
    assert_eq!((f.expr_at(0), f.expr_at(3), f.expr_at(4), f.expr_at(7)), (0, 0, 0xFF, 0xFF));
    assert_eq!(f.unromchr(), 2, "Reset leaves UCHR alone");
    f.set_dpsw(7);
    f.reset_into(&mut plan).unwrap();
    assert_eq!(f.dpsw(), 0);
    // PRG mask: default 0x3F, overridable by the database hook.
    f.set_dpsw(0);
    f.set_expr_at(0, 0);
    f.set_expr_at(3, 0);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0xFF).unwrap();
    assert_eq!(plan.ops[0].b, 0x3F);
    f.set_prg_mask(0x1F);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0xFF).unwrap();
    assert_eq!(plan.ops[0].b, 0x1F);
    // PRG wrap modes.
    f.set_expr_at(0, 4);
    f.set_expr_at(1, 0x0A);
    f.set_a001(3);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0).unwrap();
    assert_eq!(plan.len, 2);
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetPrg32 as u8, 5));
    assert_eq!((plan.ops[1].kind, plan.ops[1].aux, plan.ops[1].b), (OpKind::SetPrg8r as u8, 0x10, 3));
    f.set_expr_at(0, 3);
    f.set_expr_at(1, 0x08);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0).unwrap();
    assert_eq!(plan.len, 3);
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetPrg16 as u8, 8));
    assert_eq!((plan.ops[1].kind, plan.ops[1].a, plan.ops[1].b), (OpKind::SetPrg16 as u8, 0xC000, 8));
    f.set_expr_at(0, 1);
    f.set_expr_at(1, 0x02);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0xE0).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetPrg8 as u8, 4));
    f.set_expr_at(0, 0);
    f.set_expr_at(1, 0);
    f.set_expr_at(3, 2);
    f.set_expr_at(4, 0x21);
    f.set_expr_at(5, 0x22);
    plan.clear();
    f.pwrap(&mut plan, 0x8000, 0x07).unwrap();
    assert_eq!(plan.len, 4);
    assert_eq!((plan.ops[0].kind, plan.ops[0].a, plan.ops[0].b), (OpKind::SetPrg8 as u8, 0x8000, 7));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0xC000, 0x21));
    assert_eq!((plan.ops[2].a, plan.ops[2].b), (0xE000, 0x22));
    assert_eq!((plan.ops[3].kind, plan.ops[3].aux), (OpKind::SetPrg8r as u8, 0x10));
    // CHR wrap modes.
    f.set_expr_at(0, 0x40);
    f.set_expr_at(2, 0x10);
    f.set_unromchr(3);
    plan.clear();
    f.cwrap(&mut plan, 0, 0).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr8 as u8, 0x13));
    f.set_expr_at(0, 0x20);
    plan.clear();
    f.cwrap(&mut plan, 0x0400, 0x55).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].aux, plan.ops[0].b), (OpKind::SetChr1r as u8, 0x10, 0x55));
    f.set_expr_at(0, 0);
    f.set_expr_at(3, 0);
    plan.clear();
    f.cwrap(&mut plan, 0x0400, 0x15).unwrap();
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr1 as u8, 0x95));
    f.set_expr_at(3, 2);
    f.set_expr_at(6, 0xAA);
    f.set_expr_at(7, 0xBB);
    f.set_dreg(0, 1);
    f.set_dreg(1, 3);
    f.set_cmd(0);
    plan.clear();
    f.cwrap(&mut plan, 0x0400, 0x15).unwrap();
    assert_eq!(plan.len, 5);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x0400, 0x95));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x0000, 0x81));
    assert_eq!((plan.ops[2].a, plan.ops[2].b), (0x0400, 0xAA));
    assert_eq!((plan.ops[3].a, plan.ops[3].b), (0x0800, 0x83));
    assert_eq!((plan.ops[4].a, plan.ops[4].b), (0x0C00, 0xBB));
    // fix_chr pruning: E0 bit 6 -> one CHR8 + mwrap; E0 bit 5 -> 8 CHR1R;
    // E3 bit 2 -> the surviving four variable windows + four fixed windows.
    f.set_expr_at(0, 0x40);
    f.set_expr_at(2, 0x10);
    f.set_unromchr(2);
    plan.clear();
    f.fix_chr(&mut plan, 0).unwrap();
    assert_eq!(plan.len, 2);
    assert_eq!((plan.ops[0].kind, plan.ops[0].b), (OpKind::SetChr8 as u8, 0x12));
    assert_eq!((plan.ops[1].kind, plan.ops[1].a), (OpKind::SetMirror as u8, 1));
    f.set_expr_at(0, 0x20);
    plan.clear();
    f.fix_chr(&mut plan, 0).unwrap();
    assert_eq!(plan.len, 9);
    assert!(plan.ops[..8].iter().all(|op| op.kind == OpKind::SetChr1r as u8 && op.aux == 0x10));
    f.set_expr_at(0, 0);
    f.set_expr_at(2, 0x10);
    f.set_expr_at(3, 2);
    f.set_cmd(0);
    f.set_dreg(0, 0);
    f.set_dreg(1, 2);
    plan.clear();
    f.fix_chr(&mut plan, 0).unwrap();
    assert_eq!(plan.len, 9);
    // fixed == cbase: the i=4..7 variable windows survive.
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 0x84));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1400, 0x85));
    assert_eq!((plan.ops[2].a, plan.ops[2].b), (0x1800, 0x86));
    assert_eq!((plan.ops[3].a, plan.ops[3].b), (0x1C00, 0x87));
    assert_eq!((plan.ops[4].a, plan.ops[4].b), (0x0000, 0x80));
    assert_eq!((plan.ops[5].a, plan.ops[5].b), (0x0400, 0xAA));
    assert_eq!((plan.ops[6].a, plan.ops[6].b), (0x0800, 0x82));
    assert_eq!((plan.ops[7].a, plan.ops[7].b), (0x0C00, 0xBB));
    // bit 7 toggling mid-cmd_write: fixed sits in the other half, so the
    // i=0..3 variable windows survive and the fixed windows overwrite 4..7.
    plan.clear();
    f.fix_chr(&mut plan, 0x80).unwrap();
    assert_eq!(plan.len, 9);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x1000, 0x80));
    assert_eq!((plan.ops[1].a, plan.ops[1].b), (0x1400, 0x81));
    assert_eq!((plan.ops[2].a, plan.ops[2].b), (0x1800, 0x82));
    assert_eq!((plan.ops[3].a, plan.ops[3].b), (0x1C00, 0x83));
    assert_eq!((plan.ops[4].a, plan.ops[4].b), (0x0000, 0x80));
    // High write: the E0 bit 6/5 branch, the $8001 branch, the command write
    // (bit 6/7 toggles inside the 32-op budget) and the IRQ branch.
    f.set_expr_at(0, 0x40);
    f.set_expr_at(2, 0x10);
    f.set_expr_at(3, 0);
    f.set_unromchr(0);
    f.write_into(0x8000, 0x03, 0, &mut plan).unwrap();
    assert_eq!(f.unromchr(), 3);
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr8 as u8 && op.b == 0x13));
    f.set_expr_at(0, 0x50);
    f.write_into(0x8000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(f.unromchr(), 0);
    assert_eq!(plan.len, 0, "E0 bit 4 suppresses the CHR fix");
    f.set_expr_at(0, 0);
    f.set_expr_at(3, 2);
    f.set_cmd(0x49);
    f.write_into(0x8001, 0x09, 0, &mut plan).unwrap();
    assert_eq!(f.expr_at(5), 9, "E4|(cmd & 3) selects E5");
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetPrg8 as u8 && op.a == 0xE000 && op.b == 9));
    f.set_cmd(0);
    f.set_expr_at(3, 0);
    plan.clear();
    f.write_into(0xC000, 0x06, 0, &mut plan).unwrap();
    assert_eq!(f.irql(), 0x06);
    f.write_into(0xC001, 0x00, 0, &mut plan).unwrap();
    assert_eq!(f.irqr(), 1);
    f.write_into(0x8000, 0x46, 0, &mut plan).unwrap();
    assert_eq!(f.cmd(), 0x46);
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetPrg8r as u8 && op.aux == 0x10 && op.a == 0x6000));
    // Toggling both command bits in one write stays within the 32-op plan.
    f.set_expr_at(3, 2);
    f.write_into(0x8000, 0xC0, 0, &mut plan).unwrap();
    assert_eq!(f.cmd(), 0xC0);
    assert!(plan.ops[..plan.len as usize]
        .iter()
        .any(|op| op.kind == OpKind::SetChr1 as u8 && op.a == 0x1000 && op.b == 0x80));
    // FK23CA's low write clears E0 bits 0..2 when E3 bit 1 is set.
    let mut fc = Mmc3::new(spec(BOARD_FK23C, 0)).unwrap();
    fc.power_into(&mut plan).unwrap();
    fc.write_into(0x5010, 0x45, 0, &mut plan).unwrap();
    fc.write_into(0x5013, 0x02, 0, &mut plan).unwrap();
    assert_eq!(fc.expr0(), 0x45, "FK23C leaves E0 alone");
    let mut fa2 = Mmc3::new(spec(BOARD_FK23CA, 0)).unwrap();
    fa2.power_into(&mut plan).unwrap();
    fa2.write_into(0x5010, 0x45, 0, &mut plan).unwrap();
    fa2.write_into(0x5013, 0x02, 0, &mut plan).unwrap();
    assert_eq!(fa2.expr0(), 0x40, "FK23CA clears E0 & 7");
    // The UNIF CHR-RAM swap on $8000 0x46 / 0x47.
    let mut fu = Mmc3::new(Mmc3Spec { unif_chrram: 1, ..spec(BOARD_FK23C, 0) }).unwrap();
    fu.power_into(&mut plan).unwrap();
    fu.set_expr_at(0, 0);
    fu.set_cmd(0);
    fu.write_into(0x8000, 0x46, 0, &mut plan).unwrap();
    assert_eq!(fu.cmd(), 0x47);
    fu.write_into(0x8000, 0x47, 0, &mut plan).unwrap();
    assert_eq!(fu.cmd(), 0x46);
}

#[test]
fn external_p3b2_boards_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 411120-c: EXPR 1; a write to $6000-$7FFF latches the address byte and
    // re-runs both fixes; the reset toggles the run-time flag.
    let mut m41 = Mmc3::new(spec(BOARD_411120C, 0)).unwrap();
    m41.power_into(&mut plan).unwrap();
    assert_eq!(m41.cells.len(), 10);
    assert_eq!(m41.cells.len_at(9), Some(1));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_411120C_WRITE
            && op.a == 0x6000
            && op.b == 0x7FFF
    }));
    m41.write_into(0x6021, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m41.expr0(), 0x21);
    m41.reset_into(&mut plan).unwrap();
    assert_eq!(m41.expr0(), 0);

    // 10-24-C-A1: CHRR 8192 then EXPR 1; only the writable-RAM state takes
    // the multicart register.
    let mut m10 = Mmc3::new(spec(BOARD_1024CA1, 0)).unwrap();
    m10.power_into(&mut plan).unwrap();
    assert_eq!(m10.cells.len(), 11);
    assert_eq!(m10.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(m10.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(m10.cells.len_at(9), Some(8192));
    assert_eq!(m10.cells.len_at(10), Some(1));
    m10.set_a001(0x00);
    m10.write_into(0x6015, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m10.expr0(), 0, "the register needs $A001 bits 7:6 = 10");
    m10.set_a001(0x80);
    m10.write_into(0x6015, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m10.expr0(), 0x15);

    // super24: CHRR 8192 then the BIG2 chunk (3 bytes); the power seeds it.
    let mut ms = Mmc3::new(spec(BOARD_SUPER24, 0)).unwrap();
    ms.power_into(&mut plan).unwrap();
    assert_eq!(ms.cells.len(), 11);
    assert_eq!(ms.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(ms.cells.tag_at(10), Some(&b"BIG2\0"[..]));
    assert_eq!(ms.cells.len_at(10), Some(3));
    assert_eq!((ms.big2(0), ms.big2(1), ms.big2(2)), (0x24, 159, 0));
    ms.write_into(0x5FF0, 0x21, 0, &mut plan).unwrap();
    assert_eq!(ms.big2(0), 0x21);

    // 8237: EXPR 3 then CMDI 1; the power seeds 0 / 3 / 0.
    let mut m82 = Mmc3::new(spec(BOARD_8237, 0)).unwrap();
    m82.power_into(&mut plan).unwrap();
    assert_eq!(m82.cells.len(), 11);
    assert_eq!(m82.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m82.cells.tag_at(10), Some(&b"CMDI\0"[..]));
    assert_eq!((m82.expr_at(0), m82.expr_at(1), m82.expr_at(2)), (0, 3, 0));
    m82.write_into(0x5001, 0x05, 0, &mut plan).unwrap();
    assert_eq!(m82.expr_at(1), 5);
}
#[test]
fn external_p3b_boards_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 121: EXPR 8; the power seeds EXPREGS[3] = 0x80 and clears [5].
    let mut m121 = Mmc3::new(spec(121, 0)).unwrap();
    m121.power_into(&mut plan).unwrap();
    assert_eq!(m121.cells.len(), 10);
    assert_eq!(m121.cells.len_at(9), Some(8));
    assert_eq!((m121.expr_at(3), m121.expr_at(5)), (0x80, 0));
    // The low write latches the protection table indexed by V & 3.
    m121.write_into(0x5000, 0x01, 0, &mut plan).unwrap();
    assert_eq!(m121.expr_at(4), 0x83);
    m121.write_into(0x5000, 0x02, 0, &mut plan).unwrap();
    assert_eq!(m121.expr_at(4), 0x42);
    // $8003 latches EXPREGS[5] and Sync()s.
    m121.set_cmd(0x00);
    m121.write_into(0x8003, 0x28, 0, &mut plan).unwrap();
    assert_eq!(m121.expr_at(5), 0x28);
    assert_eq!(m121.expr_at(7), 0);
    assert_eq!(m121.expr_at(1), m121.expr_at(6));

    // 187: EXPR 3; $8000 enables $8001, $8001 is ignored before that.
    let mut m187 = Mmc3::new(spec(187, 0)).unwrap();
    m187.power_into(&mut plan).unwrap();
    assert_eq!(m187.cells.len(), 10);
    assert_eq!(m187.cells.len_at(9), Some(3));
    m187.set_cmd(0x00);
    m187.write_into(0x8001, 0x07, 0, &mut plan).unwrap();
    assert_eq!(m187.dreg(0), 0, "$8001 is gated by EXPREGS[1]");
    m187.write_into(0x8000, 0x00, 0, &mut plan).unwrap();
    assert_eq!(m187.expr_at(1), 1);
    assert_eq!(m187.cmd(), 0x00);
    m187.write_into(0x8001, 0x07, 0, &mut plan).unwrap();
    assert_eq!(m187.dreg(0), 0x07);

    // 199: CHRR 8192 then EXPR 4; the power seeds 0xFE / 0xFF / 1 / 3.
    let mut m199 = Mmc3::new(spec(199, 0)).unwrap();
    m199.power_into(&mut plan).unwrap();
    assert_eq!(m199.cells.len(), 11);
    assert_eq!(m199.cells.tag_at(9), Some(&b"CHRR\0"[..]));
    assert_eq!(m199.cells.tag_at(10), Some(&b"EXPR\0"[..]));
    assert_eq!(m199.cells.len_at(9), Some(8192));
    assert_eq!(m199.cells.len_at(10), Some(4));
    assert_eq!(
        (m199.expr_at(0), m199.expr_at(1), m199.expr_at(2), m199.expr_at(3)),
        (0xFE, 0xFF, 1, 3)
    );
    // cmd & 8 on $8001 writes the DBZ-expanded register instead of DRegBuf.
    m199.set_cmd(0x08);
    m199.write_into(0x8001, 0x5A, 0, &mut plan).unwrap();
    assert_eq!(m199.expr_at(0), 0x5A, "cmd & 3 selects the expanded register");
}
#[test]
fn external_group3_boards_state_and_windows() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    // 8-IN-1: one EXPR byte, a write window over $8000-$FFFF.
    let mut m8 = Mmc3::new(spec(BOARD_8IN1, 0)).unwrap();
    m8.power_into(&mut plan).unwrap();
    assert_eq!(m8.cells.len(), 10);
    assert_eq!(m8.cells.len_at(9), Some(1));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_8IN1_WRITE
            && op.a == 0x8000
            && op.b == 0xFFFF
    }));
    // A write with bit 12 set latches the register.
    m8.write_into(0x9000, 0x14, 0, &mut plan).unwrap();
    assert_eq!(m8.expr0(), 0x14);
    // Without bit 12 the kernel's command handler sees the write.
    m8.set_cmd(0x00);
    m8.write_into(0x8001, 0x07, 0, &mut plan).unwrap();
    assert_eq!(m8.dreg(0), 0x07, "cmd & 7 selects the data register");

    // 830118C: one EXPR byte, a low write window in $6800-$68FF.
    let mut m83 = Mmc3::new(spec(BOARD_830118C, 0)).unwrap();
    m83.power_into(&mut plan).unwrap();
    assert_eq!(m83.cells.len(), 10);
    assert_eq!(m83.cells.len_at(9), Some(1));
    assert!(plan.ops[..plan.len as usize].iter().any(|op| {
        op.kind == OpKind::InstallWrite as u8
            && op.aux == HANDLER_MMC3_830118C_WRITE
            && op.a == 0x6800
            && op.b == 0x68FF
    }));
    // The window latches the register; the Reset clears it again.
    m83.write_into(0x6800, 0x0C, 0, &mut plan).unwrap();
    assert_eq!(m83.expr0(), 0x0C);
    m83.reset_into(&mut plan).unwrap();
    assert_eq!(m83.expr0(), 0);
}
// ---------------------------------------------------------------------------
// External plan P2b: h2288 / SA-9602B / SHERO / SL-1632.
// ---------------------------------------------------------------------------

#[test]
fn external_h2288_windows_and_permuted_command_write() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(123, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(2));
    // The power clears EXPREGS[0..1].
    assert_eq!((m.expr0(), m.expr_at(1)), (0, 0));
    for (aux, lo, hi) in [
        (HANDLER_MMC3_H2288_LO_WRITE, 0x5000u32, 0x5FFFu32),
        (HANDLER_MMC3_H2288_HI_WRITE, 0x8000, 0x9FFF),
    ] {
        assert!(plan.ops[..plan.len as usize].iter().any(|op| {
            op.kind == OpKind::InstallWrite as u8 && op.aux == aux && op.a == lo && op.b == hi
        }));
    }

    // The low window only acts on $5800-$5FFF.
    m.write_into(0x5000, 0x21, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0, "the low window ignores $5000-$57FF");
    m.write_into(0x5800, 0x21, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x21);
    m.write_into(0x5801, 0x37, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0x37);

    // The high window permutes the command value through the M114 table.
    m.set_cmd(0x00);
    m.write_into(0x8000, 0x03, 0, &mut plan).unwrap();
    assert_eq!(m.cmd(), M114_PERM[3], "the command value is permuted");
}

#[test]
fn external_sa9602b_latch_and_process_cell() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(BOARD_SA9602B, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    assert_eq!(m.cells.len(), 10);
    assert_eq!(m.cells.len_at(9), Some(2));
    // SA-9602B sets the battery bit in the process cell itself.
    assert_eq!(unsafe { *mmc3opts_ptr() } & 2, 2);

    // $8001 latches the chip select (EXPREGS[0] & 7 must be below 6).
    m.write_into(0x8000, 0x05, 0, &mut plan).unwrap();
    assert_eq!(m.expr0(), 0x05);
    m.write_into(0x8001, 0xC0, 0, &mut plan).unwrap();
    assert_eq!(m.expr_at(1), 0x03, "V >> 6");
}

#[test]
fn external_shero_chr_ram_and_dipsw_toggle() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(BOARD_SHEROES, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    // EXPR + DIPSW + CHRR, in that order.
    assert_eq!(m.cells.len(), 12);
    assert_eq!(m.cells.tag_at(9), Some(&b"EXPR\0"[..]));
    assert_eq!(m.cells.tag_at(10), Some(&b"DIPSW\0"[..]));
    assert_eq!(m.cells.tag_at(11), Some(&b"CHRR\0"[..]));
    assert_eq!(m.cells.len_at(9), Some(4));
    assert_eq!(m.cells.len_at(10), Some(1));
    assert_eq!(m.cells.len_at(11), Some(8192));

    // The power clears the DIPSW byte; the Reset toggles it.
    assert_eq!(m.dipsw(), 0);
    m.reset_into(&mut plan).unwrap();
    assert_eq!(m.dipsw(), 0xFF);
    m.reset_into(&mut plan).unwrap();
    assert_eq!(m.dipsw(), 0x00);
}

#[test]
fn external_sl1632_named_state_and_sync() {
    let _l = lock();
    let _g = ProcGuard::new();
    let mut plan = Plan::new();

    let mut m = Mmc3::new(spec(14, 0)).unwrap();
    m.power_into(&mut plan).unwrap();
    // The six named chunks, in the legacy SFORMAT order.
    assert_eq!(m.cells.len(), 15);
    assert_eq!(m.cells.tag_at(9), Some(&b"CHRC\0"[..]));
    assert_eq!(m.cells.tag_at(10), Some(&b"PRG0\0"[..]));
    assert_eq!(m.cells.tag_at(11), Some(&b"PRG1\0"[..]));
    assert_eq!(m.cells.tag_at(12), Some(&b"BRK\0"[..]));
    assert_eq!(m.cells.tag_at(13), Some(&b"MIRR\0"[..]));
    assert_eq!(m.cells.tag_at(14), Some(&b"SWAP\0"[..]));
    assert_eq!(m.cells.len_at(9), Some(8));

    // $8000 / $A000 / $9000 latch PRG0 / PRG1 / MIRR, then Sync() maps them.
    m.write_into(0x8000, 0x11, 0, &mut plan).unwrap();
    m.write_into(0xA000, 0x22, 0, &mut plan).unwrap();
    m.write_into(0x9000, 0x01, 0, &mut plan).unwrap();
    assert_eq!((m.sl_prg0(), m.sl_prg1(), m.sl_mirr()), (0x11, 0x22, 1));
    // Sync(): four PRG windows, eight CHR windows and the mirror.
    assert_eq!(plan.len as usize, 13);
    assert_eq!(plan.ops[0].kind, OpKind::SetPrg8 as u8);
    assert_eq!((plan.ops[0].a, plan.ops[0].b), (0x8000, 0x11));
    assert_eq!(plan.ops[12].kind, OpKind::SetMirror as u8);
    assert_eq!(plan.ops[12].a, 0, "mirr ^ 1");
}
