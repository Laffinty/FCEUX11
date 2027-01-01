//! FCEUX11 mapper core — the Rust side of the mapper normalisation.
//!
//! **P1 scope**: mapper 0 (NROM) and the datalatch family (mappers 2/3/7/13)
//! as pure state machines, plus the plan encoding and one C ABI. Nothing here
//! touches the emulator: the crate has no dependencies, so
//! `cargo test -p fceux11-mapper` runs without an engine and without a ROM.
//!
//! Architecture in one line: **Rust decides, C++ executes.** A mapper returns
//! a [`plan::Plan`] of effects; a C++ executor (`src/mapper_rust_exec.cpp`) is
//! the only thing that writes to the bus. See
//! `docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md`.
//!
//! Module map:
//!
//! * [`plan`] — the op table and the fixed-capacity plan value.
//! * [`state`] — mapper 0's 16-byte mapper-state body, byte-for-byte with C++.
//! * [`core`] — the one spec the C ABI speaks, the one error type, and the
//!   projections onto each family's own input.
//! * [`dipswitch`] — the shared one-byte dipswitch cell (addrlatch boards
//!   60 and UNIF 43272), the Rust half of the DIPSW savestate contract.
//! * [`boards`] — the state machines themselves.
//!   * [`boards::nrom`] — mapper 0 (spec, WRAM ownership, power plan).
//!   * [`boards::latch`] — the datalatch family: one shared core plus four
//!     independent board modules.
//! * [`ffi`] — the single `extern "C"` surface and its ownership rules.

pub mod boards;
pub mod core;
pub mod dipswitch;
pub mod dispatch;
pub mod events;
pub mod ffi;
pub mod plan;
pub mod state;
pub mod state_cells;

/// ABI revision of the mapper C surface.
///
/// Bumped whenever a `#[no_mangle]` signature or a `#[repr(C)]` layout in this
/// crate changes. P1 unified the two per-family surfaces into one
/// board-parameterised set (`fceux11_mapper_*`), which changed both the spec
/// and the init struct, hence 3. The addrlatch P1-a added `latche_len` and
/// `dipswitch_ptr` to `MapperInit`, hence 4. The intended consumer is the
/// C++ loader, which should refuse a mismatch instead of calling into a stale
/// layout. Rev 5 (MMC3 framework expansion P1): `MAX_PLAN_OPS` 16 -> 32,
/// op kinds 16..=21, handler id 22 (`ANull`), `MapperSpec` / `MapperInit`
/// additive fields (cells table), the event entry point and the process-cell
/// accessor. The switch to trait-object dispatch is internal and does not
/// change any signature by itself.
///
/// Rev 6 (full mapper migration, P1-0 "ABI freeze"): **seven new entry
/// points and two new event kinds, no layout change.**  The new entry points
/// are the CPU tick (`fceux11_mapper_tick`) and the six expansion-audio
/// entries (`fill` / `neo_fill` / `hi_fill` / `hi_sync` / `region_changed` /
/// `kill`); the new event kinds are the full-address PPU event and the
/// second scanline hook slot.  The P0 capacity demand table decided that
/// `aux` stays `u8` (handler id demand peaks at 11 of the remaining 154),
/// `MAX_CELLS` stays 24 (demand peaks at 23) and `MAX_PLAN_OPS` stays 32
/// (power-path demand peaks at 6) — so rev 6 is **additive only** and the
/// existing four families' layouts are untouched.
/// The rev-6 entry points are *declared and frozen* here: their behaviour
/// is wired in P1-1 (tick) and P1-2 (audio).  Until then they report
/// [`crate::ffi::ABI_REV6_NOT_WIRED`] instead of silently doing nothing.
///
/// Rev 7 (full mapper migration, P2-2 vrc6 pilot): **additive — one new
/// read-only clock entry, no layout change.**  The new entry is
/// `fceux11_mapper_audio_set_clock(ctx, soundtsinc, nesincsize)`, which the
/// C++ audio adapter calls before every `fill` / `hi_fill` so an audio board
/// can see the engine's two time bases (`soundtsinc`: the 16.16 LQ sample-end
/// divisor `(SOUNDTS << 16) / soundtsinc`; `nesincsize`: the LQ pulse / saw
/// phase-accumulator step `vcount -= nesincsize`).  The board only stores the
/// two numbers in its own clock fields — no buffer, no callback, no plan.
/// Every frozen rev-6 signature, the two rev-6 event kinds, the seven rev-6
/// symbols and every `#[repr(C)]` layout are byte-for-byte unchanged (P2-0
/// D1 ruling: the clock entry is what makes the C2 audio synthesis class
/// expressible entirely in Rust).
pub const ABI_REVISION: u32 = 7;

/// Return [`ABI_REVISION`] as a plain value.
pub const fn abi_revision() -> u32 {
    ABI_REVISION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_revision_is_stable() {
        assert_eq!(ABI_REVISION, 7);
        assert_eq!(abi_revision(), ABI_REVISION);
    }

    #[test]
    fn the_crate_has_no_dependencies() {
        // P1's exit criterion includes "pure": a dependency creeping in here
        // would make the mapper core compile-time coupled to the engine, and
        // would put a path crate back on the LTO path R14 is sensitive to.
        let manifest = include_str!("../Cargo.toml");
        let deps = manifest
            .split("[dependencies]")
            .nth(1)
            .expect("a [dependencies] section must exist");
        let non_comment = deps
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .count();
        assert_eq!(non_comment, 0, "fceux11-mapper must stay dependency-free");
    }

    // -- source-tree guards (P1 §六 G1 / G2) ---------------------------------
    //
    // These read the C++ tree rather than this crate, because the properties
    // they pin are about the C++ side: one executor, two ABI call sites. They
    // live here so CI's existing cargo step runs them — a guard nobody runs is
    // not a guard.

    /// The repository root, from this crate's manifest directory
    /// (`<repo>/src/rust/crates/fceux11-mapper`).
    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../..")
            .to_path_buf()
    }

    /// Every `.cpp` under `<repo>/src`, as repo-relative forward-slash paths.
    fn cpp_sources() -> Vec<String> {
        let root = repo_root();
        let mut out = Vec::new();
        let mut stack = vec![root.join("src")];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    // Build outputs, not sources of ours.
                    if entry.file_name().to_string_lossy() == "target" {
                        continue;
                    }
                    stack.push(path);
                } else if path.extension().and_then(|e| e.to_str()) == Some("cpp") {
                    let rel = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push(rel);
                }
            }
        }
        out.sort();
        assert!(
            !out.is_empty(),
            "no .cpp found under {} — the scan is broken, and a guard that \
             checks nothing would pass",
            root.join("src").display()
        );
        out
    }

    fn cpp_files_containing(needle: &str) -> Vec<String> {
        let root = repo_root();
        cpp_sources()
            .into_iter()
            .filter(|rel| {
                std::fs::read_to_string(root.join(rel))
                    .map(|text| text.contains(needle))
                    .unwrap_or(false)
            })
            .collect()
    }

    /// G1: the plan executor exists in exactly one translation unit.
    ///
    /// The judgement is "defines", not "mentions": the two bridge files CALL
    /// `apply_plan`, which a plain grep for the name also hits.
    #[test]
    fn only_one_cpp_file_defines_the_plan_executor() {
        let hits = cpp_files_containing("void apply_plan(");
        assert_eq!(
            hits,
            vec!["src/mapper_rust_exec.cpp".to_string()],
            "the plan executor must be defined in exactly one .cpp"
        );
    }

    /// G2: the mapper C ABI is called from exactly the bridge files.
    ///
    /// The addrlatch bridge (P2) joined mapper 0's and the datalatch family's;
    /// MMC3 framework expansion P1-e added the shared bridge template
    /// `mapper_rust_bridge.cpp`, which is the fourth call site.
    #[test]
    fn only_the_bridge_files_call_the_mapper_c_abi() {
        let hits = cpp_files_containing("fceux11_mapper_");
        assert_eq!(
            hits,
            vec![
                "src/mapper0_rust.cpp".to_string(),
                "src/mapper_90_rust.cpp".to_string(),
                "src/mapper_addrlatch_rust.cpp".to_string(),
                "src/mapper_f01_rust.cpp".to_string(),
                "src/mapper_f05_rust.cpp".to_string(),
                "src/mapper_f15_rust.cpp".to_string(),
                "src/mapper_f40_rust.cpp".to_string(),
                "src/mapper_f41_rust.cpp".to_string(),
                "src/mapper_f47_rust.cpp".to_string(),
                "src/mapper_f48_rust.cpp".to_string(),
                "src/mapper_latch_rust.cpp".to_string(),
                "src/mapper_mmc3_rust.cpp".to_string(),
                "src/mapper_p3a_rust.cpp".to_string(),
                "src/mapper_p3b_rust.cpp".to_string(),
                "src/mapper_p3c_rust.cpp".to_string(),
                "src/mapper_p3d_rust.cpp".to_string(),
                "src/mapper_p3e_rust.cpp".to_string(),
                "src/mapper_p3f_rust.cpp".to_string(),
                "src/mapper_p3g_rust.cpp".to_string(),
                "src/mapper_p3h_rust.cpp".to_string(),
                "src/mapper_rust_bridge.cpp".to_string(),
                "src/mapper_vrc6_rust.cpp".to_string(),
            ],
            "the mapper C ABI must be called from exactly the bridge files"
        );
    }

    /// Every `.rs` under this crate's `src`, repo-relative.
    fn crate_rs_sources() -> Vec<String> {
        let root = repo_root();
        let crate_src = root.join("src/rust/crates/fceux11-mapper/src");
        let mut out = Vec::new();
        let mut stack = vec![crate_src];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                    out.push(
                        path.strip_prefix(&root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        out.sort();
        out
    }

    /// P1-d single-direction lock: the event channel is C++ -> Rust only.
    ///
    /// * no Rust mapper file other than the C ABI module exports a symbol
    ///   (all `#[unsafe(no_mangle)]` live in `ffi.rs`);
    /// * no module carries a function-pointer / callback field.
    #[test]
    fn the_event_channel_is_one_way_on_the_rust_side() {
        let root = repo_root();
        for rel in crate_rs_sources() {
            let text = std::fs::read_to_string(root.join(&rel)).unwrap();
            // Ignore comments so a doc comment naming the attribute does not
            // trip this guard.
            let code: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            if !rel.ends_with("/ffi.rs") {
                let export = concat!("#[unsafe(", "no_mangle)]");
                assert!(
                    !code.contains(export),
                    "{rel} exports a symbol; the mapper ABI must stay in ffi.rs"
                );
            }
            // Rust-internal `fn` pointers (the board profile tables) are
            // fine; what must never appear outside the ABI module is a
            // C-ABI function pointer a C++ side could register as a callback.
            let c_callback = concat!("extern \"C\" ", "fn");
            let c_ptr_callback = concat!("*const ", "extern \"C\"");
            if !rel.ends_with("/ffi.rs") {
                assert!(
                    !code.contains(c_callback),
                    "{rel} contains a C-ABI function type — the event channel must be one-way (C++ -> Rust)"
                );
                assert!(
                    !code.contains(c_ptr_callback),
                    "{rel} contains a C-ABI function pointer — the event channel must be one-way (C++ -> Rust)"
                );
            }
        }
    }

    /// P1-e: the duplicate addrlatch read-handler switch is gone.
    ///
    /// `addr_latch_read_handler` is kept (two tests query handler identity),
    /// but it must read the SAME `kReads` table the executor gets — no second
    /// `switch (id)` to drift out of sync.
    #[test]
    fn the_addrlatch_duplicate_read_switch_is_gone() {
        let root = repo_root();
        let text = std::fs::read_to_string(root.join("src/mapper_addrlatch_rust.cpp")).unwrap();
        assert!(
            !text.contains("switch (id)"),
            "mapper_addrlatch_rust.cpp still carries a duplicate handler switch"
        );
        assert_eq!(
            text.matches("ReadHandlerEntry kReads[]").count(),
            1,
            "there must be exactly one kReads table"
        );
        assert!(
            text.contains("for (const auto& entry : kReads)"),
            "addr_latch_read_handler must scan the shared kReads table"
        );
    }

    fn read_code_lines(rel: &str) -> String {
        let root = repo_root();
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        text.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// MMC3 P2/P3/P4: every migrated board's legacy definitions are gone from
    /// boards/mmc3.cpp (all 41 Init trampolines, wraps and power/reset bodies
    /// moved to mapper_mmc3_rust.cpp / Rust); mmc3.cpp keeps only the legacy
    /// kernel and the two external registrations (116 / 199).
    #[test]
    fn p2_migrated_mmc3_legacy_pieces_are_gone() {
        let legacy = read_code_lines("src/boards/mmc3.cpp");
        for name in [
            "Mapper4_Init",
            "Mapper12_Init",
            "Mapper37_Init",
            "Mapper44_Init",
            "Mapper45_Init",
            "Mapper47_Init",
            "Mapper49_Init",
            "Mapper52_Init",
            "Mapper74_Init",
            "Mapper76_Init",
            "Mapper114_Init",
            "Mapper115_Init",
            "Mapper119_Init",
            "Mapper134_Init",
            "Mapper165_Init",
            "Mapper191_Init",
            "Mapper192_Init",
            "Mapper194_Init",
            "Mapper195_Init",
            "Mapper196_Init",
            "Mapper197_Init",
            "Mapper198_Init",
            "Mapper205_Init",
            "Mapper245_Init",
            "Mapper249_Init",
            "Mapper250_Init",
            "Mapper254_Init",
            "Mapper406_Init",
            "GN45_Init",
            "UNLMaliSB_Init",
            "TBROM_Init",
            "TEROM_Init",
            "TFROM_Init",
            "TGROM_Init",
            "TKROM_Init",
            "TKSROM_Init",
            "TLROM_Init",
            "TLSROM_Init",
            "TQROM_Init",
            "HKROM_Init",
        ] {
            let needle = format!("void {name}(CartInfo");
            assert!(
                !legacy.contains(&needle),
                "src/boards/mmc3.cpp still defines migrated Init: {name}"
            );
        }
        for needle in [
            "static void M4Power(",
            "static void M165Power(",
            "static void M134Power(",
            "void Mmc3Cart::",
            "Mapper165Cart::on_power",
            "static void M12CW(",
            "static void M45CW(",
            "static void TKSPPU(",
            "static void M198PW(",
        ] {
            assert!(
                !legacy.contains(needle),
                "src/boards/mmc3.cpp still defines migrated legacy piece: {needle}"
            );
        }
        let bridge = read_code_lines("src/mapper_mmc3_rust.cpp");
        for needle in [
            "void Mapper4_Init(CartInfo* info)",
            "void Mapper12_Init(CartInfo* info)",
            "void Mapper165_Init(CartInfo* info)",
            "void Mapper134_Init(CartInfo* info)",
            "void TKSROM_Init(CartInfo* info)",
            "void HKROM_Init(CartInfo* info)",
            "MMC3_RUST_ENTRY(kMapper4RustRegister",
            "MMC3_RUST_ENTRY(kMapper134RustRegister",
            "MMC3_RUST_ENTRY(kMapper361RustRegister",
            "MMC3_RUST_ENTRY(kMapper176RustRegister",
            "MMC3_UNIF_ENTRY(kUnifMaliSbRegister",
            "MMC3_UNIF_ENTRY(kUnifHkromRegister",
            "find_cell(init, \"WRAM\"",
            "SetupCartPRGMapping(0x10, second_wram",
        ] {
            assert!(
                bridge.contains(needle),
                "src/mapper_mmc3_rust.cpp is missing: {needle}"
            );
        }
        let cart_h = read_code_lines("src/boards/mmc3_cart.h");
        assert!(!cart_h.contains("class Mmc3Cart"), "Mmc3Cart class must be gone");
        let variants = read_code_lines("src/boards/mmc3_variants_carts.h");
        for cls in [
            "Mapper12Cart",
            "Mapper37Cart",
            "Mapper44Cart",
            "Mapper45Cart",
            "Mapper47Cart",
            "Mapper49Cart",
            "Mapper52Cart",
            "Mapper74Cart",
            "Mapper115Cart",
            "Mapper118Cart",
            "Mapper119Cart",
            "Mapper192Cart",
            "Mapper194Cart",
            "Mapper195Cart",
            "Mapper198Cart",
            "Mapper205Cart",
            "Mapper245Cart",
            "Mapper249Cart",
            "Mapper250Cart",
            "Mapper254Cart",
            "Mapper406Cart",
            "Mapper76Cart",
            "Mapper191Cart",
            "Mapper165Cart",
        ] {
            assert!(
                !variants.contains(cls),
                "mmc3_variants_carts.h still carries migrated Cart class: {cls}"
            );
        }
        assert!(variants.contains("Mapper116Cart"));
        assert!(!variants.contains("Mapper199Cart"), "199 is Rust-backed");
    }

    /// MMC3 P3/P4: all 41 Init boards are single-topology Rust boards; the
    /// legacy kernel survives only for the external .cpp files that have
    /// not been migrated yet (G7: 28 before the external plan's P1, 25
    /// after P1, 21 after P2's first batch).
    #[test]
    fn p3_mmc3_is_rust_backed_and_the_kernel_serves_the_unmigrated_external_files() {
        // External plan P4: the legacy kernel is deleted; the retired
        // translation unit and headers carry no kernel symbols.
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/mmc3.cpp"));
        for needle in [
            "void GenMMC3_Init(",
            "void GenMMC3Power(",
            "void GenMMC3Restore(",
            "void GenMMC3Close(",
            "void MMC3RegReset(",
            "void FixMMC3PRG(",
            "void FixMMC3CHR(",
            "DECLFW(MMC3_CMDWrite)",
            "DECLFW(MMC3_IRQWrite)",
            "DECLFW(KT008HackWrite)",
            "ClockMMC3Counter",
            "MMC3_hb",
            "uint8 m114_perm[8]",
            "pwrap",
            "cwrap",
            "mwrap",
            "mmc3opts",
            "isRevB",
            "kMapper116Register",
            "kMapper199Register",
        ] {
            assert!(!legacy.contains(needle), "legacy kernel symbol survived: {needle}");
        }
        for rel in ["src/boards/mmc3.h", "src/boards/mapinc_mmc3.h"] {
            let text = strip_cpp_comments(&read_code_lines(rel));
            for needle in [
                "GenMMC3Power",
                "MMC3RegReset",
                "FixMMC3PRG",
                "FixMMC3CHR",
                "MMC3_CMDWrite",
                "MMC3_IRQWrite",
                "pwrap",
                "cwrap",
                "mwrap",
                "MMC3_cmd",
            ] {
                assert!(!text.contains(needle), "{rel} still exports: {needle}");
            }
        }
        assert!(
            !legacy.contains("GenMMC3_Init(info"),
            "no migrated Init may call the legacy kernel (G7 ①)"
        );
        assert!(!legacy.contains("kMapper12Register"));
        assert!(!legacy.contains("kMapper116Register"));
        let bridge = read_code_lines("src/mapper_mmc3_rust.cpp");
        let trampolines = bridge.matches("fceu11::Mmc3RustInit(info, ").count();
        assert_eq!(trampolines, 41, "41 MMC3 Init trampolines in the bridge");
        for needle in ["setprg", "setchr", "setmirror"] {
            assert!(
                !bridge.contains(needle),
                "the MMC3 bridge must not contain mapping calls: {needle}"
            );
        }
        // G7 ②: the legacy kernel's caller count is exactly the 28 external
        // .cpp files documented in plan §A.2 (mmc3.cpp itself excluded).
        let root = repo_root();
        let tokens = [
            "GenMMC3_Init", "GenMMC3Power", "MMC3RegReset", "FixMMC3PRG",
            "FixMMC3CHR", "MMC3_CMDWrite", "MMC3_IRQWrite", "KT008HackWrite",
            "pwrap", "cwrap", "mwrap",
        ];
        let mut callers: Vec<String> = cpp_sources()
            .into_iter()
            .filter(|rel| rel != "src/boards/mmc3.cpp")
            .filter(|rel| {
                let text = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
                let code = strip_cpp_comments(&text);
                tokens.iter().any(|t| word_hits(&code, t) > 0)
            })
            .collect();
        callers.sort();
        // G7 ② (external plan P1/P2, 2026-12-23): the callers are the
        // external files that have NOT been migrated yet (28 -> 25 -> 21).  The list is
        // explicit -- a bare count would let a migrated file slip back in
        // unnoticed while a different file left the family (plan §五
        // M-G7-1 / M-G7-2 / M-G7-3).
        const EXPECTED_CALLERS: &[&str] = &[
            // External plan P3e: no legacy kernel callers remain (G7 == 0).
        ];
        let mut expected: Vec<String> =
            EXPECTED_CALLERS.iter().map(|s| s.to_string()).collect();
        expected.sort();
        assert_eq!(
            callers, expected,
            "legacy MMC3 kernel callers must be exactly the 0 unmigrated external files"
        );
        assert!(!callers.contains(&"src/mapper_mmc3_rust.cpp".to_string()));

        // The three P1 boards are Rust-backed: their files keep only the
        // Init trampoline, and no legacy kernel call is left in them.
        for (rel, needle) in [
            (
                "src/boards/603-5052.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board6035052)",
            ),
            (
                "src/boards/a9746.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardA9746)",
            ),
            (
                "src/boards/kof97.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardKof97)",
            ),
            ("src/boards/158B.cpp", "fceu11::Mmc3RustInit(info, 258)"),
            ("src/boards/189.cpp", "fceu11::Mmc3RustInit(info, 189)"),
            ("src/boards/208.cpp", "fceu11::Mmc3RustInit(info, 208)"),
            ("src/boards/F-15.cpp", "fceu11::Mmc3RustInit(info, 259)"),
            ("src/boards/h2288.cpp", "fceu11::Mmc3RustInit(info, 123)"),
            ("src/boards/sl1632.cpp", "fceu11::Mmc3RustInit(info, 14)"),
            (
                "src/boards/sa-9602b.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardSa9602b)",
            ),
            (
                "src/boards/sheroes.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardSheroes)",
            ),
            (
                "src/boards/8in1.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board8in1)",
            ),
            (
                "src/boards/830118C.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board830118C)",
            ),
            ("src/boards/121.cpp", "fceu11::Mmc3RustInit(info, 121)"),
            ("src/boards/187.cpp", "fceu11::Mmc3RustInit(info, 187)"),
            ("src/boards/199.cpp", "fceu11::Mmc3RustInit(info, 199)"),
            (
                "src/boards/411120-c.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board411120c)",
            ),
            (
                "src/boards/et-100.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board1024ca1)",
            ),
            (
                "src/boards/super24.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardSuper24)",
            ),
            (
                "src/boards/8237.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3Board8237)",
            ),
            (
                "src/boards/hp10xx_hp20xx.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardHpxx)",
            ),
            (
                "src/boards/fk23c.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardFk23c)",
            ),
            (
                "src/boards/fk23c.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardFk23ca)",
            ),
            (
                "src/boards/t-227-1.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardT2271)",
            ),
            (
                "src/boards/et-4320.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBmc810131c)",
            ),
            (
                "src/boards/BMW8544.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBmw8544)",
            ),
            (
                "src/boards/bs4xxxr.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBs400r)",
            ),
            (
                "src/boards/bs4xxxr.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardBs4040r)",
            ),
            (
                "src/boards/coolboy.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardCoolboy)",
            ),
            (
                "src/boards/coolboy.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardMindkids)",
            ),
            (
                "src/boards/coolboy.cpp",
                "fceu11::Mmc3RustInit(info, fceu11::kMmc3BoardAA6023)",
            ),
        ] {
            let text = read_code_lines(rel);
            assert!(text.contains(needle), "{rel} lost its Rust Init trampoline");
            let code = strip_cpp_comments(&text);
            for token in &tokens {
                assert_eq!(
                    word_hits(&code, *token),
                    0,
                    "{rel} still calls the legacy MMC3 kernel: {token}"
                );
            }
        }
    }
/// M-G7-3: the G7 guard must stay an EXPLICIT list of files, not a bare
    /// count.  A count alone would let a migrated file slip back in while a
    /// different file left the family -- and the guard would still be green.
    #[test]
    fn the_mmc3_guard_keeps_its_explicit_caller_list() {
        let me = read_code_lines("src/rust/crates/fceux11-mapper/src/lib.rs");
        assert!(
            me.contains("EXPECTED_CALLERS"),
            "the G7 guard must keep its explicit caller list"
        );
        // The needle is assembled at run time: writing it out in full
        // would put the very string the meta-guard looks for into this
        // file, and the guard would then always be red.
        let bare_count = format!("callers.{}()", "len");
        assert!(
            !me.contains(&bare_count),
            "the G7 guard must not fall back to a bare caller count"
        );
    }
    /// External plan P4: the process cells stay Rust-owned; the deleted
    /// legacy kernel no longer aliases them.
    #[test]
    fn p4_process_cells_are_rust_owned_not_legacy_aliased() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/mmc3.cpp"));
        assert!(!legacy.contains("Mmc3ProcessCellOpts()"));
        assert!(!legacy.contains("Mmc3ProcessCellIsRevB()"));
        assert!(!legacy.contains("uint8 mmc3opts = 0;"));
        assert!(!legacy.contains("static int isRevB = 1;"));
        let header = strip_cpp_comments(&read_code_lines("src/boards/mmc3.h"));
        assert!(!header.contains("extern uint8& mmc3opts;"));
        let bridge = read_code_lines("src/mapper_mmc3_rust.cpp");
        assert!(bridge.contains("FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS"));
        assert!(bridge.contains("FCEUX11_MAPPER_PROCESS_CELL_ISREVB"));
    }

    /// P1-e / P2-2: every family bridge includes the shared bridge template.
    #[test]
    fn the_family_bridges_use_the_shared_template() {
        let root = repo_root();
        for rel in [
            "src/mapper0_rust.cpp",
            "src/mapper_latch_rust.cpp",
            "src/mapper_addrlatch_rust.cpp",
            "src/mapper_f05_rust.cpp",
            "src/mapper_mmc3_rust.cpp",
            "src/mapper_90_rust.cpp",
            "src/mapper_f15_rust.cpp",
            "src/mapper_vrc6_rust.cpp",
            "src/mapper_f01_rust.cpp",
            "src/mapper_f40_rust.cpp",
            "src/mapper_f41_rust.cpp",
            "src/mapper_f47_rust.cpp",
            "src/mapper_f48_rust.cpp",
            "src/mapper_p3a_rust.cpp",
            "src/mapper_p3b_rust.cpp",
            "src/mapper_p3c_rust.cpp",
            "src/mapper_p3d_rust.cpp",
            "src/mapper_p3e_rust.cpp",
            "src/mapper_p3f_rust.cpp",
            "src/mapper_p3g_rust.cpp",
            "src/mapper_p3h_rust.cpp",
        ] {
            let text = std::fs::read_to_string(root.join(rel)).unwrap();
            assert!(
                text.contains("mapper_rust_bridge.h"),
                "{rel} must include mapper_rust_bridge.h"
            );
        }
        let bridge = root.join("src/mapper_rust_bridge.cpp");
        assert!(bridge.exists(), "src/mapper_rust_bridge.cpp must exist");
    }

    /// G6: the legacy datalatch mechanism is gone.
    ///
    /// Scoped to `datalatch.cpp`: the addrlatch family used to have its own
    /// independent mechanism with the same entry-point name, and it is
    /// guarded by G7 below.
    #[test]
    fn the_legacy_latch_mechanism_is_gone_from_datalatch() {
        let root = repo_root();
        let path = root.join("src/boards/datalatch.cpp");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} must exist: {e}", path.display()));

        assert!(
            !text.contains("Latch_Init("),
            "datalatch.cpp still defines or calls Latch_Init — every board must be a \
             LatchRustInit trampoline by now"
        );
        // The ten file-scope statics. `latche` is checked as a word so the
        // build's `latche_ptr` (a different, Rust-owned name) does not trip it.
        for token in ["WSync", "WRAM_owner", "WRAMSIZE", "addrreg", "latcheinit"] {
            assert!(
                !text.contains(token),
                "datalatch.cpp still mentions `{token}` — the shared statics must be gone"
            );
        }
        for token in ["latche", "submapper", "bus_conflict"] {
            let word_hits = text
                .match_indices(token)
                .filter(|(i, _)| {
                    let after = text[*i + token.len()..].chars().next();
                    !matches!(after, Some(c) if c == '_' || c.is_alphanumeric())
                })
                .count();
            assert_eq!(
                word_hits, 0,
                "datalatch.cpp still mentions `{token}` — the shared statics must be gone"
            );
        }
    }

    /// Strip `//` and `/* ... */` comments so guards look at code, not prose.
    /// The token scan below only needs to be exact for ASCII identifiers; the
    /// files it reads are C++ sources where those cannot appear inside
    /// comments we would mis-handle (string literals are skipped properly).
    fn strip_cpp_comments(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len()
                    && !(bytes[i] == b'*' && bytes[i + 1] == b'/')
                {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            } else if bytes[i] == b'"' {
                out.push('"');
                i += 1;
                while i < bytes.len() {
                    out.push(bytes[i] as char);
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                        out.push(bytes[i] as char);
                        i += 1;
                        continue;
                    }
                    let done = bytes[i] == b'"';
                    i += 1;
                    if done {
                        break;
                    }
                }
            } else {
                out.push(bytes[i] as char);
                i += 1;
            }
        }
        out
    }

    /// Whole-word occurrence count (neither neighbouring char is an
    /// identifier character).
    fn word_hits(text: &str, token: &str) -> usize {
        text.match_indices(token)
            .filter(|(i, _)| {
                let before = text[..*i].chars().next_back();
                let after = text[*i + token.len()..].chars().next();
                !matches!(before, Some(c) if c == '_' || c.is_alphanumeric())
                    && !matches!(after, Some(c) if c == '_' || c.is_alphanumeric())
            })
            .count()
    }

    /// G7 (addrlatch): the legacy shared mechanism is gone from
    /// `src/boards/addrlatch.cpp` — no `Latch_Init(` and none of the eleven
    /// file-scope statics. The file must be trampolines + registrations only.
    ///
    /// The scan strips comments first: the file's header explains what was
    /// removed and legitimately names `latche`, `dipswitch` and `WRAM`.
    #[test]
    fn the_legacy_addrlatch_mechanism_is_gone() {
        let root = repo_root();
        let path = root.join("src/boards/addrlatch.cpp");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} must exist: {e}", path.display()));
        let code = strip_cpp_comments(&text);

        assert!(
            !code.contains("Latch_Init("),
            "addrlatch.cpp still defines or calls Latch_Init — every board must be an \
             AddrLatchRustInit trampoline by now"
        );
        let statics = [
            "latche", "latcheinit", "addrreg0", "addrreg1", "dipswitch",
            "WSync", "defread", "WRAM", "WRAM_owner", "WRAMSIZE", "hasBattery",
        ];
        for token in statics {
            assert_eq!(
                word_hits(&code, token),
                0,
                "addrlatch.cpp still mentions the legacy static `{token}` in code"
            );
        }
        // The only thing left in the file is the trampolines and the two
        // registration blocks; the bridge does the rest.
        let trampolines = code.matches("AddrLatchRustInit(info,").count();
        assert_eq!(
            trampolines, 23,
            "addrlatch.cpp must be exactly 23 AddrLatchRustInit trampolines"
        );
    }

    /// G10: no migrated board keeps a C++ sync, cart subclass or power routine.
    ///
    /// This is the "no legacy islands" rule: the whole family moved to the
    /// profile table, so none of these names may survive anywhere under `src/`.
    ///
    /// The judgement is "**defines**", not "mentions" — the same distinction G1
    /// had to make. Historical comments legitimately name the deleted functions
    /// ("the legacy UNROMSync / Latch_Init path is gone"), and a name in a
    /// comment cannot execute.
    #[test]
    fn no_migrated_board_keeps_a_cpp_sync_or_cart() {
        let root = repo_root();
        let mut offenders = Vec::new();

        let syncs = [
            "M8Sync", "M11Sync", "M29Sync", "M38Sync", "MHROMSync", "M70Sync", "M78Sync",
            "M86Sync", "M87Sync", "M89Sync", "SSUNROMSync", "M94Sync", "M97Sync",
            "M101Sync", "M107Sync", "M113Sync", "M152Sync", "M180Sync", "M184Sync",
            "M203Sync", "M240Sync", "M241Sync", "BMCA65ASSync", "BMC11160Sync",
            "UNROMSync", "CNROMSync", "ANROMSync", "CPROMSync",
            // addrlatch family (23 boards)
            "BMCD1038Sync", "BMCGK192Sync", "M59Sync", "M61Sync", "M92Sync",
            "M174Sync", "M200Sync", "M201Sync", "M202Sync", "M204Sync", "M212Sync",
            "M213Sync", "M214Sync", "M217Sync", "M227Sync", "M229Sync", "M231Sync",
            "M242Sync", "BMC810544CA1Sync", "BMC190in1Sync", "UNL43272Sync",
            "BMCG146Sync", "BMCNTD03Sync",
        ];
        let carts = [
            "ColorDreamsCart", "GnromCart", "Mapper70Cart", "Mapper78Cart", "Mapper86Cart",
            "Mapper87Cart", "Mapper89Cart", "Mapper94Cart", "Mapper97Cart", "Mapper93Cart",
            "Mapper38Cart",
            // addrlatch A class
            "Mapper58Cart", "Mapper59Cart", "Mapper60Cart", "Mapper61Cart", "Mapper92Cart",
        ];

        let mut needles: Vec<String> = syncs
            .iter()
            .map(|s| format!("static void {s}("))
            .collect();
        for c in carts {
            needles.push(format!("class {c}"));
            needles.push(format!("{c}::save_mapper_state"));
        }

        // Search every C/C++ source under src/, excluding the Rust target dir.
        let mut stack = vec![root.join("src")];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if entry.file_name().to_string_lossy() == "target" {
                        continue;
                    }
                    stack.push(path);
                } else if matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("cpp" | "h" | "c")
                ) {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        for needle in &needles {
                            if text.contains(needle.as_str()) {
                                offenders.push(format!("{needle} in {}", path.display()));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "migrated boards must not keep a C++ implementation: {offenders:?}"
        );
    }

    /// P2-2 (vrc6 pilot): mapper 24 is Rust-backed, mapper 26 stays legacy.
    ///
    /// The two boards share one file and one set of statics, so the split is
    /// a source-level contract that no behaviour test can see directly:
    /// `Mapper24_Init` must be a `Vrc6RustInit(info, 24)` trampoline (it must
    /// not touch the legacy `is26` / `VRC6_ESI` path), while `Mapper26_Init`
    /// still sets `is26 = 1` and keeps the legacy power / IRQ / ESM wiring.
    #[test]
    fn mapper24_is_rust_backed_and_mapper26_stays_legacy() {
        let legacy = read_code_lines("src/boards/vrc6.cpp");
        let legacy = strip_cpp_comments(&legacy);
        let i24 = legacy
            .find("void Mapper24_Init(CartInfo *info)")
            .expect("Mapper24_Init must still exist in vrc6.cpp");
        let body24_start = legacy[i24..].find('{').map(|i| i24 + i).unwrap();
        let body24_end = legacy[body24_start..]
            .find("\n}")
            .map(|i| body24_start + i)
            .unwrap();
        let body24 = &legacy[body24_start..body24_end];
        assert!(
            body24.contains("Vrc6RustInit(info, 24)"),
            "Mapper24_Init must be a Vrc6RustInit(info, 24) trampoline: {body24}"
        );
        for forbidden in ["is26", "VRC6Power", "VRC6_ESI", "VRC6IRQHook", "AddExState", "StateRestore"] {
            assert!(
                !body24.contains(forbidden),
                "Mapper24_Init must not touch the legacy vrc6 path (`{forbidden}`): {body24}"
            );
        }
        let i26 = legacy
            .find("void Mapper26_Init(CartInfo *info)")
            .expect("Mapper26_Init must still exist in vrc6.cpp");
        let i26_end = (i26 + 400).min(legacy.len());
        let body26 = &legacy[i26..i26_end];
        assert!(
            body26.contains("is26 = 1") && body26.contains("VRC6Power") && body26.contains("VRC6_ESI"),
            "Mapper26_Init must keep the legacy 26 wiring"
        );
        // The mapper-24 factory must hand out the Rust cart, not Vrc6Cart.
        let bridge = read_code_lines("src/mapper_vrc6_rust.cpp");
        assert!(
            bridge.contains("Vrc6RustCart::on_power") && bridge.contains("Vrc6RustCart::save_mapper_state"),
            "mapper_vrc6_rust.cpp must define Vrc6RustCart"
        );
        let vrc6 = read_code_lines("src/boards/vrc6.cpp");
        let reg24 = vrc6
            .find("kVrc6Register24")
            .expect("kVrc6Register24 must exist");
        let reg24_end = (reg24 + 400).min(vrc6.len());
        let reg24_block = &vrc6[reg24..reg24_end];
        assert!(
            reg24_block.contains("Vrc6RustCart"),
            "the mapper-24 factory must construct Vrc6RustCart"
        );
        let reg26 = vrc6
            .find("kVrc6Register26")
            .expect("kVrc6Register26 must exist");
        let reg26_end = (reg26 + 400).min(vrc6.len());
        let reg26_block = &vrc6[reg26..reg26_end];
        assert!(
            reg26_block.contains("Vrc6Cart") && !reg26_block.contains("Vrc6RustCart"),
            "the mapper-26 factory must keep Vrc6Cart"
        );
    }

    /// P3 batch 1 (F15): boards 33 / 48 / 91 / 116 are Rust-backed trampolines
    /// and their legacy bodies are gone.
    #[test]
    fn f15_boards_are_rust_backed_trampolines() {
        let p33 = strip_cpp_comments(&read_code_lines("src/boards/33.cpp"));
        assert!(p33.contains("F15RustInit(info, 33)"));
        assert!(p33.contains("F15RustInit(info, 48)"));
        for needle in [
            "static uint8 regs[8]", "static void Sync(", "M33Write", "M48Write", "M33Power",
            "M48Power", "M48IRQ", "StateRestore", "StateRegs",
        ] {
            assert!(!p33.contains(needle), "33.cpp still carries legacy piece: {needle}");
        }
        let p91 = strip_cpp_comments(&read_code_lines("src/boards/91.cpp"));
        assert!(p91.contains("F15RustInit(info, 91)"));
        for needle in [
            "static uint8 cregs", "static void Sync(", "M91Write0", "M91Write1",
            "M91Power", "M91IRQHook", "StateRestore", "StateRegs",
        ] {
            assert!(!p91.contains(needle), "91.cpp still carries legacy piece: {needle}");
        }
        let p116 = strip_cpp_comments(&read_code_lines("src/boards/116.cpp"));
        assert!(p116.contains("F15RustInit(info, 116)"));
        assert!(p116.contains("F15RustPower"));
        for needle in [
            "static uint8 mode", "UNLSL12ModeWrite", "UNLSL12Write", "UNLSL12HBIRQ",
            "UNLSL12Power", "StateRestore", "StateRegs", "static void Sync(",
        ] {
            assert!(!p116.contains(needle), "116.cpp still carries legacy piece: {needle}");
        }
        let bridge = read_code_lines("src/mapper_f15_rust.cpp");
        assert!(bridge.contains("F15RustInit"));
        assert!(bridge.contains("install_hb"));
        assert!(bridge.contains("HANDLER_F15_M33_WRITE"));
    }

    /// P3 batch 1 (F48): mapper 188 (karaoke) is Rust-backed.
    ///
    /// karaoke.cpp must be a trampoline + registration only: Mapper188_Init
    /// forwards to F48RustInit(info, 188) and the legacy statics/functions
    /// (latche, Sync, M188Write, ExtDev, Power, StateRestore, AddExState) are
    /// gone.  The bridge must keep the ROM_size hand-off, the ExtDev read
    /// thunk returning 3 and the LATC cell registration.
    #[test]
    fn mapper188_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/karaoke.cpp"));
        let init = legacy
            .find("void Mapper188_Init(CartInfo *info)")
            .expect("Mapper188_Init must still exist in karaoke.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F48RustInit(info, 188)"),
            "Mapper188_Init must be an F48RustInit(info, 188) trampoline: {body}"
        );
        for forbidden in [
            "latche", "M188Write", "ExtDev", "Sync", "StateRestore", "AddExState",
            "GameStateRestore", "info->Power",
        ] {
            assert!(
                !body.contains(forbidden),
                "Mapper188_Init must not touch the legacy path (`{forbidden}`): {body}"
            );
        }
        for needle in [
            "static uint8 latche",
            "static void Sync",
            "static DECLFW(M188Write)",
            "static DECLFR(ExtDev)",
            "static void Power",
            "static void StateRestore",
            "extern uint32 ROM_size",
        ] {
            assert!(
                !legacy.contains(needle),
                "karaoke.cpp still defines the legacy piece `{needle}`"
            );
        }
        // The registration and factory stay untouched.
        assert!(legacy.contains("MapperEntry{188, \"\", &Mapper188_Init"));
        assert!(legacy.contains("Mapper188Cart"));
        let bridge = read_code_lines("src/mapper_f48_rust.cpp");
        for needle in [
            "spec.prg_banks_16k = ROM_size;",
            "F48RustInit",
            "F48RustPower",
            "F48RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_F48_M188_WRITE",
            "FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_f48_rust.cpp must contain `{needle}`"
            );
        }
        assert!(
            bridge.contains("return 3;"),
            "the ExtDev read thunk must return 3"
        );
    }

    /// P3 batch 2 pilot (origF40): mapper 222 is Rust-backed.
    ///
    /// 222.cpp must be a trampoline only: Mapper222_Init forwards to
    /// F40RustInit(info, 222) and the legacy statics/handlers (IRQCount,
    /// IRQa, prg_reg, chr_reg, mirr, StateRegs, M222IRQ, M222Write, Sync,
    /// M222Power, StateRestore, AddExState) are gone.  The bridge must keep
    /// the scanline predicate hand-off, the handler id 225 write thunk, the
    /// HBlank hook and the five-cell registration.
    #[test]
    fn mapper222_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/222.cpp"));
        let init = legacy
            .find("void Mapper222_Init(CartInfo *info)")
            .expect("Mapper222_Init must still exist in 222.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F40RustInit(info, 222)"),
            "Mapper222_Init must be an F40RustInit(info, 222) trampoline: {body}"
        );
        for forbidden in [
            "M222Write", "M222IRQ", "M222Power", "StateRestore", "StateRegs",
            "AddExState", "GameStateRestore", "GameHBIRQHook", "info->Power",
            "Sync", "IRQCount", "IRQa", "prg_reg", "chr_reg", "mirr",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "222.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_f40_rust.cpp");
        for needle in [
            "F40RustInit",
            "F40RustPower",
            "F40RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F40_WRITE",
            "FCEUX11_MAPPER_EVENT_HBLANK",
            "scanline_ref() < 240",
            "install_hb",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_f40_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 pilot (origF41): mapper 471 is Rust-backed.
    ///
    /// 471.cpp must be a trampoline + registration only: Mapper471_Init
    /// forwards to F41RustInit(info, 471) and the legacy latch/Sync/Write/
    /// Reset/Power/StateRestore/HBHook/AddExState are gone.  The registration
    /// and the Mapper471Cart factory stay untouched.  The bridge must keep the
    /// handler id 226 write thunk, the HBlank hook, the Reset thunk and the
    /// single-cell registration.
    #[test]
    fn mapper471_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/471.cpp"));
        let init = legacy
            .find("void Mapper471_Init(CartInfo *info)")
            .expect("Mapper471_Init must still exist in 471.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F41RustInit(info, 471)"),
            "Mapper471_Init must be an F41RustInit(info, 471) trampoline: {body}"
        );
        for forbidden in [
            "static uint32 latch", "static void Sync", "static DECLFW(Write)",
            "static void Reset", "static void Power", "static void StateRestore",
            "static void HBHook", "AddExState", "GameStateRestore",
            "GameHBIRQHook", "info->Power", "info->Reset",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "471.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        // The registration and factory stay untouched.
        assert!(legacy.contains("MapperEntry{471, \"Impact Soft IM1\", &Mapper471_Init"));
        assert!(legacy.contains("Mapper471Cart"));
        let bridge = read_code_lines("src/mapper_f41_rust.cpp");
        for needle in [
            "F41RustInit",
            "F41RustPower",
            "F41RustReset",
            "F41RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F41_WRITE",
            "FCEUX11_MAPPER_EVENT_HBLANK",
            "install_hb",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_f41_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker B (origF11): mappers 28 / 132 (+ UNIF 22211) / 172 /
    /// 173 / 216 / 225 / 255 / 228 are Rust-backed.
    ///
    /// The five legacy files must be Init trampolines + registration only:
    /// every Init forwards to F11RustInit(info, <board>) and no legacy
    /// statics / handlers / AddExState / GameStateRestore survive.  The
    /// bridge must keep the handler id table, the cell lookup and the four
    /// read thunks.
    #[test]
    fn p3b_origf11_is_rust_backed() {
        let files: &[(&str, &str, u32)] = &[
            ("src/boards/28.cpp", "Mapper28_Init", 28),
            ("src/boards/01-222.cpp", "UNL22211_Init", 132),
            ("src/boards/01-222.cpp", "Mapper172_Init", 172),
            ("src/boards/01-222.cpp", "Mapper173_Init", 173),
            ("src/boards/bonza.cpp", "Mapper216_Init", 216),
            ("src/boards/225.cpp", "Mapper225_Init", 225),
            ("src/boards/225.cpp", "Mapper255_Init", 255),
            ("src/boards/228.cpp", "Mapper228_Init", 228),
        ];
        for (rel, init_name, board) in files {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            assert!(
                legacy.contains(&format!("void {init_name}(CartInfo *info)"))
                    || legacy.contains(&format!("void {init_name}(CartInfo* info)")),
                "{rel}: {init_name} must exist"
            );
            assert!(
                legacy.contains(&format!("fceu11::F11RustInit(info, {board});")),
                "{rel}: {init_name} must forward to F11RustInit(info, {board})"
            );
        }
        for (rel, forbidden) in [
            ("src/boards/28.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler", "prg_mask_16k",
                "SyncMirror", "WriteEXP", "WritePRG", "M28Reset", "M28Power",
            ][..]),
            ("src/boards/01-222.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "SetWriteHandler", "SetReadHandler", "UNL22211Power",
                "UNL22211ReadLo", "UNL22211WriteLo", "UNL22211WriteHi",
            ][..]),
            ("src/boards/bonza.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "SetWriteHandler", "SetReadHandler", "M216WriteHi",
                "M216Write5000", "M216Read5000", "prg_reg", "chr_reg",
            ][..]),
            ("src/boards/225.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "M225Write", "M225LoWrite", "M225LoRead", "M225Power",
                "M225Reset", "extraRAM",
            ][..]),
            ("src/boards/228.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "M228Write", "M228RamWrite", "M228RamRead", "M228Reset",
                "M228Power", "mram", "areg", "vreg",
            ][..]),
        ] {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            for token in forbidden {
                assert!(
                    !legacy.contains(token),
                    "{rel} still carries the legacy path (`{token}`)"
                );
            }
        }
        // Registration stays untouched.
        let r28 = read_code_lines("src/boards/28.cpp");
        assert!(r28.contains("MapperEntry{") && r28.contains("&Mapper28_Init"));
        assert!(r28.contains("Mapper28Cart"));
        let r132 = read_code_lines("src/boards/01-222.cpp");
        assert!(r132.contains("&UNL22211_Init") && r132.contains("&Mapper172_Init"));
        assert!(r132.contains("&Mapper173_Init"));
        assert!(r132.contains("Mapper132Cart") && r132.contains("Mapper172Cart"));
        assert!(r132.contains("Mapper173Cart"));

        let bridge = read_code_lines("src/mapper_p3b_rust.cpp");
        for needle in [
            "F11RustInit",
            "F11RustPower",
            "F11RustReset",
            "F11RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM",
            "FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE",
            "register_cells(init)",
            "find_cell",
            "g_f11_is173",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3b_rust.cpp must contain `{needle}`"
            );
        }
        // Reset is installed only on the four legacy boards that had one.
        assert!(bridge.contains("board == 28 || board == 225 || board == 255 || board == 228"));
    }

    /// P3 batch 2 worker B (origF12): mappers 31 / 235 / 605 (UNIF 8157) /
    /// 606 (UNIF 70in1) / 607 (UNIF 70in1B) are Rust-backed.
    ///
    /// The four legacy files must be Init trampolines + registration only:
    /// every Init forwards to F12RustInit(info, <board>) and the legacy
    /// statics / handlers / AddExState / GameStateRestore are gone.  The
    /// bridge must keep the handler id table, the cell lookup for the three
    /// read thunks and the 235 / 605 spec hand-offs.
    #[test]
    fn p3b_origf12_is_rust_backed() {
        let files: &[(&str, &str, u32)] = &[
            ("src/boards/inlnsf.cpp", "Mapper31_Init", 31),
            ("src/boards/235.cpp", "Mapper235_Init", 235),
            ("src/boards/8157.cpp", "UNL8157_Init", 605),
            ("src/boards/bmc70in1.cpp", "BMC70in1_Init", 606),
            ("src/boards/bmc70in1.cpp", "BMC70in1B_Init", 607),
        ];
        for (rel, init_name, board) in files {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            assert!(
                legacy.contains(&format!("void {init_name}(CartInfo *info)"))
                    || legacy.contains(&format!("void {init_name}(CartInfo* info)")),
                "{rel}: {init_name} must exist"
            );
            assert!(
                legacy.contains(&format!("fceu11::F12RustInit(info, {board});")),
                "{rel}: {init_name} must forward to F12RustInit(info, {board})"
            );
        }
        for (rel, forbidden) in [
            ("src/boards/inlnsf.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler", "regs",
                "M31Write", "M31Power", "StateRestore",
            ][..]),
            ("src/boards/235.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler", "cmdreg",
                "openbus", "unrom", "PRGROMSize", "M235Read", "M235Write",
                "M235Reset", "M235Power", "M235Restore", "head.ROM_size",
            ][..]),
            ("src/boards/8157.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler", "cmdreg",
                "UNL8157Read", "UNL8157Write", "UNL8157Power",
                "UNL8157Reset", "UNL8157Restore", "static uint8 reset",
            ][..]),
            ("src/boards/bmc70in1.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "is_large_banks", "hw_switch", "large_bank", "prg_bank",
                "chr_bank", "bank_mode", "mirroring", "BMC70in1Read",
                "BMC70in1Write", "BMC70in1Reset", "BMC70in1Power",
                "StateRestore",
            ][..]),
        ] {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            for token in forbidden {
                assert!(
                    !legacy.contains(token),
                    "{rel} still carries the legacy path (`{token}`)"
                );
            }
        }
        // Registration stays untouched.
        let inlnsf = read_code_lines("src/boards/inlnsf.cpp");
        assert!(inlnsf.contains("MapperEntry{31, \"infiniteneslives-NSF\", &Mapper31_Init"));
        assert!(inlnsf.contains("Mapper31Cart"));

        let bridge = read_code_lines("src/mapper_p3b_rust.cpp");
        for needle in [
            "F12RustInit",
            "F12RustPower",
            "F12RustReset",
            "F12RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ",
            "spec.prg_kb = static_cast<uint32_t>(head.ROM_size) * 16u;",
            "fceu11::g_bus.prg_ptr()[1] != nullptr",
            "register_cells(init)",
            "register_cells_f12(init)",
            "AddExState(&g_f12_cell_table.entries[0], ~0u, 0, nullptr)",
            "find_cell",
            "g_f12_ob",
            "g_f12_creg",
            "g_f12_rest",
            "g_f12_bm",
            "g_f12_dpsw",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3b_rust.cpp must contain `{needle}`"
            );
        }
        // Reset is installed only on the four legacy boards that had one.
        assert!(bridge.contains("board == 235 || board == 605 || board == 606 || board == 607"));
    }

    /// P3 batch 2 worker B (origF14): boards 117 / 183 and UNIF TF1201 -> 608.
    /// The three legacy files must be Init trampolines + registration only:
    /// every Init forwards to F14RustInit(info, <board>) and the legacy
    /// statics / handlers / AddExState / GameStateRestore / GameHBIRQHook are
    /// gone.  The bridge must keep the handler id table, the HBlank hook
    /// forward and the scanline predicate hand-off.
    #[test]
    fn p3b_origf14_is_rust_backed() {
        let files: &[(&str, &str, u32)] = &[
            ("src/boards/117.cpp", "Mapper117_Init", 117),
            ("src/boards/183.cpp", "Mapper183_Init", 183),
            ("src/boards/tf-1201.cpp", "UNLTF1201_Init", 608),
        ];
        for (rel, init_name, board) in files {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            assert!(
                legacy.contains(&format!("void {init_name}(CartInfo *info)"))
                    || legacy.contains(&format!("void {init_name}(CartInfo* info)")),
                "{rel}: {init_name} must exist"
            );
            assert!(
                legacy.contains(&format!("fceu11::F14RustInit(info, {board});")),
                "{rel}: {init_name} must forward to F14RustInit(info, {board})"
            );
        }
        for (rel, forbidden) in [
            ("src/boards/117.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "GameHBIRQHook", "prgreg", "chrreg", "IRQa", "IRQCount",
                "IRQLatch", "M117Write", "M117Power", "M117IRQHook",
                "StateRestore", "Sync",
            ][..]),
            ("src/boards/183.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "GameHBIRQHook", "IRQCount", "IRQPre", "IRQa", "M183Write",
                "M183Power", "M183IRQCounter", "SyncPrg", "SyncMirr",
                "SyncChr", "StateRestore",
            ][..]),
            ("src/boards/tf-1201.cpp", &[
                "StateRegs", "AddExState", "GameStateRestore", "info->Power",
                "info->Reset", "SetWriteHandler", "SetReadHandler",
                "GameHBIRQHook", "prg0", "prg1", "mirr", "swap", "IRQCount",
                "IRQPre", "IRQa", "UNLTF1201Write", "UNLTF1201Power",
                "UNLTF1201IRQCounter", "SyncPrg", "SyncChr", "StateRestore",
            ][..]),
        ] {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            for token in forbidden {
                assert!(
                    !legacy.contains(token),
                    "{rel} still carries the legacy path (`{token}`)"
                );
            }
        }
        // Registration stays untouched.
        let m117 = read_code_lines("src/boards/117.cpp");
        assert!(m117.contains("MapperEntry{117, \"FUTURE MEDIA BOARD\", &Mapper117_Init"));
        assert!(m117.contains("Mapper117Cart"));
        let m183 = read_code_lines("src/boards/183.cpp");
        assert!(m183.contains("MapperEntry{183, \"\", &Mapper183_Init"));
        assert!(m183.contains("Mapper183Cart"));

        let bridge = read_code_lines("src/mapper_p3b_rust.cpp");
        for needle in [
            "F14RustInit",
            "F14RustPower",
            "F14RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE",
            "g_hooks.install_hb(&F14RustHBlank)",
            "fceux11_mapper_event",
            "g_f14_scanline_lt_240",
            "scanline_ref() < 240",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3b_rust.cpp must contain `{needle}`"
            );
        }
        // None of the three legacy boards installs a Reset callback.
        assert!(!bridge.contains("F14RustReset"));
    }
    #[test]
    fn the_p3a_f02_boards_are_rust_backed() {
        let cases: [(&str, &str, &str); 10] = [
            ("src/boards/151.cpp", "void Mapper151_Init(CartInfo *info)", "F02RustInit(info, 151)"),
            ("src/boards/subor.cpp", "void Mapper166_Init(CartInfo *info)", "F02RustInit(info, 166)"),
            ("src/boards/subor.cpp", "void Mapper167_Init(CartInfo *info)", "F02RustInit(info, 167)"),
            ("src/boards/206.cpp", "void Mapper206_Init(CartInfo *info)", "F02RustInit(info, 206)"),
            ("src/boards/bmc42in1r.cpp", "void Mapper226_Init(CartInfo *info)", "F02RustInit(info, 226)"),
            ("src/boards/bmc42in1r.cpp", "void Mapper233_Init(CartInfo *info)", "F02RustInit(info, 233)"),
            ("src/boards/230.cpp", "void Mapper230_Init(CartInfo *info)", "F02RustInit(info, 230)"),
            ("src/boards/244.cpp", "void Mapper244_Init(CartInfo *info)", "F02RustInit(info, 244)"),
            ("src/boards/354.cpp", "void Mapper354_Init(CartInfo *info)", "F02RustInit(info, 354)"),
            ("src/boards/12in1.cpp", "void BMC12IN1_Init(CartInfo *info)", "F02RustInit(info, 600)"),
        ];
        for (rel, sig, call) in cases {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            let init = legacy
                .find(sig)
                .unwrap_or_else(|| panic!("{sig} must still exist in {rel}"));
            let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
            let body_end = legacy[body_start..]
                .find("\n}")
                .map(|i| body_start + i)
                .unwrap();
            let body = &legacy[body_start..body_end];
            assert!(
                body.contains(call),
                "{rel} must be a {call} trampoline: {body}"
            );
            for forbidden in [
                "static uint8", "StateRegs", "AddExState", "GameStateRestore",
                "info->Power", "info->Reset", "Sync", "SetReadHandler",
                "SetWriteHandler", "setprg", "setchr", "setmirror",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3a_rust.cpp");
        for needle in [
            "F02RustInit",
            "F02RustPower",
            "F02RustReset",
            "F02RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_F02_M151_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M166_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M206_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M226_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M230_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M244_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M354_WRITE",
            "FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE",
            "register_cells(init)",
            "spec.chr_kb =",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3a_rust.cpp must contain `{needle}`"
            );
        }
    }
    #[test]
    fn the_p3a_f06_boards_are_rust_backed() {
        let cases: [(&str, &str, &str); 8] = [
            ("src/boards/175.cpp", "void Mapper175_Init(CartInfo *info)", "F06RustInit(info, 175)"),
            ("src/boards/193.cpp", "void Mapper193_Init(CartInfo *info)", "F06RustInit(info, 193)"),
            ("src/boards/n625092.cpp", "void UNLN625092_Init(CartInfo *info)", "F06RustInit(info, 221)"),
            ("src/boards/232.cpp", "void Mapper232_Init(CartInfo *info)", "F06RustInit(info, 232)"),
            ("src/boards/234.cpp", "void Mapper234_Init(CartInfo *info)", "F06RustInit(info, 234)"),
            ("src/boards/ac-08.cpp", "void AC08_Init(CartInfo *info)", "F06RustInit(info, 601)"),
            ("src/boards/bmc64in1nr.cpp", "void BMC64in1nr_Init(CartInfo *info)", "F06RustInit(info, 602)"),
            ("src/boards/ks7010.cpp", "void UNLKS7010_Init(CartInfo *info)", "F06RustInit(info, 603)"),
        ];
        for (rel, sig, call) in cases {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            let init = legacy
                .find(sig)
                .unwrap_or_else(|| panic!("{sig} must still exist in {rel}"));
            let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
            let body_end = legacy[body_start..]
                .find("\n}")
                .map(|i| body_start + i)
                .unwrap();
            let body = &legacy[body_start..body_end];
            assert!(
                body.contains(call),
                "{rel} must be a {call} trampoline: {body}"
            );
            for forbidden in [
                "static uint8", "StateRegs", "AddExState", "GameStateRestore",
                "info->Power", "info->Reset", "Sync", "SetReadHandler",
                "SetWriteHandler", "setprg", "setchr", "setmirror",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3a_rust.cpp");
        for needle in [
            "F06RustInit",
            "F06RustPower",
            "F06RustReset",
            "F06RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_F06_M175_READ",
            "FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1",
            "FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2",
            "FCEUX11_MAPPER_HANDLER_F06_M193_WRITE",
            "FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD",
            "FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK",
            "FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK",
            "FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG",
            "FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK",
            "FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG",
            "FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR",
            "FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE",
            "FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO",
            "FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI",
            "FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3a_rust.cpp must contain `{needle}`"
            );
        }
    }
    #[test]
    fn the_p3a_f07_boards_are_rust_backed() {
        let cases: [(&str, &str, &str); 1] = [(
            "src/boards/ks7013.cpp",
            "void UNLKS7013B_Init(CartInfo *info)",
            "F07RustInit(info, 604)",
        )];
        for (rel, sig, call) in cases {
            let legacy = strip_cpp_comments(&read_code_lines(rel));
            let init = legacy
                .find(sig)
                .unwrap_or_else(|| panic!("{sig} must still exist in {rel}"));
            let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
            let body_end = legacy[body_start..]
                .find("\n}")
                .map(|i| body_start + i)
                .unwrap();
            let body = &legacy[body_start..body_end];
            assert!(
                body.contains(call),
                "{rel} must be a {call} trampoline: {body}"
            );
            for forbidden in [
                "static uint8", "StateRegs", "AddExState", "GameStateRestore",
                "info->Power", "info->Reset", "Sync", "SetReadHandler",
                "SetWriteHandler", "setprg", "setchr", "setmirror",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3a_rust.cpp");
        for needle in [
            "F07RustInit",
            "F07RustPower",
            "F07RustReset",
            "F07RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE",
            "FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3a_rust.cpp must contain `{needle}`"
            );
        }
    }
    /// P3 batch 2 worker D (origF03): the eight UNIF-only boards are
    /// Rust-backed.  Each legacy board file is a trampoline only, and the
    /// bridge keeps every handler table entry, the cell registration and the
    /// EH8813A read thunk.
    #[test]
    fn orig_f03_boards_are_rust_backed() {
        let cases = [
            ("src/boards/80013-B.cpp", "void BMC80013B_Init(CartInfo *info)", "P3DRustInit(info, 617)"),
            ("src/boards/ax5705.cpp", "void UNLAX5705_Init(CartInfo *info)", "P3DRustInit(info, 618)"),
            ("src/boards/bb.cpp", "void UNLBB_Init(CartInfo *info)", "P3DRustInit(info, 619)"),
            ("src/boards/bs-5.cpp", "void BMCBS5_Init(CartInfo *info)", "P3DRustInit(info, 620)"),
            ("src/boards/eh8813a.cpp", "void UNLEH8813A_Init(CartInfo *info)", "P3DRustInit(info, 621)"),
            ("src/boards/gs-2004.cpp", "void BMCGS2004_Init(CartInfo *info)", "P3DRustInit(info, 622)"),
            ("src/boards/gs-2013.cpp", "void BMCGS2013_Init(CartInfo *info)", "P3DRustInit(info, 623)"),
            ("src/boards/hp898f.cpp", "void BMCHP898F_Init(CartInfo *info)", "P3DRustInit(info, 624)"),
        ];
        for (rel, sig, call) in cases {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            if rel.ends_with("ax5705.cpp") {
                // Keep the one pre-existing descriptive comment out of the
                // legacy-marker scan; the code body is checked below.
            }
            let legacy = strip_cpp_comments(&text);
            assert!(
                legacy.contains(sig),
                "{rel} must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "{rel} must forward to {call}"
            );
            for forbidden in [
                "Sync",
                "AddExState",
                "StateRegs",
                "info->Power",
                "info->Reset",
                "GameStateRestore",
                "SetReadHandler",
                "SetWriteHandler",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3d_rust.cpp");
        for needle in [
            "P3DRustInit",
            "P3DRustPower",
            "P3DRustReset",
            "P3DRustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ",
            "FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE",
            "register_cells(init)",
            "CartBR",
            "board_has_reset",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3d_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker D (origF04): the five UNIF-only boards are
    /// Rust-backed.  Each legacy board file is a trampoline only, and the
    /// bridge keeps every handler table entry, the cell registration and the
    /// reset/restore conditionals.
    #[test]
    fn orig_f04_boards_are_rust_backed() {
        let cases = [
            ("src/boards/ks7016.cpp", "void UNLKS7016_Init(CartInfo *info)", "P3DRustInit(info, 625)"),
            ("src/boards/ks7031.cpp", "void UNLKS7031_Init(CartInfo *info)", "P3DRustInit(info, 626)"),
            ("src/boards/ks7057.cpp", "void UNLKS7057_Init(CartInfo *info)", "P3DRustInit(info, 627)"),
            ("src/boards/le05.cpp", "void LE05_Init(CartInfo *info)", "P3DRustInit(info, 628)"),
            ("src/boards/t-262.cpp", "void BMCT262_Init(CartInfo *info)", "P3DRustInit(info, 629)"),
        ];
        for (rel, sig, call) in cases {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            let legacy = strip_cpp_comments(&text);
            assert!(
                legacy.contains(sig),
                "{rel} must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "{rel} must forward to {call}"
            );
            for forbidden in [
                "Sync",
                "AddExState",
                "StateRegs",
                "info->Power",
                "info->Reset",
                "GameStateRestore",
                "SetReadHandler",
                "SetWriteHandler",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3d_rust.cpp");
        for needle in [
            "P3DRustInit",
            "P3DRustPower",
            "P3DRustReset",
            "P3DRustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE",
            "register_cells(init)",
            "CartBR",
            "board_has_reset",
            "board_has_restore",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3d_rust.cpp must contain `{needle}`"
            );
        }
    }
    /// P3 batch 3 worker A (origH01): iNES 34 / 82 / 99 / 125 (LH32) / 156 /
    /// 177 / 246 and UNIF KS7012 (board code 630) are Rust-backed.
    ///
    /// Every legacy board file is a trampoline only: the public Init symbol
    /// keeps its name and forwards to P3ERustInit(info, board), and the
    /// legacy Sync / handlers / state registration are gone.  The bridge
    /// keeps the eight handler ids 232..=239, the WRAM cell setup, the
    /// FCEU_MemoryRand replay and the legacy $4016 write capture.
    #[test]
    fn orig_h01_boards_are_rust_backed() {
        let cases = [
            ("src/boards/34.cpp", "void Mapper34_Init(CartInfo *info)", "P3ERustInit(info, 34)"),
            ("src/boards/82.cpp", "void Mapper82_Init(CartInfo *info)", "P3ERustInit(info, 82)"),
            ("src/boards/99.cpp", "void Mapper99_Init(CartInfo *info)", "P3ERustInit(info, 99)"),
            ("src/boards/lh32.cpp", "void LH32_Init(CartInfo *info)", "P3ERustInit(info, 125)"),
            ("src/boards/156.cpp", "void Mapper156_Init(CartInfo *info)", "P3ERustInit(info, 156)"),
            ("src/boards/177.cpp", "void Mapper177_Init(CartInfo *info)", "P3ERustInit(info, 177)"),
            ("src/boards/246.cpp", "void Mapper246_Init(CartInfo *info)", "P3ERustInit(info, 246)"),
            ("src/boards/ks7012.cpp", "void UNLKS7012_Init(CartInfo *info)", "P3ERustInit(info, 630)"),
        ];
        for (rel, sig, call) in cases {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            let legacy = strip_cpp_comments(&text);
            assert!(
                legacy.contains(sig),
                "{rel} must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "{rel} must forward to {call}"
            );
            for forbidden in [
                "Sync",
                "AddExState",
                "StateRegs",
                "info->Power",
                "info->Reset",
                "GameStateRestore",
                "SetReadHandler",
                "SetWriteHandler",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let bridge = read_code_lines("src/mapper_p3e_rust.cpp");
        for needle in [
            "P3ERustInit",
            "P3ERustPower",
            "P3ERustReset",
            "P3ERustStateRestore",
            "H01_M34_WRITE_ID",
            "H01_M82_WRITE_ID",
            "H01_M99_WRITE_ID",
            "H01_M125_WRITE_ID",
            "H01_M156_WRITE_ID",
            "H01_M177_WRITE_ID",
            "H01_M246_WRITE_ID",
            "H01_KS7012_WRITE_ID",
            "register_cells(init)",
            "FCEU_MemoryRand",
            "GetWriteHandler",
            "kWrites[]",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3e_rust.cpp must contain `{needle}`"
            );
        }
    }
    /// P3 batch 3 worker D (origH11): board 68 (iNES 68 / UNIF NTBROM,
    /// Sunsoft mapper #4) is Rust-backed.  src/boards/68.cpp is a trampoline
    /// only; the bridge keeps the handler tables, the cell registration, the
    /// WRAM fill / save-buffer handoff and the Close install.
    #[test]
    fn orig_h11_boards_are_rust_backed() {
        let rel = "src/boards/68.cpp";
        let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
        let legacy = strip_cpp_comments(&text);
        assert!(
            legacy.contains("void Mapper68_Init(CartInfo *info)"),
            "{rel} must keep the public Init signature"
        );
        assert!(
            legacy.contains("P3HRustInit(info, 68)"),
            "{rel} must forward to P3HRustInit(info, 68)"
        );
        for forbidden in [
            "Sync",
            "AddExState",
            "StateRegs",
            "info->Power",
            "info->Reset",
            "GameStateRestore",
            "SetReadHandler",
            "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "{rel} still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(
            legacy.contains("kMapper68Register"),
            "{rel} must keep the Mapper68 registration"
        );
        let bridge = read_code_lines("src/mapper_p3h_rust.cpp");
        for needle in [
            "P3HRustInit",
            "P3HRustPower",
            "P3HRustReset",
            "P3HRustClose",
            "P3HRustStateRestore",
            "kP3H_M68_READ",
            "kP3H_M68_WRITE_LO",
            "kP3H_M68_WRITE_CHR",
            "kP3H_M68_WRITE_NT1",
            "kP3H_M68_WRITE_NT2",
            "kP3H_M68_WRITE_MIR",
            "kP3H_M68_WRITE_ROM",
            "register_cells(init)",
            "FCEU_MemoryRand",
            "addSaveGameBuf",
            "CartBR",
            "CartBW",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3h_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker D (origH12): the 15 sachen iNES faces are
    /// Rust-backed.  src/boards/sachen.cpp keeps all 15 public Init symbols
    /// (plus the UNIF S74LS374NA face that maps to 243) as trampolines; the
    /// legacy statics and handlers are gone; the 14 MapperEntryRegister rows
    /// stay.
    #[test]
    fn orig_h12_boards_are_rust_backed() {
        let rel = "src/boards/sachen.cpp";
        let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
        let legacy = strip_cpp_comments(&text);
        let cases = [
            ("S74LS374N_Init", 150u32),
            ("S74LS374NA_Init", 243u32),
            ("S8259A_Init", 141u32),
            ("S8259B_Init", 138u32),
            ("S8259C_Init", 139u32),
            ("S8259D_Init", 137u32),
            ("SA0161M_Init", 146u32),
            ("SA72007_Init", 145u32),
            ("SA72008_Init", 133u32),
            ("SA009_Init", 160u32),
            ("SA0036_Init", 149u32),
            ("SA0037_Init", 148u32),
            ("TCU01_Init", 147u32),
            ("TCU02_Init", 136u32),
            ("TCA01_Init", 143u32),
        ];
        for (fname, board) in cases {
            let needle = format!("void {fname}(CartInfo *info)");
            let init = legacy
                .find(&needle)
                .unwrap_or_else(|| panic!("{fname} must still exist in sachen.cpp"));
            let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
            let body_end = legacy[body_start..]
                .find("\n}")
                .map(|i| body_start + i)
                .unwrap();
            let body = &legacy[body_start..body_end];
            assert!(
                body.contains(&format!("P3HRustInit(info, {board})")),
                "{fname} must be a P3HRustInit(info, {board}) trampoline: {body}"
            );
        }
        for forbidden in [
            "Sync",
            "AddExState",
            "StateRegs",
            "info->Power",
            "info->Reset",
            "GameStateRestore",
            "SetReadHandler",
            "SetWriteHandler",
            "WSync",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "{rel} still carries the legacy path (`{forbidden}`)"
            );
        }
        for board in [
            133u32, 136, 137, 138, 139, 141, 143, 145, 146, 147, 148, 149, 150, 160,
        ] {
            assert!(
                legacy.contains(&format!("MapperEntry{{{board},")),
                "{rel} must keep the MapperEntryRegister row for {board}"
            );
        }
        let bridge = read_code_lines("src/mapper_p3h_rust.cpp");
        for needle in [
            "P3HRustInit",
            "P3HRustPower",
            "P3HRustReset",
            "P3HRustClose",
            "P3HRustStateRestore",
            "kP3H_S74LS374N_READ",
            "kP3H_TCU02_READ",
            "kP3H_TCA01_READ",
            "kP3H_S74LS374N_WRITE",
            "kP3H_S74LS374NA_WRITE",
            "kP3H_S8259_WRITE",
            "kP3H_SA_WRITE",
            "kP3H_SAD_WRITE",
            "kP3H_TCU01_WRITE",
            "kP3H_TCU02_WRITE",
            "register_cells(init)",
            "CartBR",
            "board_has_reset",
            "board_has_restore",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3h_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker D: the handler-id constants in src/mapper_p3h_rust.cpp
    /// and in boards/h11.rs / boards/h12.rs are the same names and values.
    /// The C++ side is parsed from its `constexpr` lines; the two sets must
    /// match in both directions.
    #[test]
    fn the_p3h_handler_ids_match_across_languages() {
        let cpp = read_code_lines("src/mapper_p3h_rust.cpp");
        let mut cpp_ids: std::collections::BTreeMap<String, u32> =
            std::collections::BTreeMap::new();
        for line in cpp.lines() {
            let line = line.trim();
            if !line.starts_with("constexpr") {
                continue;
            }
            let Some(eq) = line.find('=') else { continue };
            let name = line[..eq]
                .split_whitespace()
                .nth(2)
                .unwrap_or("")
                .to_string();
            if !name.starts_with("kP3H_") {
                continue;
            }
            let tail = line[eq + 1..].trim().trim_end_matches(';').trim();
            let val: u32 = tail.parse().unwrap_or_else(|_| {
                panic!("bridge constant {name} value `{tail}` is not a number")
            });
            assert!(
                cpp_ids.insert(name.clone(), val).is_none(),
                "bridge declares {name} twice"
            );
        }
        assert!(
            cpp_ids.len() >= 17,
            "the guard must actually see the bridge constants (saw {})",
            cpp_ids.len()
        );

        let mut rust_ids: std::collections::BTreeMap<String, u32> =
            std::collections::BTreeMap::new();
        for rel in [
            "src/rust/crates/fceux11-mapper/src/boards/h11.rs",
            "src/rust/crates/fceux11-mapper/src/boards/h12.rs",
        ] {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            for line in text.lines() {
                let line = line.trim();
                if !line.starts_with("pub const kP3H_") {
                    continue;
                }
                let Some(eq) = line.find('=') else { continue };
                let name = line[..eq]
                    .split_whitespace()
                    .nth(2)
                    .unwrap_or("")
                    .trim_end_matches(':')
                    .to_string();
                let tail = line[eq + 1..].trim().trim_end_matches(';').trim();
                let val: u32 = tail.parse().unwrap_or_else(|_| {
                    panic!("{rel} constant {name} value `{tail}` is not a number")
                });
                assert!(
                    rust_ids.insert(name.clone(), val).is_none(),
                    "{rel} declares {name} twice"
                );
            }
        }
        assert_eq!(
            rust_ids, cpp_ids,
            "boards/h11.rs + h12.rs and mapper_p3h_rust.cpp must declare the same handler ids"
        );
    }


    /// P3 batch 3 worker C (origH06): UNIF-only KS7037 (633) / LH10 (634) are
    /// Rust-backed.  ks7037.cpp keeps both public Init symbols as trampolines
    /// (no MapperEntryRegister row exists for either UNIF-only name); the
    /// bridge keeps the shared write thunk, the cell registration and the
    /// FCEU_MemoryRand WRAM fill.
    #[test]
    fn orig_h06_boards_are_rust_backed() {
        let text = read_code_lines("src/boards/ks7037.cpp");
        let legacy = strip_cpp_comments(&text);
        for (sig, call) in [
            ("void UNLKS7037_Init(CartInfo *info)", "P3GRustInit(info, 633)"),
            ("void LH10_Init(CartInfo *info)", "P3GRustInit(info, 634)"),
        ] {
            assert!(legacy.contains(sig), "ks7037.cpp must keep {sig}");
            assert!(legacy.contains(call), "ks7037.cpp must forward to {call}");
        }
        for forbidden in [
            "Sync", "AddExState", "StateRegs", "info->Power", "info->Reset",
            "GameStateRestore", "SetReadHandler", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "ks7037.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        for needle in [
            "P3GRustInit",
            "P3GRustPower",
            "P3GRustClose",
            "P3GRustStateRestore",
            "kReads[]",
            "kWrites[]",
            "HANDLER_P3G_KS7037_WRITE",
            "register_cells(init)",
            "FCEU_MemoryRand",
            "apply_begin",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3g_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker C (origH07): iNES 257 (pec-586.cpp) is Rust-backed.
    /// The bridge keeps the two read thunks (including the 512K ReadHi), the
    /// PEC586Hack update and the prg_kb spec field.
    #[test]
    fn orig_h07_boards_are_rust_backed() {
        let text = read_code_lines("src/boards/pec-586.cpp");
        let legacy = strip_cpp_comments(&text);
        let sig = "void UNLPEC586Init(CartInfo *info)";
        assert!(legacy.contains(sig), "pec-586.cpp must keep {sig}");
        assert!(
            legacy.contains("P3GRustInit(info, 257)"),
            "pec-586.cpp must forward to P3GRustInit(info, 257)"
        );
        for forbidden in [
            "Sync", "AddExState", "StateRegs", "info->Power", "info->Reset",
            "GameStateRestore", "SetReadHandler", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "pec-586.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        for needle in [
            "HANDLER_P3G_PEC586_READ",
            "HANDLER_P3G_PEC586_READ_HI",
            "HANDLER_P3G_PEC586_WRITE",
            "PEC586Hack",
            "kPec586BrTbl",
            "spec.prg_kb",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3g_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker C (origH08): iNES 190 (190.cpp) is Rust-backed.  The
    /// MapperEntryRegister row and its cart class reference stay in the file;
    /// the three write windows route through the bridge.
    #[test]
    fn orig_h08_boards_are_rust_backed() {
        let text = read_code_lines("src/boards/190.cpp");
        let legacy = strip_cpp_comments(&text);
        let sig = "void Mapper190_Init(CartInfo *info)";
        assert!(legacy.contains(sig), "190.cpp must keep {sig}");
        assert!(
            legacy.contains("P3GRustInit(info, 190)"),
            "190.cpp must forward to P3GRustInit(info, 190)"
        );
        assert!(legacy.contains("MapperEntry{190, \"\", &Mapper190_Init"));
        assert!(legacy.contains("Mapper190Cart"));
        for forbidden in [
            "Sync", "AddExState", "StateRegs", "info->Power", "info->Reset",
            "GameStateRestore", "SetReadHandler", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "190.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        for needle in [
            "HANDLER_P3G_M190_WRITE89",
            "HANDLER_P3G_M190_WRITEAB",
            "HANDLER_P3G_M190_WRITECD",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3g_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker C (origH09): iNES 32 (32.cpp) is Rust-backed.  The
    /// MapperEntryRegister row and its cart class reference stay in the file;
    /// the four write windows route through the bridge.
    #[test]
    fn orig_h09_boards_are_rust_backed() {
        let text = read_code_lines("src/boards/32.cpp");
        let legacy = strip_cpp_comments(&text);
        let sig = "void Mapper32_Init(CartInfo *info)";
        assert!(legacy.contains(sig), "32.cpp must keep {sig}");
        assert!(
            legacy.contains("P3GRustInit(info, 32)"),
            "32.cpp must forward to P3GRustInit(info, 32)"
        );
        assert!(legacy.contains("MapperEntry{32, \"IREM G-101\", &Mapper32_Init"));
        assert!(legacy.contains("Mapper32Cart"));
        for forbidden in [
            "Sync", "AddExState", "StateRegs", "info->Power", "info->Reset",
            "GameStateRestore", "SetReadHandler", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "32.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        for needle in [
            "HANDLER_P3G_M32_WRITE0",
            "HANDLER_P3G_M32_WRITE1",
            "HANDLER_P3G_M32_WRITE2",
            "HANDLER_P3G_M32_WRITE3",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3g_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker C (origH10): iNES 186 (186.cpp) is Rust-backed.  The
    /// MapperEntryRegister row and its cart class reference stay in the file;
    /// the 186 read / SWRAM thunks live in the bridge.
    #[test]
    fn orig_h10_boards_are_rust_backed() {
        let text = read_code_lines("src/boards/186.cpp");
        let legacy = strip_cpp_comments(&text);
        let sig = "void Mapper186_Init(CartInfo *info)";
        assert!(legacy.contains(sig), "186.cpp must keep {sig}");
        assert!(
            legacy.contains("P3GRustInit(info, 186)"),
            "186.cpp must forward to P3GRustInit(info, 186)"
        );
        assert!(legacy.contains("MapperEntry{186, \"\", &Mapper186_Init"));
        assert!(legacy.contains("Mapper186Cart"));
        for forbidden in [
            "Sync", "AddExState", "StateRegs", "info->Power", "info->Reset",
            "GameStateRestore", "SetReadHandler", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "186.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        for needle in [
            "HANDLER_P3G_M186_READ",
            "HANDLER_P3G_M186_SWRAM_READ",
            "HANDLER_P3G_M186_WRITE",
            "HANDLER_P3G_M186_SWRAM_WRITE",
            "P3GRustM186SwramRead",
            "P3GRustM186SwramWrite",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3g_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker C: every handler-id constant is declared in the
    /// bridge as a local constexpr alias AND in exactly one Rust family module
    /// with the same name and value.  The pinned table is the frozen
    /// allocation for this bridge (reads 232..=235, writes 236..=246).
    #[test]
    fn p3g_handler_ids_match_between_the_bridge_and_the_rust_boards() {
        const EXPECTED: [(&str, u32); 15] = [
            ("HANDLER_P3G_PEC586_READ", 232),
            ("HANDLER_P3G_PEC586_READ_HI", 233),
            ("HANDLER_P3G_M186_READ", 234),
            ("HANDLER_P3G_M186_SWRAM_READ", 235),
            ("HANDLER_P3G_KS7037_WRITE", 236),
            ("HANDLER_P3G_PEC586_WRITE", 237),
            ("HANDLER_P3G_M190_WRITE89", 238),
            ("HANDLER_P3G_M190_WRITEAB", 239),
            ("HANDLER_P3G_M190_WRITECD", 240),
            ("HANDLER_P3G_M32_WRITE0", 241),
            ("HANDLER_P3G_M32_WRITE1", 242),
            ("HANDLER_P3G_M32_WRITE2", 243),
            ("HANDLER_P3G_M32_WRITE3", 244),
            ("HANDLER_P3G_M186_WRITE", 245),
            ("HANDLER_P3G_M186_SWRAM_WRITE", 246),
        ];
        let bridge = read_code_lines("src/mapper_p3g_rust.cpp");
        let cpp = local_constants(&bridge);
        let mut rust: std::collections::HashMap<String, u32> =
            std::collections::HashMap::new();
        for module in ["h06", "h07", "h08", "h09", "h10"] {
            let rel = format!("src/rust/crates/fceux11-mapper/src/boards/{module}.rs");
            let text = std::fs::read_to_string(repo_root().join(&rel))
                .unwrap_or_else(|e| panic!("{rel}: {e}"));
            let mut found = 0usize;
            for line in text.lines() {
                let line = line.trim();
                let rest = match line.strip_prefix("pub const HANDLER_P3G_") {
                    Some(r) => r,
                    None => continue,
                };
                let name = format!("HANDLER_P3G_{}", rest.split(':').next().unwrap().trim());
                let value: u32 = rest
                    .split('=')
                    .nth(1)
                    .unwrap_or_else(|| panic!("{rel}: {name} has no value"))
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .parse()
                    .unwrap_or_else(|e| panic!("{rel}: {name} value is not an integer: {e}"));
                assert!(
                    rust.insert(name.clone(), value).is_none(),
                    "{name} is declared twice in the Rust boards"
                );
                found += 1;
            }
            assert!(found > 0, "{rel} declares no HANDLER_P3G_ constant");
        }
        assert_eq!(
            rust.len(),
            EXPECTED.len(),
            "the Rust boards must declare exactly the {} frozen handler ids",
            EXPECTED.len()
        );
        for (name, value) in EXPECTED {
            assert_eq!(
                rust.get(name),
                Some(&value),
                "{name} must be {value} in the Rust boards"
            );
            let cpp_value = cpp
                .get(name)
                .unwrap_or_else(|| panic!("mapper_p3g_rust.cpp lacks local constant {name}"));
            assert_eq!(
                cpp_value.parse::<u32>().unwrap_or_else(|_| panic!("{name} value {cpp_value:?} is not an integer")),
                value,
                "{name} in mapper_p3g_rust.cpp must be {value}"
            );
        }
    }

    /// P3 batch 3 worker B (origH02): iNES 35 (sc-127.cpp) and UNIF
    /// SSS-NROM-256 (famicombox.cpp, board code 631) are Rust-backed.  Each
    /// legacy board file is a trampoline only, and the bridge keeps every
    /// handler table entry, the cell registration, the read thunks and the
    /// WRAM fill replay.
    #[test]
    fn orig_h02_boards_are_rust_backed() {
        let cases = [
            ("src/boards/sc-127.cpp", "void UNLSC127_Init(CartInfo *info)", "P3FRustInit(info, 35)"),
            ("src/boards/famicombox.cpp", "void SSSNROM_Init(CartInfo *info)", "P3FRustInit(info, 631)"),
        ];
        for (rel, sig, call) in cases {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            let legacy = strip_cpp_comments(&text);
            assert!(
                legacy.contains(sig),
                "{rel} must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "{rel} must forward to {call}"
            );
            for forbidden in [
                "Sync",
                "AddExState",
                "StateRegs",
                "info->Power",
                "info->Reset",
                "GameStateRestore",
                "SetReadHandler",
                "SetWriteHandler",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        // The iNES entry keeps its registry row; the UNIF-only board never
        // had one.
        let sc127 = strip_cpp_comments(&read_code_lines("src/boards/sc-127.cpp"));
        assert!(sc127.contains("MapperEntry{35, \"Wario Land 2\", &UNLSC127_Init"));
        let famicombox = strip_cpp_comments(&read_code_lines("src/boards/famicombox.cpp"));
        assert!(!famicombox.contains("MapperEntry"));

        let bridge = read_code_lines("src/mapper_p3f_rust.cpp");
        for needle in [
            "P3FRustInit",
            "P3FRustPower",
            "P3FRustReset",
            "P3FRustClose",
            "P3FRustStateRestore",
            "P3F_SC127_WRITE",
            "P3F_SSSNROM_WRITE",
            "P3F_SC127_PROT_READ",
            "P3F_SSSNROM_READ",
            "register_cells(init)",
            "FCEU_MemoryRand",
            "addSaveGameBuf",
            "board_has_reset",
            "board_has_hb",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3f_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker B (origH03): iNES 15 (15.cpp) and UNIF EDU2000
    /// (edu2000.cpp, board code 632) are Rust-backed.
    #[test]
    fn orig_h03_boards_are_rust_backed() {
        let cases = [
            ("src/boards/15.cpp", "void Mapper15_Init(CartInfo *info)", "P3FRustInit(info, 15)"),
            ("src/boards/edu2000.cpp", "void UNLEDU2000_Init(CartInfo *info)", "P3FRustInit(info, 632)"),
        ];
        for (rel, sig, call) in cases {
            let text = std::fs::read_to_string(repo_root().join(rel)).unwrap();
            let legacy = strip_cpp_comments(&text);
            assert!(
                legacy.contains(sig),
                "{rel} must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "{rel} must forward to {call}"
            );
            for forbidden in [
                "Sync",
                "AddExState",
                "StateRegs",
                "info->Power",
                "info->Reset",
                "GameStateRestore",
                "SetReadHandler",
                "SetWriteHandler",
            ] {
                assert!(
                    !legacy.contains(forbidden),
                    "{rel} still carries the legacy path (`{forbidden}`)"
                );
            }
        }
        let m15 = strip_cpp_comments(&read_code_lines("src/boards/15.cpp"));
        assert!(m15.contains("MapperEntry{15, \"100-in-1\", &Mapper15_Init"));
        let edu = strip_cpp_comments(&read_code_lines("src/boards/edu2000.cpp"));
        assert!(!edu.contains("MapperEntry"));

        let bridge = read_code_lines("src/mapper_p3f_rust.cpp");
        for needle in [
            "P3F_M15_WRITE",
            "P3F_EDU2000_WRITE",
            "board_has_reset",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3f_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker B (origH04): iNES 162 / 163 / 164 (164.cpp) are
    /// Rust-backed; UNIF FS304 shares UNLFS304_Init with mapper 162.
    #[test]
    fn orig_h04_boards_are_rust_backed() {
        let text = std::fs::read_to_string(repo_root().join("src/boards/164.cpp")).unwrap();
        let legacy = strip_cpp_comments(&text);
        for (sig, call) in [
            ("void UNLFS304_Init(CartInfo *info)", "P3FRustInit(info, 162)"),
            ("void Mapper163_Init(CartInfo *info)", "P3FRustInit(info, 163)"),
            ("void Mapper164_Init(CartInfo *info)", "P3FRustInit(info, 164)"),
        ] {
            assert!(
                legacy.contains(sig),
                "164.cpp must keep the public Init signature {sig}"
            );
            assert!(
                legacy.contains(call),
                "164.cpp must forward {sig} to {call}"
            );
        }
        for forbidden in [
            "Sync",
            "WSync",
            "AddExState",
            "StateRegs",
            "info->Power",
            "info->Reset",
            "GameStateRestore",
            "SetReadHandler",
            "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "164.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(legacy.contains("MapperEntry{162, \"\", &UNLFS304_Init"));
        assert!(legacy.contains("MapperEntry{163, \"\", &Mapper163_Init"));
        assert!(legacy.contains("MapperEntry{164, \"\", &Mapper164_Init"));

        let bridge = read_code_lines("src/mapper_p3f_rust.cpp");
        for needle in [
            "P3F_FS304_WRITE",
            "P3F_M163_WRITE",
            "P3F_M164_WRITE",
            "P3F_M163_READ",
            "board_has_hb",
            "scanline_ref",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3f_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 worker B (origH05): iNES 112 (112.cpp) is Rust-backed.
    #[test]
    fn orig_h05_boards_are_rust_backed() {
        let text = std::fs::read_to_string(repo_root().join("src/boards/112.cpp")).unwrap();
        let legacy = strip_cpp_comments(&text);
        assert!(
            legacy.contains("void Mapper112_Init(CartInfo *info)"),
            "112.cpp must keep the public Init signature"
        );
        assert!(
            legacy.contains("P3FRustInit(info, 112)"),
            "112.cpp must forward to P3FRustInit(info, 112)"
        );
        for forbidden in [
            "Sync",
            "AddExState",
            "StateRegs",
            "info->Power",
            "info->Reset",
            "GameStateRestore",
            "SetReadHandler",
            "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "112.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(legacy.contains("MapperEntry{112, \"ASDER/NTDEC BOARD\", &Mapper112_Init"));

        let bridge = read_code_lines("src/mapper_p3f_rust.cpp");
        for needle in [
            "P3F_M112_WRITE",
            "register_cells(init)",
            "board_has_battery_save",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3f_rust.cpp must contain `{needle}`"
            );
        }
    }


    /// P3 batch 2 worker C (origF19): iNES 181 / 185 and UNIF 13in1JY110 are
    /// Rust-backed.
    ///
    /// 185.cpp must be a trampoline only: Mapper181_Init / Mapper185_Init
    /// forward to F19RustInit(info, 181/185) and the legacy statics and
    /// handlers are gone; the MapperEntryRegister rows stay.  bmc13in1jy110.cpp
    /// must forward to F19RustInit(info, 609) with its legacy state gone.  The
    /// bridge must keep the handler id 210 write thunk, the dummy-CHR begin
    /// plan and the cell registration.
    #[test]
    fn mapper181_185_and_13in1_are_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/185.cpp"));
        for (fname, board) in [("Mapper181_Init", 181u32), ("Mapper185_Init", 185u32)] {
            let needle = format!("void {fname}(CartInfo *info)");
            let init = legacy
                .find(&needle)
                .unwrap_or_else(|| panic!("{fname} must still exist in 185.cpp"));
            let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
            let body_end = legacy[body_start..]
                .find("\n}")
                .map(|i| body_start + i)
                .unwrap();
            let body = &legacy[body_start..body_end];
            assert!(
                body.contains(&format!("F19RustInit(info, {board})")),
                "{fname} must be an F19RustInit(info, {board}) trampoline: {body}"
            );
        }
        for forbidden in [
            "DummyCHR", "datareg", "Sync181", "Sync185", "MWrite", "MPower",
            "MClose", "MRestore", "StateRegs", "AddExState",
            "SetupCartCHRMapping", "FCEU_gmalloc", "info->Power", "info->Close",
            "GameStateRestore",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "185.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(legacy.contains("MapperEntry{181, \"\", &Mapper181_Init"));
        assert!(legacy.contains("MapperEntry{185, \"\", &Mapper185_Init"));
        assert!(legacy.contains("Mapper181Cart"));
        assert!(legacy.contains("Mapper185Cart"));

        let legacy =
            strip_cpp_comments(&read_code_lines("src/boards/bmc13in1jy110.cpp"));
        let init = legacy
            .find("void BMC13in1JY110_Init(CartInfo *info)")
            .expect("BMC13in1JY110_Init must still exist in bmc13in1jy110.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F19RustInit(info, 609)"),
            "BMC13in1JY110_Init must be an F19RustInit(info, 609) trampoline: {body}"
        );
        for forbidden in [
            "bank_mode", "bank_value", "prgb", "StateRegs", "AddExState",
            "GameStateRestore", "info->Power", "BMC13in1JY110Write",
            "BMC13in1JY110Power",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "bmc13in1jy110.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F19RustInit",
            "F19RustPower",
            "F19RustStateRestore",
            "F19RustClose",
            "FCEUX11_MAPPER_HANDLER_P3_F19_WRITE",
            "register_cells(init)",
            "apply_begin",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF20): iNES 77 and UNIF Ghostbusters63in1 are
    /// Rust-backed.
    ///
    /// 77.cpp must be a trampoline only (Mapper77_Init forwards to
    /// F20RustInit(info, 77)); the legacy CHRRAM buffer, Sync, M77 handlers and
    /// state registration are gone while the MapperEntryRegister row stays.
    /// ghostbusters63in1.cpp must forward BMCGhostbusters63in1_Init to
    /// F20RustInit(info, 610) with its legacy statics and handlers gone.  The
    /// bridge keeps the handler id 211/212/213 thunks, the init-phase mapping
    /// plan and the cell registration.
    #[test]
    fn mapper77_and_ghostbusters63in1_are_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/77.cpp"));
        let needle = "void Mapper77_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("Mapper77_Init must still exist in 77.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F20RustInit(info, 77)"),
            "Mapper77_Init must be an F20RustInit(info, 77) trampoline: {body}"
        );
        for forbidden in [
            "CHRRAM", "latche", "CHRRAMSIZE", "Sync", "M77Write", "M77Power",
            "M77Close", "StateRestore", "StateRegs", "AddExState",
            "SetupCartCHRMapping", "FCEU_gmalloc", "info->Power", "info->Close",
            "GameStateRestore",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "77.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(legacy.contains("MapperEntry{77, \"IREM LROG017\", &Mapper77_Init"));
        assert!(legacy.contains("Mapper77Cart"));

        let legacy =
            strip_cpp_comments(&read_code_lines("src/boards/ghostbusters63in1.cpp"));
        let needle = "void BMCGhostbusters63in1_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("BMCGhostbusters63in1_Init must still exist in ghostbusters63in1.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F20RustInit(info, 610)"),
            "BMCGhostbusters63in1_Init must be an F20RustInit(info, 610) trampoline: {body}"
        );
        for forbidden in [
            "CHRROM", "CHRROMSIZE", "banks", "reg[", "Sync", "StateRestore",
            "StateRegs", "AddExState", "SetupCartPRGMapping", "FCEU_gmalloc",
            "info->Reset", "info->Power", "info->Close", "GameStateRestore",
            "BMCGhostbusters63in1Write", "BMCGhostbusters63in1Read",
            "BMCGhostbusters63in1Power", "BMCGhostbusters63in1Reset",
            "BMCGhostbusters63in1Close",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "ghostbusters63in1.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F20RustInit",
            "F20RustPower",
            "F20RustReset",
            "F20RustClose",
            "F20RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE",
            "FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ",
            "register_cells(init)",
            "apply_begin",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF21): iNES 103 and UNIF KS7030 are Rust-backed.
    ///
    /// 103.cpp must be a trampoline only (Mapper103_Init forwards to
    /// F21RustInit(info, 103)); the legacy WRAM buffer, Sync and seven handler
    /// functions are gone while the MapperEntryRegister row stays.
    /// ks7030.cpp must forward UNLKS7030_Init to F21RustInit(info, 611) with its
    /// legacy statics and handlers gone.  The bridge keeps the eleven handler
    /// thunks (214..=224), the WRAM-cell RAM handlers, the init-phase mapping
    /// plan and the cell registration.
    #[test]
    fn mapper103_and_ks7030_are_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/103.cpp"));
        let needle = "void Mapper103_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("Mapper103_Init must still exist in 103.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F21RustInit(info, 103)"),
            "Mapper103_Init must be an F21RustInit(info, 103) trampoline: {body}"
        );
        for forbidden in [
            "WRAM", "reg0", "reg1", "reg2", "Sync", "M103RamWrite0",
            "M103RamWrite1", "M103Write0", "M103Write1", "M103Write2",
            "M103Power", "M103Close", "StateRestore", "StateRegs", "AddExState",
            "SetupCartPRGMapping", "FCEU_gmalloc", "info->Power", "info->Close",
            "GameStateRestore",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "103.cpp still carries the legacy path (`{forbidden}`)"
            );
        }
        assert!(legacy.contains("MapperEntry{103, \"FDS DOKIDOKI FULL\", &Mapper103_Init"));
        assert!(legacy.contains("Mapper103Cart"));

        let legacy = strip_cpp_comments(&read_code_lines("src/boards/ks7030.cpp"));
        let needle = "void UNLKS7030_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("UNLKS7030_Init must still exist in ks7030.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F21RustInit(info, 611)"),
            "UNLKS7030_Init must be an F21RustInit(info, 611) trampoline: {body}"
        );
        for forbidden in [
            "WRAM", "reg0", "reg1", "Sync", "UNLKS7030RamWrite0",
            "UNLKS7030RamWrite1", "UNLKS7030RamRead0", "UNLKS7030RamRead1",
            "UNLKS7030Write0", "UNLKS7030Write1", "UNLKS7030Power",
            "UNLKS7030Close", "StateRestore", "StateRegs", "AddExState",
            "FCEU_gmalloc", "info->Power", "info->Close", "GameStateRestore",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "ks7030.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F21RustInit",
            "F21RustPower",
            "F21RustClose",
            "F21RustStateRestore",
            "FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0",
            "FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1",
            "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0",
            "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1",
            "FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0",
            "FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1",
            "register_cells(init)",
            "apply_begin",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF43): UNIF RT-01 (board code 612) is
    /// Rust-backed.  rt-01.cpp must be a trampoline only (UNLRT01_Init
    /// forwards to F43RustInit(info, 612)); the legacy read handler and Power
    /// are gone.  The bridge keeps the weak-bits read thunk (handler 227) and
    /// the power phase thunk.
    #[test]
    fn unlrt01_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/rt-01.cpp"));
        let needle = "void UNLRT01_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("UNLRT01_Init must still exist in rt-01.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F43RustInit(info, 612)"),
            "UNLRT01_Init must be an F43RustInit(info, 612) trampoline: {body}"
        );
        for forbidden in [
            "UNLRT01Read", "UNLRT01Power", "xoroshiro128plus_next",
            "SetReadHandler", "setprg16", "setchr2", "info->Power",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "rt-01.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F43RustInit",
            "F43RustPower",
            "F43WeakRead",
            "FCEUX11_MAPPER_HANDLER_P3_F43_READ",
            "xoroshiro128plus_next",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF44): UNIF DREAMTECH01 (board code 613) is
    /// Rust-backed.  dream.cpp must be a trampoline only (DreamTech01_Init
    /// forwards to F44RustInit(info, 613)); the legacy latch, Sync, write
    /// handler and Restore hook are gone.  The bridge keeps the single write
    /// thunk (handler 228), the cell registration and the phase thunks.
    #[test]
    fn dreamtech01_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/dream.cpp"));
        let needle = "void DreamTech01_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("DreamTech01_Init must still exist in dream.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F44RustInit(info, 613)"),
            "DreamTech01_Init must be an F44RustInit(info, 613) trampoline: {body}"
        );
        for forbidden in [
            "latche", "Sync", "DREAMWrite", "DREAMPower", "Restore",
            "setprg16", "setchr8", "SetReadHandler", "SetWriteHandler",
            "AddExState", "GameStateRestore", "info->Power", "FCEU_gmalloc",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "dream.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F44RustInit",
            "F44RustPower",
            "F44RustStateRestore",
            "F44Write",
            "FCEUX11_MAPPER_HANDLER_P3_F44_WRITE",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF45): UNIF NovelDiamond9999999in1 (board code
    /// 614) is Rust-backed.  novel.cpp must be a trampoline only
    /// (Novel_Init forwards to F45RustInit(info, 614)); the legacy latch,
    /// DoNovel, write handler and Restore hook are gone.  The bridge keeps the
    /// single write thunk (handler 229), the cell registration and the phase
    /// thunks.
    #[test]
    fn noveldiamond_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/novel.cpp"));
        let needle = "void Novel_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("Novel_Init must still exist in novel.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F45RustInit(info, 614)"),
            "Novel_Init must be an F45RustInit(info, 614) trampoline: {body}"
        );
        for forbidden in [
            "latch", "DoNovel", "NovelWrite", "NovelReset", "NovelRestore",
            "setprg32", "setchr8", "SetReadHandler", "SetWriteHandler",
            "AddExState", "GameStateRestore", "info->Power", "SetWriteHandler",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "novel.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F45RustInit",
            "F45RustPower",
            "F45RustStateRestore",
            "F45Write",
            "FCEUX11_MAPPER_HANDLER_P3_F45_WRITE",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF46): UNIF MARIO1-MALEE2 (board code 615) is
    /// Rust-backed.  malee.cpp must be a trampoline only (MALEE_Init forwards
    /// to F46RustInit(info, 615)); the legacy power body, cell fill and Init
    /// mapping are gone.  The bridge keeps the cell registration, the
    /// FCEU_MemoryRand replay and the phase thunks (no board write thunk).
    #[test]
    fn malee_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/malee.cpp"));
        let needle = "void MALEE_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("MALEE_Init must still exist in malee.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F46RustInit(info, 615)"),
            "MALEE_Init must be an F46RustInit(info, 615) trampoline: {body}"
        );
        for forbidden in [
            "setprg2r", "setprg32", "setchr8", "SetReadHandler",
            "SetWriteHandler", "AddExState", "FCEU_MemoryRand",
            "SetupCartPRGMapping", "info->Power", "CartBR", "CartBW", "WRAM",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "malee.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F46RustInit",
            "F46RustPower",
            "FCEU_MemoryRand",
            "register_cells(init)",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 2 worker C (origF49): UNIF SB-2000 (board code 616) is
    /// Rust-backed.  sb-2000.cpp must be a trampoline only (UNLSB2000_Init
    /// forwards to F49RustInit(info, 616)); the legacy register file, Sync,
    /// handlers, battery save hook and phase hooks are gone.  The bridge keeps
    /// the read/write thunks (handlers 230 / 231), the cell registration, the
    /// FCEU_MemoryRand replay, the battery save buffer and the phase thunks.
    #[test]
    fn sb2000_is_rust_backed() {
        let legacy = strip_cpp_comments(&read_code_lines("src/boards/sb-2000.cpp"));
        let needle = "void UNLSB2000_Init(CartInfo *info)";
        let init = legacy
            .find(needle)
            .expect("UNLSB2000_Init must still exist in sb-2000.cpp");
        let body_start = legacy[init..].find('{').map(|i| init + i).unwrap();
        let body_end = legacy[body_start..]
            .find("\n}")
            .map(|i| body_start + i)
            .unwrap();
        let body = &legacy[body_start..body_end];
        assert!(
            body.contains("F49RustInit(info, 616)"),
            "UNLSB2000_Init must be an F49RustInit(info, 616) trampoline: {body}"
        );
        for forbidden in [
            "preg", "IRQ", "gmalloc", "setprg", "setchr8", "SetReadHandler",
            "SetWriteHandler", "AddExState", "SetupCartPRGMapping",
            "addSaveGameBuf", "X6502_IRQEnd", "FCEU_printf", "info->Reset",
            "info->Power", "info->Close", "GameStateRestore", "g_bus",
        ] {
            assert!(
                !legacy.contains(forbidden),
                "sb-2000.cpp still carries the legacy path (`{forbidden}`)"
            );
        }

        let bridge = read_code_lines("src/mapper_p3c_rust.cpp");
        for needle in [
            "F49RustInit",
            "F49RustPower",
            "F49RustReset",
            "F49RustClose",
            "F49RustStateRestore",
            "F49Read",
            "F49Write",
            "FCEUX11_MAPPER_HANDLER_P3_F49_READ",
            "FCEUX11_MAPPER_HANDLER_P3_F49_WRITE",
            "FCEU_MemoryRand",
            "addSaveGameBuf",
            "X6502_IRQEnd",
        ] {
            assert!(
                bridge.contains(needle),
                "mapper_p3c_rust.cpp must contain `{needle}`"
            );
        }
    }

    /// P3 batch 3 (D1): a handler id only has to be unique inside one bridge
    /// table.
    ///
    /// `mapper_rust_exec.cpp` resolves `aux` through the ACTIVE bridge's
    /// `Env.reads` / `Env.writes` (`find_read` / `find_write`); the read and
    /// write tables are separate id spaces, and an id a table does not know is
    /// a hard error that fails the load.  Two bridges may therefore reuse the
    /// same number -- which is what unblocks the remaining 43 families (their
    /// files demand ~274 ids while only 232..255 are still free).
    ///
    /// What must never happen: a duplicate id inside one table, or a table
    /// entry that shadows an engine-reserved id (0 = CartBR / CartBW, and
    /// 22 = ANull for reads).
    #[test]
    fn every_bridge_handler_table_has_unique_non_reserved_ids() {
        let root = repo_root();
        let header = std::fs::read_to_string(root.join("src/rust/fceux11_rust.h"))
            .expect("the generated header must exist -- build the root crate first");

        let mut defines: std::collections::HashMap<String, u32> =
            std::collections::HashMap::new();
        for line in header.lines() {
            let line = line.trim();
            if !line.starts_with("#define FCEUX11_MAPPER_HANDLER_") {
                continue;
            }
            let rest = &line["#define FCEUX11_MAPPER_HANDLER_".len()..];
            let mut it = rest.split_whitespace();
            let name = match it.next() {
                Some(n) => n,
                None => continue,
            };
            let value = match it.next() {
                Some(v) => v,
                None => continue,
            };
            let value: u32 = match value.parse() {
                Ok(v) => v,
                Err(_) => continue,
            };
            defines.insert(format!("FCEUX11_MAPPER_HANDLER_{name}"), value);
        }
        assert!(
            defines.len() >= 100,
            "the generated header must carry the handler defines (found {})",
            defines.len()
        );

        let mut files = cpp_files_containing("ReadHandlerEntry kReads[]");
        files.extend(cpp_files_containing("WriteHandlerEntry kWrites[]"));
        files.sort();
        files.dedup();

        let mut tables = 0usize;
        let mut entries = 0usize;
        for rel in &files {
            let code = read_code_lines(rel);
            let locals = local_constants(&code);
            for (marker, direction) in [
                ("ReadHandlerEntry kReads[]", "read"),
                ("WriteHandlerEntry kWrites[]", "write"),
            ] {
                let body = match array_initializer(&code, marker) {
                    Some(b) => b,
                    None => continue,
                };
                let mut seen: std::collections::HashMap<u32, String> =
                    std::collections::HashMap::new();
                for (id_expr, thunk) in initializer_entries(&body) {
                    let id = match resolve_id(&id_expr, &defines, &locals, 0) {
                        Some(v) => v,
                        None => panic!(
                            "{rel}: `{id_expr}` is not a handler macro, a local constant or a number"
                        ),
                    };
                    assert!(
                        id <= 255,
                        "{rel} {direction} table: handler id {id} does not fit the u8 aux field"
                    );
                    assert!(
                        id != 0,
                        "{rel} {direction} table: id 0 is the engine's CartBR/CartBW -- a table entry would be shadowed"
                    );
                    if direction == "read" {
                        assert!(
                            id != 22,
                            "{rel} read table: id 22 is the engine's ANull -- a table entry would be shadowed"
                        );
                    }
                    if let Some(prev) = seen.insert(id, thunk.clone()) {
                        panic!(
                            "{rel} {direction} table declares handler id {id} twice ({prev} and {thunk})"
                        );
                    }
                    entries += 1;
                }
                tables += 1;
            }
        }
        assert!(
            tables >= 12,
            "the guard must actually see the bridge tables (saw {tables})"
        );
        assert!(
            entries >= 60,
            "the guard must actually see the table entries (saw {entries})"
        );
    }

    /// The balanced `{ ... }` that follows `marker`, without the outer braces.
    fn array_initializer(code: &str, marker: &str) -> Option<String> {
        let start = code.find(marker)?;
        let open = start + code[start..].find('{')?;
        let bytes = code.as_bytes();
        let mut depth = 0usize;
        for (i, b) in bytes.iter().enumerate().skip(open) {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(code[open + 1..i].to_string());
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Every `{ id, thunk }` group inside an array-initializer body.
    fn initializer_entries(body: &str) -> Vec<(String, String)> {
        let bytes = body.as_bytes();
        let mut out = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] != b'{' {
                i += 1;
                continue;
            }
            let mut depth = 0usize;
            let mut end = None;
            for (j, b) in bytes.iter().enumerate().skip(i) {
                match b {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let e = match end {
                Some(e) => e,
                None => break,
            };
            let inner = &body[i + 1..e];
            let mut it = inner.splitn(2, ',');
            if let (Some(a), Some(b)) = (it.next(), it.next()) {
                let a = a.trim().to_string();
                let b = b.trim().to_string();
                if !a.is_empty() && !b.is_empty() {
                    out.push((a, b));
                }
            }
            i = e + 1;
        }
        out
    }


    /// `constexpr` / `const` integer aliases a bridge file declares itself,
    /// e.g. the latch bridge's `kLatchWriteHandlerId`.
    fn local_constants(code: &str) -> std::collections::HashMap<String, String> {
        let mut out = std::collections::HashMap::new();
        for line in code.lines() {
            let line = line.trim();
            if !(line.starts_with("constexpr")
                || line.starts_with("static const")
                || line.starts_with("const "))
            {
                continue;
            }
            let eq = match line.find('=') {
                Some(i) => i,
                None => continue,
            };
            let head = line[..eq].trim();
            let tail = line[eq + 1..].trim().trim_end_matches(';').trim();
            let name = match head.split_whitespace().last() {
                Some(n) => n,
                None => continue,
            };
            if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            out.insert(name.to_string(), tail.to_string());
        }
        out
    }

    /// Resolve a table entry's id expression: a number, a generated-header
    /// macro, a local constant, or a `static_cast<...>(...)` around one.
    fn resolve_id(
        expr: &str,
        defines: &std::collections::HashMap<String, u32>,
        locals: &std::collections::HashMap<String, String>,
        depth: usize,
    ) -> Option<u32> {
        if depth > 6 {
            return None;
        }
        let mut e = expr.trim();
        if e.starts_with("static_cast<") {
            if let Some(open) = e.find('(') {
                if e.ends_with(')') {
                    e = e[open + 1..e.len() - 1].trim();
                }
            }
        }
        if let Ok(v) = e.parse::<u32>() {
            return Some(v);
        }
        if let Some(v) = defines.get(e) {
            return Some(*v);
        }
        if let Some(inner) = locals.get(e) {
            return resolve_id(inner, defines, locals, depth + 1);
        }
        None
    }

}
