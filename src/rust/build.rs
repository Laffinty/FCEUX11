use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    let crate_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let cbindgen = find_cbindgen();
    let config = format!("{}/cbindgen.toml", crate_dir);

    // Generate utils header
    let utils_out = format!("{}/target/fceux11_rust_utils.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-utils",
            "--config",
            &config,
            "--output",
            &utils_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for utils");
    assert!(status.success(), "cbindgen for utils failed");

    // Generate media header
    let media_out = format!("{}/target/fceux11_rust_media.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-media",
            "--config",
            &config,
            "--output",
            &media_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for media");
    assert!(status.success(), "cbindgen for media failed");

    // Generate formats header
    let formats_out = format!("{}/target/fceux11_rust_formats.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-formats",
            "--config",
            &config,
            "--output",
            &formats_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for formats");
    assert!(status.success(), "cbindgen for formats failed");

    // Generate debug header
    let debug_out = format!("{}/target/fceux11_rust_debug.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-debug",
            "--config",
            &config,
            "--output",
            &debug_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for debug");
    assert!(status.success(), "cbindgen for debug failed");

    // Generate lua header
    let lua_out = format!("{}/target/fceux11_rust_lua.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-lua",
            "--config",
            &config,
            "--output",
            &lua_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for lua");
    assert!(status.success(), "cbindgen for lua failed");

    // Generate core header
    let core_out = format!("{}/target/fceux11_rust_core.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-core",
            "--config",
            &config,
            "--output",
            &core_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for core");
    assert!(status.success(), "cbindgen for core failed");

    // Generate mapper header (P0: one probe export)
    let mapper_out = format!("{}/target/fceux11_rust_mapper.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "fceux11-mapper",
            "--config",
            &config,
            "--output",
            &mapper_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for mapper");
    assert!(status.success(), "cbindgen for mapper failed");

    // Generate f11qa header (P1 scaffold; exports nothing yet)
    let f11qa_out = format!("{}/target/fceux11_rust_f11qa.h", crate_dir);
    let status = Command::new(&cbindgen)
        .args([
            "--crate",
            "f11qa",
            "--config",
            &config,
            "--output",
            &f11qa_out,
        ])
        .current_dir(&crate_dir)
        .status()
        .expect("Failed to run cbindgen for f11qa");
    assert!(status.success(), "cbindgen for f11qa failed");

    // Merge into final header
    merge_headers(
        &crate_dir,
        &utils_out,
        &media_out,
        &formats_out,
        &debug_out,
        &lua_out,
        &core_out,
        &mapper_out,
        &f11qa_out,
    );

    // Tell cargo to rerun if sources change
    println!("cargo:rerun-if-changed=cbindgen.toml");
    println!("cargo:rerun-if-changed=crates/fceux11-utils/src");
    println!("cargo:rerun-if-changed=crates/fceux11-media/src");
    println!("cargo:rerun-if-changed=crates/fceux11-formats/src");
    println!("cargo:rerun-if-changed=crates/fceux11-debug/src");
    println!("cargo:rerun-if-changed=crates/fceux11-lua/src");
    println!("cargo:rerun-if-changed=crates/fceux11-core/src");
    println!("cargo:rerun-if-changed=crates/fceux11-mapper/src");
    println!("cargo:rerun-if-changed=crates/f11qa/src");
    println!("cargo:rerun-if-changed=crates/gba-core/src");
    // The GBA ABI below is hand-written from the root crate's sources, so this
    // build script has to re-run when those change or the merged header goes
    // stale. It was missing from this list, which is why adding five audio
    // exports recompiled the library and left fceux11_rust.h untouched -- a
    // library the C++ side could link but not call. `src/gba` rather than
    // `src/lib.rs`, because it is the module tree that holds the exports.
    println!("cargo:rerun-if-changed=src/gba");
}

fn find_cbindgen() -> String {
    // Try CARGO directory first
    if let Ok(cargo) = env::var("CARGO") {
        let cargo_path = Path::new(&cargo);
        if let Some(bin_dir) = cargo_path.parent() {
            let candidate = bin_dir.join("cbindgen.exe");
            if candidate.exists() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    // Fallback: try PATH
    if let Ok(path_var) = env::var("PATH") {
        for dir in path_var.split(';') {
            let candidate = Path::new(dir).join("cbindgen.exe");
            if candidate.exists() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    panic!("cbindgen.exe not found. Install with: cargo install cbindgen");
}

fn merge_headers(
    crate_dir: &str,
    utils_path: &str,
    media_path: &str,
    formats_path: &str,
    debug_path: &str,
    lua_path: &str,
    core_path: &str,
    mapper_path: &str,
    f11qa_path: &str,
) {
    let mut output = String::new();
    output.push_str("/* Auto-generated by cbindgen. Do not edit. */\n\n");
    output.push_str("#ifndef FCEUX11_RUST_H\n");
    output.push_str("#define FCEUX11_RUST_H\n\n");
    output.push_str("#include <stdbool.h>\n");
    output.push_str("#include <stdint.h>\n\n");
    output.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n");
    output.push_str("/* === v0.2.13 Slice types (manually appended) === */\n");
    output.push_str("typedef struct FceuSlice {\n");
    output.push_str("  const uint8_t *ptr;\n");
    output.push_str("  size_t len;\n");
    output.push_str("} FceuSlice;\n\n");
    output.push_str("typedef struct FceuSliceMut {\n");
    output.push_str("  uint8_t *ptr;\n");
    output.push_str("  size_t len;\n");
    output.push_str("} FceuSliceMut;\n\n");

    let utils_body = extract_body(&fs::read_to_string(utils_path).unwrap());
    let media_body = extract_body(&fs::read_to_string(media_path).unwrap());
    let formats_body = extract_body(&fs::read_to_string(formats_path).unwrap());
    let debug_body = extract_body(&fs::read_to_string(debug_path).unwrap());
    let lua_body = extract_body(&fs::read_to_string(lua_path).unwrap());
    let core_body = extract_body(&fs::read_to_string(core_path).unwrap());
    let mapper_body = extract_body(&fs::read_to_string(mapper_path).unwrap());
    let f11qa_body = extract_body(&fs::read_to_string(f11qa_path).unwrap());

    output.push_str(&utils_body);
    if !utils_body.is_empty() && !media_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&media_body);
    if !media_body.is_empty() && !formats_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&formats_body);
    if !formats_body.is_empty() && !debug_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&debug_body);
    if !debug_body.is_empty() && !lua_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&lua_body);
    if !lua_body.is_empty() && !core_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&core_body);
    if !core_body.is_empty() && !mapper_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&mapper_body);

    // mapper Rust P1: the op kinds, the handler ids and the plan capacity must
    // be visible to the C++ executor.  cbindgen DOES emit Rust `const` items as
    // `#define`, but `extract_body` strips every `#define` (it exists to drop
    // the per-crate header guards, and matches the prefix blindly), so they
    // cannot come from the per-crate header.  They are written here by hand,
    // and `the_mapper_constants_reach_the_generated_header` (plan.rs) is what
    // keeps this list and `plan.rs` from drifting apart.
    //
    // The names are prefixed because the merged header is shared by eight
    // crates; the per-crate constants (WRAM_SIZE, STATE_LEN, ...) stay out of
    // it for the same reason.
    output.push_str("\n/* === mapper C ABI constants (see crates/fceux11-mapper/src/plan.rs) === */\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG8 1\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG8R 2\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG16 3\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG32 4\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR1 5\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR4 6\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR8 7\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETMIRROR 8\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETMIRRORW 9\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETNTAMEM 10\n");
    output.push_str("#define FCEUX11_MAPPER_OP_INSTALL_READ 11\n");
    output.push_str("#define FCEUX11_MAPPER_OP_INSTALL_WRITE 12\n");
    output.push_str("#define FCEUX11_MAPPER_OP_CHEAT_RAM 13\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR8R 14\n");
    // addrlatch P1-e (D5): the CHR write-protection switch mapper 227 needs.
    output.push_str("#define FCEUX11_MAPPER_OP_SET_CHR_MAPPING_WRITABLE 15\n");
    // MMC3 framework expansion P1-a: four mapping kinds + two IRQ-line ops.
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR1R 16\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR2 17\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR4R 18\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG4R 19\n");
    output.push_str("#define FCEUX11_MAPPER_OP_IRQ_BEGIN 20\n");
    output.push_str("#define FCEUX11_MAPPER_OP_IRQ_END 21\n");
    // P1-4: the two chip-buffer setup ops and the memory-source ids that
    // ops 10 / 13 / 22 / 23 share.  Watched by the mapper crate's
    // the_mapper_constants_reach_the_generated_header test.
    output.push_str("#define FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING 22\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING 23\n");
    // P3 batch 1: chip-selectable PRG16 / PRG32 mapping (F05 supervision).
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG16R 24\n");
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG32R 25\n");
    // P3 batch 2 prep: chip-selectable 2 KiB CHR mapping (mapper 77).
    output.push_str("#define FCEUX11_MAPPER_OP_SETCHR2R 26\n");
    // P3 batch 2: chip-selectable 2 KiB PRG mapping (origF04).
    output.push_str("#define FCEUX11_MAPPER_OP_SETPRG2R 27\n");
    output.push_str("#define FCEUX11_MAPPER_MEM_WRAM 0\n");
    output.push_str("#define FCEUX11_MAPPER_MEM_CELL_BASE 1\n");
    output.push_str("#define FCEUX11_MAPPER_MEM_CHR0 254\n");
    output.push_str("#define FCEUX11_MAPPER_MEM_NTARAM 255\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_CART_BR 0\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_CART_BW 0\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_LATCH_WRITE 1\n");
    // addrlatch P1-c (D3): the open-bus reader and the family's own handlers,
    // in their own 16+ segment so the frozen 0/1 ids above never move.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_CART_BROB 16\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ADDRLATCH_BMCD1038_READ 17\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ADDRLATCH_UNL43272_READ 18\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ADDRLATCH_M59_READ 19\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ADDRLATCH_M212_READ 20\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ADDRLATCH_WRITE 21\n");
    // MMC3 framework expansion P1-a / P1-d: ANull read handler (mapper 49),
    // plan capacity (Q3 = a) and ABI revision.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_ANULL 22\n");
    // P2 MMC3 bridge handlers (frozen ids, 16+ segment).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_CMD_WRITE 23\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_IRQ_WRITE 24\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_KT008_WRITE 25\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M134_WRITE 26\n");
    // P3/P4: one frozen id per remaining legacy MMC3 write/read handler.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M12_WRITE 27\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M37_WRITE 28\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M44_WRITE 29\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M45_WRITE 30\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M47_WRITE 31\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M49_WRITE 32\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M52_WRITE 33\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M114_WRITE 34\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M114_EX_WRITE 35\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M115_WRITE 36\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE 37\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M196_WRITE_LO 38\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_UNLMALISB_WRITE 39\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M205_WRITE 40\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE0 41\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_GN45_WRITE1 42\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M249_WRITE 43\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M250_WRITE 44\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M250_IRQ_WRITE 45\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M254_WRITE 46\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M406_CMD_WRITE 47\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M406_IRQ_WRITE 48\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_MMC6_WRITE 49\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M12_READ 50\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M45_READ 51\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M115_READ 52\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M254_WRAM_READ 53\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_MMC6_READ 54\n");
    // External MMC3-derived boards (external plan P1): the three group-1
    // boards' own handlers.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_6035052_WRITE 55\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_6035052_READ 56\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_A9746_WRITE 57\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_KOF97_CMD_WRITE 58\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_KOF97_IRQ_WRITE 59\n");
    // External MMC3-derived boards (external plan P2, group 2).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_WRITE 60\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_158B_PROT_READ 61\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_189_WRITE 62\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_208_WRITE 63\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_208_PROT_WRITE 64\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_F15_WRITE 65\n");
    // External MMC3-derived boards (external plan P2b).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_H2288_LO_WRITE 66\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_H2288_HI_WRITE 67\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_SA9602B_WRITE 68\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_SHERO_WRITE 69\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_SHERO_READ 70\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_SL1632_WRITE 71\n");
    // External MMC3-derived boards (external plan P3, group 3).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_8IN1_WRITE 72\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_830118C_WRITE 73\n");
    // External MMC3-derived boards (external plan P3b).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M121_WRITE 74\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M121_LO_WRITE 75\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M187_LO_WRITE 76\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M187_8000_WRITE 77\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M187_8001_WRITE 78\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M199_WRITE 79\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M121_READ 80\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_M187_READ 81\n");
    // External MMC3-derived boards (external plan P3b2).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_411120C_WRITE 82\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_1024CA1_WRITE 83\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_SUPER24_WRITE 84\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_8237_WRITE 85\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_8237_EX_WRITE 86\n");
    // External MMC3-derived boards (external plan P3c).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_HPXX_WRITE 87\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_HPXX_HI_WRITE 88\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_HPXX_READ 89\n");
    // External MMC3-derived boards (external plan P3c-2).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_T2271_LO_WRITE 90\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_T2271_READ 91\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_FK23C_WRITE 92\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_FK23C_HI_WRITE 93\n");
    // External MMC3-derived boards (external plan P3d-1).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_BMC810131C_WRITE 94\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_WRITE 95\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_BMW8544_READ 96\n");
    // External MMC3-derived boards (external plan P3d-2a).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_LO_WRITE 97\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_BS4XXXR_HI_WRITE 98\n");
    // External MMC3-derived boards (external plan P3d-2b).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRAM_WRITE 99\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_AA6023_WRITE 100\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_MMC3_AA6023_FLASH_WRITE 101\n");
    // mapper 90 (P2-1): the 8 write handlers + reserved + M90TekRead.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_TEK_WRITE 102\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_PRG_WRITE 103\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_CHRLOW_WRITE 104\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_CHRHI_WRITE 105\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_NT_WRITE 106\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_IRQ_WRITE 107\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_MODE_WRITE 108\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_DUMMY_WRITE 109\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_RESERVED 110\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_M90_TEK_READ 111\n");
    // P2-2 vrc6 pilot: handler id 112 (102..=111 is the mapper 90 family's
    // reserved block).  Additive: no existing handler id moves.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_VRC6_WRITE 112\n");
    // P3 batch 1 mapper family F01: the 8 board write handlers (113..=120).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M62_WRITE 113\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M71_WRITE 114\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M72_WRITE 115\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M75_WRITE 116\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M79_WRITE 117\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M88_WRITE 118\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M108_WRITE 119\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F01_M120_WRITE 120\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_A 121\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M27_WRITE_B 122\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M36_WRITE 123\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M36_READ 124\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M41_WRITE0 125\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M41_WRITE1 126\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M46_WRITE0 127\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M46_WRITE1 128\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_MODE 129\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M51_WRITE_BANK 130\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_LO 131\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M53_WRITE_HI 132\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M57_READ 133\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M57_WRITE 134\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M170_WRITE 135\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F05_M170_READ 136\n");
    // F15 (P3 batch 1): boards 33 / 48 / 91 / 116 (+ UNIF SL12).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_M33_WRITE 137\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_M48_WRITE 138\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_M91_WRITE0 139\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_M91_WRITE1 140\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_SL12_MODE_WRITE 141\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F15_SL12_WRITE 142\n");
    // P3 batch 1 F47 (mapper 168): frozen additive handler ids 143..=144.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F47_M168_WRITE 143\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F47_M168_DUMMY 144\n");
    // P3 batch 1 F48: mapper 188 (karaoke) handlers, globally pre-allocated.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F48_M188_WRITE 145\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F48_M188_EXTDEV_READ 146\n");
    // P3 batch 2 pilot F40 (mapper 222): pre-allocated handler id 225.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F40_WRITE 225\n");
    // P3 batch 2 pilot F41 (mapper 471): pre-allocated handler id 226.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F41_WRITE 226\n");
    // P3 batch 2 worker A origF02: frozen additive handler ids 147..=154.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M151_WRITE 147\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M166_WRITE 148\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M206_WRITE 149\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M226_WRITE 150\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M230_WRITE 151\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M244_WRITE 152\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M354_WRITE 153\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F02_M12IN1_WRITE 154\n");
    // P3 batch 2 worker A origF06: frozen additive handler ids 169..=183.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M175_READ 169\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M175_WRITE1 170\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M175_WRITE2 171\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M193_WRITE 172\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_CMD 173\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M221_WRITE_BANK 174\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_BANK 175\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M232_WRITE_PREG 176\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M234_READ_BANK 177\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_M234_READ_PREG 178\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_AC08_MIRR 179\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_AC08_WRITE 180\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_LO 181\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_BMC64_WRITE_HI 182\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F06_KS7010_WRITE 183\n");
    // P3 batch 2 worker A origF07: frozen additive handler ids 184..=185.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F07_KS7013B_LO_WRITE 184\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_F07_KS7013B_HI_WRITE 185\n");
    // P3 batch 2 worker B, origF11 (F09): pre-allocated ids 186..=199.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_EXP 186\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M28_WRITE_PRG 187\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_LO 188\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_WRITE_HI 189\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M22211_READ_LO 190\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_5000 191\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M216_WRITE_HI 192\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M216_READ_5000 193\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE_LO 194\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M225_WRITE 195\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M225_READ_LO 196\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE_RAM 197\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M228_READ_RAM 198\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F11_M228_WRITE 199\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_M31_WRITE 200\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_M235_WRITE 201\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_M235_READ 202\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_WRITE 203\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_UNL8157_READ 204\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_WRITE 205\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F12_BMC70IN1_READ 206\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F14_M117_WRITE 207\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F14_M183_WRITE 208\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3B_F14_UNLTF1201_WRITE 209\n");
    // P3 batch 2 worker D F03: pre-allocated handler ids 155..=163.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_80013B_WRITE 155\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_AX5705_WRITE 156\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_BB_WRITE 157\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_BS5_WRITE 158\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_WRITE 159\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_EH8813A_READ 160\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_GS2004_WRITE 161\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_GS2013_WRITE 162\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F03_HP898F_WRITE 163\n");
    // P3 batch 2 worker D F04: pre-allocated handler ids 164..=168.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F04_KS7016_WRITE 164\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F04_KS7031_WRITE 165\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F04_KS7057_WRITE 166\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F04_LE05_WRITE 167\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F04_T262_WRITE 168\n");
    // P3 batch 2 worker C F19 (181/185 + UNIF 13in1JY110): pre-allocated
    // handler id 210.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F19_WRITE 210\n");
    // P3 batch 2 worker C F20 (iNES 77 + UNIF Ghostbusters63in1):
    // pre-allocated handler ids 211 (77 write), 212 (ghost write), 213 (ghost read).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F20_M77_WRITE 211\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_WRITE 212\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F20_GHOST_READ 213\n");
    // P3 batch 2 worker C F21 (iNES 103 + UNIF KS7030): pre-allocated ids
    // 214..=224.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE0 214\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_M103_RAM_WRITE1 215\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE0 216\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE1 217\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_M103_WRITE2 218\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE0 219\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_WRITE1 220\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE0 221\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_WRITE1 222\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ0 223\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F21_KS7030_RAM_READ1 224\n");
    // P3 batch 2 worker C F43 (UNIF RT-01): pre-allocated handler id 227.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F43_READ 227\n");
    // P3 batch 2 worker C F44 (UNIF DREAMTECH01): pre-allocated handler id 228.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F44_WRITE 228\n");
    // P3 batch 2 worker C F45 (UNIF NovelDiamond9999999in1): pre-allocated handler id 229.
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F45_WRITE 229\n");
    // P3 batch 2 worker C F49 (UNIF SB-2000): pre-allocated handler ids 230 (read) / 231 (write).
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F49_READ 230\n");
    output.push_str("#define FCEUX11_MAPPER_HANDLER_P3_F49_WRITE 231\n");
    output.push_str("#define FCEUX11_MAPPER_MAX_PLAN_OPS 32\n");
    output.push_str("#define FCEUX11_MAPPER_ABI_REVISION 7\n");
    // P1-d events and hook variant ids.
    output.push_str("#define FCEUX11_MAPPER_EVENT_HBLANK 1\n");
    output.push_str("#define FCEUX11_MAPPER_EVENT_PPU_CHR_READ 2\n");
    // Rev 6 (full mapper migration, P1-0 ABI freeze): the full-address PPU
    // event and the second scanline hook slot.  These values are watched by
    // the mapper crate's `the_mapper_constants_reach_the_generated_header`
    // test -- this hand-written list and the Rust constants must agree.
    output.push_str("#define FCEUX11_MAPPER_EVENT_PPU_FULL 3\n");
    output.push_str("#define FCEUX11_MAPPER_EVENT_SCANLINE2 4\n");
    output.push_str("#define FCEUX11_MAPPER_HOOK_HB_NORMAL 0\n");
    // Rev 6 entry-point status codes.  ABI_REV6_NOT_WIRED is negative on
    // purpose: a rev-6 entry point that is not wired yet must report an
    // error instead of silently doing nothing.
    output.push_str("#define FCEUX11_MAPPER_ABI_REV6_NOT_WIRED -1\n");
    output.push_str("#define FCEUX11_MAPPER_TICK_RESULT_NO_IRQ 0\n");
    output.push_str("#define FCEUX11_MAPPER_TICK_RESULT_IRQ_EXTERNAL 1\n");
    output.push_str("#define FCEUX11_MAPPER_HOOK_HB_KICKMASTER 1\n");
    output.push_str("#define FCEUX11_MAPPER_HOOK_HB_PALSTARWARS 2\n");
    // P1-b process-level cells and the per-context cell table cap.
    output.push_str("#define FCEUX11_MAPPER_PROCESS_CELL_MMC3OPTS 0\n");
    output.push_str("#define FCEUX11_MAPPER_PROCESS_CELL_ISREVB 1\n");
    output.push_str("#define FCEUX11_MAPPER_PROCESS_CELL_COUNT 2\n");
    output.push_str("#define FCEUX11_MAPPER_MAX_CELLS 24\n\n");
    if !mapper_body.is_empty() && !f11qa_body.is_empty() {
        output.push('\n');
    }
    output.push_str(&f11qa_body);

    // Stage-2 §七 (C-1): the exported C-ABI symbol `kagami_qa_direct_main` now
    // lives in the root crate fceux11-rust (see src/lib.rs wrapper). It is
    // NOT part of any individual member crate's cbindgen output, so we append
    // its declaration here to keep fceux11_rust.h self-contained.
    // Follows the existing "manually appended" pattern (v0.2.13 Slice types).
    output.push_str("\n/* === Stage-2 C-1: in-process direct runner entry === */\n");
    output.push_str("/**\n");
    output.push_str(" * Main entry point called from C++ (f11qa_direct_main.cpp).\n");
    output.push_str(" * Parses CLI args and runs Hardware Consistency Check tests in-process.\n");
    output.push_str(" */\n");
    output.push_str("int32_t kagami_qa_direct_main(int32_t argc, const char *const *argv);\n");

    // v2.0 GBAEUX11 (S0). The GBA C ABI is declared by this root crate,
    // not by a separate crate: rustc 1.96 fat LTO cannot load the bitcode of
    // a tiny facade rlib in the dependency chain, so the ABI lives here
    // alongside kagami_qa_direct_main.
    //
    // These are written out by hand rather than generated: `build.rs` runs
    // cbindgen per *member* crate, and the GBA ABI is in the root crate,
    // which cbindgen is never pointed at. S0 left the five probes; S2-a adds
    // the lifecycle and frame surface from `src/gba/frame.rs`. S2-b adds the
    // savestate surface from `src/gba/save.rs`.
    //
    // A hand-written list is a real risk -- a function can exist in Rust and
    // be missing here, which is exactly what happened to S2-a's exports.
    // `the_gba_c_abi_is_declared_for_every_exported_function` in
    // `src/gba/ffi.rs` is the guard: it fails the build if the two drift.
    output.push_str("/* v2.0 GBAEUX11 error codes (plan section 4.1) */\n");
    output.push_str("#define GBA_OK 0\n");
    output.push_str("#define GBA_ERR_NO_ROM 1\n");
    output.push_str("#define GBA_ERR_BAD_ROM 2\n");
    output.push_str("#define GBA_ERR_BIOS 3\n");
    // r37 ⑤: the enum in plan section 4.1 has seven members, and these are
    // their values. `UNSUPPORTED` was added and `STATE` moved to 5 — before that
    // this block skipped 4 entirely, so every code from there up was off by one
    // and nothing noticed, because nothing on the C++ side compares against
    // them yet. `the_error_codes_reach_the_generated_header` in
    // `src/gba/ffi.rs` is what keeps the two lists from drifting again.
    output.push_str("#define GBA_ERR_UNSUPPORTED 4\n");
    output.push_str("#define GBA_ERR_STATE 5\n");
    output.push_str("#define GBA_ERR_CAPACITY 6\n\n");

    output.push_str("/* v2.0 GBAEUX11 C ABI */\n");
    output.push_str("uint32_t gba_abi_revision(void);\n");
    output.push_str("uint32_t gba_core_probe(void);\n");
    output.push_str("uint32_t gba_swi_probe(void);\n");
    output.push_str("uint32_t gba_swi_count(void);\n");
    output.push_str("uint32_t gba_probe_lz77_header(uint32_t raw);\n");
    output.push_str("uint64_t gba_probe_cpu_size(void);\n\n");

    output.push_str("/* Lifecycle and frame (S2-a) */\n");
    output.push_str("int32_t gba_init(void);\n");
    output.push_str("int32_t gba_rom_loaded(void);\n");
    output.push_str("int32_t gba_unload_rom(void);\n");
    output.push_str("int32_t gba_last_error(uint8_t *dst, uint32_t cap);\n");
    output.push_str("int32_t gba_load_rom(const char *path);\n");
    output.push_str("int32_t gba_reset(void);\n");
    output.push_str("int32_t gba_step_frame(void);\n");
    output.push_str("int32_t gba_frame_buffer_size(uint32_t *out_size);\n");
    output.push_str("int32_t gba_frame_buffer(uint8_t *dst, uint32_t cap);\n");
    output.push_str("int32_t gba_set_overlay(int32_t enable);\n");

    output.push_str("\n/* Audio (S2-b1) */\n");
    output.push_str("int32_t gba_set_output_rate(uint32_t rate);\n");
    output.push_str("int32_t gba_set_volume(uint32_t volume);\n");
    output.push_str("int32_t gba_render_audio(int32_t *dst, uint32_t cap, uint32_t *out_frames);\n");
    output.push_str("void gba_samples_per_frame_fixed(uint32_t *num, uint32_t *den);\n");
    output.push_str("uint32_t gba_audio_underruns(void);\n");

    output.push_str("\n/* Savestates (S2-b2). The caller owns the buffer: there is no */\n");
    output.push_str("/* gba_savestate_free, because gba_savestate_save writes into one. */\n");
    output.push_str("int32_t gba_savestate_size(uint32_t *out_size);\n");
    output.push_str(
        "int32_t gba_savestate_save(uint8_t *dst, uint32_t cap, uint32_t *out_written);\n",
    );
    output.push_str("int32_t gba_savestate_load(const uint8_t *src, uint32_t len);\n");

    output.push_str("\n/* Cartridge real-time clock (S2-b3). A pinned clock does not */\n");
    output.push_str("/* advance; enable == 0 releases the pin and restores the host. */\n");
    output.push_str("int32_t gba_rtc_set_time(int64_t unix_secs, int32_t enable);\n");
    output.push_str("int32_t gba_rtc_time(int64_t *out_unix_secs);\n");

    output.push_str("\n/* Input (S2-b4 stage 1). A set bit means held. Bit layout is  */\n");
    output.push_str("/* the core's GbaButton, in order: A B Select Start Right Left  */\n");
    output.push_str("/* Up Down R L. */\n");
    output.push_str("void     gba_set_buttons(uint16_t mask);\n");
    output.push_str("int32_t  gba_buttons(uint16_t *out_mask);\n");

    output.push_str("\n/* Cartridge battery save (S3-1). gba_battery_write refuses on a */\n");
    output.push_str("/* cartridge with no save hardware -- see plan section 7.3. */\n");
    output.push_str("int32_t  gba_battery_save_type(void);\n");
    output.push_str("int32_t  gba_set_save_type(int32_t save_type);\n");
    output.push_str("int32_t  gba_battery_size(uint32_t *out_size);\n");
    output.push_str("int32_t  gba_battery_read(uint8_t *dst, uint32_t cap);\n");
    output.push_str("int32_t  gba_battery_write(const uint8_t *src, uint32_t len);\n");
    output.push_str("int32_t  gba_battery_take_dirty(void);\n");

    output.push_str("\n#ifdef __cplusplus\n}\n#endif\n\n");
    output.push_str("#endif /* FCEUX11_RUST_H */\n");

    let final_path = format!("{}/fceux11_rust.h", crate_dir);
    let tmp_path = format!("{}/fceux11_rust.h.tmp", crate_dir);
    fs::write(&tmp_path, &output).expect("Failed to write merged header");

    // Windows: fs::rename cannot overwrite a file locked by another process
    // (parallel C++ compilation may hold a handle on fceux11_rust.h).
    // Retry with remove-then-rename, fall back to copy if all retries fail.
    let mut last_err = None;
    for attempt in 0..10 {
        match fs::rename(&tmp_path, &final_path) {
            Ok(()) => { last_err = None; break; }
            Err(e) => {
                last_err = Some(e);
                let _ = fs::remove_file(&final_path);
                std::thread::sleep(std::time::Duration::from_millis(50 * (attempt + 1)));
            }
        }
    }
    if let Some(_e) = last_err {
        fs::copy(&tmp_path, &final_path)
            .expect("Failed to copy merged header (rename and copy both failed)");
    }
    let _ = fs::remove_file(&tmp_path);
}

fn extract_body(content: &str) -> String {
    let mut result = String::new();

    for line in content.lines() {
        let trimmed = line.trim();

        // Skip includes (we provide our own)
        if trimmed.starts_with("#include") {
            continue;
        }

        // Skip cbindgen header/version comments (we provide our own)
        if trimmed == "/* Auto-generated by cbindgen. Do not edit. */"
            || trimmed.starts_with("/* Generated with cbindgen:")
        {
            continue;
        }

        // Skip header guard directives
        if trimmed.starts_with("#ifndef")
            || trimmed.starts_with("#define")
            || trimmed.starts_with("#endif")
        {
            continue;
        }

        // Empty lines at the start
        if result.is_empty() && trimmed.is_empty() {
            continue;
        }

        result.push_str(line);
        result.push('\n');
    }

    result.trim_end().to_string()
}
