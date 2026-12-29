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
                "src/mapper_p3c_rust.cpp".to_string(),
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
            "src/mapper_p3c_rust.cpp",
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
}
