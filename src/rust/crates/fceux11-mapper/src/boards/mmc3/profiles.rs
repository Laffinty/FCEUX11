//! MMC3 board profile table (P1-5b: the C++ `kProfiles[]` table, moved to Rust).
//!
//! Legacy `GenMMC3_Init(info, prg, chr, wram, battery)` gave each MMC3 Init a
//! fixed set of sizes; the C++ bridge `src/mapper_mmc3_rust.cpp` kept them in
//! `kProfiles[]` and used them to fill `MapperSpec` and to narrow the bank
//! masks.  P1-5 moves the table's *home* to Rust (G13: "profile 字段下沉或形式化")
//! while the C++ copy stays the transport for the two values the engine needs
//! before `create` (prg_kb / chr_kb for `PRGmask8` / `CHRmask*`: the mask math
//! is engine-side and the rev-6 `MapperSpec` layout is frozen).
//!
//! The duplication is therefore *locked*, not loose:
//!
//! * `the_cpp_profile_table_matches_the_rust_mirror` parses `kProfiles[]` out
//!   of `src/mapper_mmc3_rust.cpp` (resolving `kMmc3Board*` from
//!   `src/mapper_mmc3_rust.h` and the file's `kSentinel*` constants) and fails
//!   if any row differs from this table -- editing either side alone is red;
//! * `the_profile_table_covers_every_mmc3_board_code` pins the rows to
//!   `ALL_BOARD_CODES` (one row per owned board, no duplicates).
//!
//! Field semantics (mirroring the legacy Init arguments):
//!
//! * `prg_kb` / `chr_kb` -- the sizes the Init declared (in KiB); the C++ Init
//!   narrows `PRGmask8[0]` / `CHRmask1[0]` / `CHRmask2[0]` with them;
//! * `wram_kb` -- the WRAM the board allocates in KiB (0 = none);
//! * `battery_from_info` -- whether the Init forwards `info->battery` as the
//!   battery argument (the C++ side ANDs it with the cartridge's flag);
//! * `label` -- the diagnostic name from the C++ table.

use super::ALL_BOARD_CODES;

/// One MMC3 board profile row.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Mmc3Profile {
    /// The board code (`MapperSpec::board`): an iNES number or a UNIF sentinel.
    pub code: u32,
    /// PRG size the Init declared, in KiB.
    pub prg_kb: u16,
    /// CHR size the Init declared, in KiB.
    pub chr_kb: u16,
    /// WRAM size the board allocates, in KiB (0 = none).
    pub wram_kb: u16,
    /// Whether the Init forwards `info->battery` as the battery argument.
    pub battery_from_info: bool,
    /// Diagnostic label (the C++ table's string, verbatim).
    pub label: &'static str,
}

/// Every MMC3-owned board, one row each (same order as `kProfiles[]`).
pub const MMC3_PROFILES: &[Mmc3Profile] = &[
    Mmc3Profile { code: 4, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 4" },
    Mmc3Profile { code: 12, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 12" },
    Mmc3Profile { code: 37, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 37" },
    Mmc3Profile { code: 44, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 44" },
    Mmc3Profile { code: 45, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 45" },
    Mmc3Profile { code: 47, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "mapper 47" },
    Mmc3Profile { code: 49, prg_kb: 512, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 49" },
    Mmc3Profile { code: 52, prg_kb: 256, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 52" },
    Mmc3Profile { code: 74, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 74" },
    Mmc3Profile { code: 76, prg_kb: 128, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "mapper 76" },
    Mmc3Profile { code: 114, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 114" },
    Mmc3Profile { code: 115, prg_kb: 128, chr_kb: 512, wram_kb: 0, battery_from_info: false, label: "mapper 115" },
    Mmc3Profile { code: 118, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 118 (TKSROM)" },
    Mmc3Profile { code: 119, prg_kb: 512, chr_kb: 64, wram_kb: 0, battery_from_info: false, label: "mapper 119" },
    Mmc3Profile { code: 134, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 134" },
    Mmc3Profile { code: 165, prg_kb: 512, chr_kb: 128, wram_kb: 8, battery_from_info: true, label: "mapper 165" },
    Mmc3Profile { code: 191, prg_kb: 256, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 191" },
    Mmc3Profile { code: 192, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 192" },
    Mmc3Profile { code: 194, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 194" },
    Mmc3Profile { code: 195, prg_kb: 512, chr_kb: 256, wram_kb: 16, battery_from_info: true, label: "mapper 195" },
    Mmc3Profile { code: 196, prg_kb: 128, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "mapper 196" },
    Mmc3Profile { code: 197, prg_kb: 128, chr_kb: 512, wram_kb: 8, battery_from_info: false, label: "mapper 197" },
    Mmc3Profile { code: 198, prg_kb: 1024, chr_kb: 0, wram_kb: 16, battery_from_info: true, label: "mapper 198" },
    Mmc3Profile { code: 205, prg_kb: 256, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "mapper 205" },
    Mmc3Profile { code: 245, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 245" },
    Mmc3Profile { code: 249, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 249" },
    Mmc3Profile { code: 250, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "mapper 250" },
    Mmc3Profile { code: 254, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: true, label: "mapper 254" },
    Mmc3Profile { code: 361, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: false, label: "GN-45 (361)" },
    Mmc3Profile { code: 366, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: false, label: "GN-45 (366)" },
    Mmc3Profile { code: 406, prg_kb: 512, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 406" },
    Mmc3Profile { code: 219, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 219 (a9746)" },
    Mmc3Profile { code: 238, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "603-5052" },
    Mmc3Profile { code: 317, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF KOF97" },
    Mmc3Profile { code: 258, prg_kb: 128, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "158B" },
    Mmc3Profile { code: 189, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 189" },
    Mmc3Profile { code: 208, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 208" },
    Mmc3Profile { code: 259, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "F-15" },
    Mmc3Profile { code: 123, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "MMC3 PIRATE H2288" },
    Mmc3Profile { code: 14, prg_kb: 256, chr_kb: 512, wram_kb: 0, battery_from_info: false, label: "REX SL-1632" },
    Mmc3Profile { code: 318, prg_kb: 512, chr_kb: 0, wram_kb: 0, battery_from_info: false, label: "UNIF SA-9602B" },
    Mmc3Profile { code: 319, prg_kb: 256, chr_kb: 512, wram_kb: 0, battery_from_info: false, label: "UNIF SHERO" },
    Mmc3Profile { code: 320, prg_kb: 128, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "UNIF 8-IN-1" },
    Mmc3Profile { code: 321, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: false, label: "UNIF 830118C" },
    Mmc3Profile { code: 121, prg_kb: 128, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "MMC3 PIRATE PROT. A" },
    Mmc3Profile { code: 187, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "mapper 187" },
    Mmc3Profile { code: 199, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "Waixing DBZ variant" },
    Mmc3Profile { code: 322, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: false, label: "UNIF 411120-C" },
    Mmc3Profile { code: 323, prg_kb: 256, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF 10-24-C-A1" },
    Mmc3Profile { code: 324, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF Super24in1SC03" },
    Mmc3Profile { code: 325, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF 8237" },
    Mmc3Profile { code: 326, prg_kb: 256, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF 8237A" },
    Mmc3Profile { code: 327, prg_kb: 256, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF HPxx" },
    Mmc3Profile { code: 176, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "FK23C" },
    Mmc3Profile { code: 329, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF FK23CA" },
    Mmc3Profile { code: 328, prg_kb: 128, chr_kb: 128, wram_kb: 8, battery_from_info: false, label: "UNIF T-227-1" },
    Mmc3Profile { code: 330, prg_kb: 256, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF 81-01-31-C" },
    Mmc3Profile { code: 331, prg_kb: 128, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF DRAGONFIGHTER" },
    Mmc3Profile { code: 332, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF BS-400R" },
    Mmc3Profile { code: 333, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF BS-4040R" },
    Mmc3Profile { code: 334, prg_kb: 2048, chr_kb: 0, wram_kb: 8, battery_from_info: true, label: "UNIF COOLBOY" },
    Mmc3Profile { code: 335, prg_kb: 2048, chr_kb: 0, wram_kb: 8, battery_from_info: true, label: "UNIF MINDKIDS" },
    Mmc3Profile { code: 268, prg_kb: 2048, chr_kb: 0, wram_kb: 8, battery_from_info: true, label: "AA6023" },
    Mmc3Profile { code: 306, prg_kb: 128, chr_kb: 128, wram_kb: 0, battery_from_info: false, label: "UNIF MALISB" },
    Mmc3Profile { code: 307, prg_kb: 64, chr_kb: 64, wram_kb: 0, battery_from_info: false, label: "UNIF TBROM" },
    Mmc3Profile { code: 308, prg_kb: 32, chr_kb: 32, wram_kb: 0, battery_from_info: false, label: "UNIF TEROM" },
    Mmc3Profile { code: 309, prg_kb: 512, chr_kb: 64, wram_kb: 0, battery_from_info: false, label: "UNIF TFROM" },
    Mmc3Profile { code: 310, prg_kb: 512, chr_kb: 0, wram_kb: 0, battery_from_info: false, label: "UNIF TGROM" },
    Mmc3Profile { code: 311, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: true, label: "UNIF TKROM" },
    Mmc3Profile { code: 312, prg_kb: 512, chr_kb: 256, wram_kb: 0, battery_from_info: false, label: "UNIF TLROM" },
    Mmc3Profile { code: 313, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF TSROM" },
    Mmc3Profile { code: 314, prg_kb: 512, chr_kb: 256, wram_kb: 8, battery_from_info: false, label: "UNIF TLSROM" },
    Mmc3Profile { code: 315, prg_kb: 512, chr_kb: 64, wram_kb: 0, battery_from_info: false, label: "UNIF TQROM" },
    Mmc3Profile { code: 316, prg_kb: 512, chr_kb: 512, wram_kb: 1, battery_from_info: true, label: "UNIF HKROM" },
];

/// The profile of `board`, when the MMC3 family owns it.
pub fn profile_for(board: u32) -> Option<&'static Mmc3Profile> {
    MMC3_PROFILES.iter().find(|p| p.code == board)
}

/// Number of rows in the table (the frozen MMC3 board count).
pub const MMC3_PROFILE_COUNT: usize = MMC3_PROFILES.len();

#[cfg(test)]
mod tests {
    use super::*;

    /// The table must cover exactly the board codes the family owns.
    #[test]
    fn the_profile_table_covers_every_mmc3_board_code() {
        assert_eq!(MMC3_PROFILES.len(), 74, "the MMC3 family owns 74 board codes");
        assert_eq!(ALL_BOARD_CODES.len(), MMC3_PROFILES.len());
        let mut table: Vec<u32> = MMC3_PROFILES.iter().map(|p| p.code).collect();
        let mut owned: Vec<u32> = ALL_BOARD_CODES.to_vec();
        table.sort_unstable();
        owned.sort_unstable();
        assert_eq!(table, owned, "profile rows and owned board codes must be the same set");
        for w in table.windows(2) {
            assert_ne!(w[0], w[1], "a board code appears twice in MMC3_PROFILES");
        }
        for p in MMC3_PROFILES {
            assert!(super::super::owns_board(p.code), "row {} is not owned", p.code);
            assert!(!p.label.is_empty(), "row {} has an empty label", p.code);
            assert!(p.prg_kb > 0 && p.prg_kb <= 2048, "row {} prg_kb out of range", p.code);
            assert!(p.chr_kb <= 1024, "row {} chr_kb out of range", p.code);
            assert!(p.wram_kb <= 16, "row {} wram_kb out of range", p.code);
        }
        assert_eq!(profile_for(4).map(|p| p.prg_kb), Some(512));
        assert_eq!(profile_for(119).map(|p| p.chr_kb), Some(64));
        assert_eq!(profile_for(198).map(|p| p.prg_kb), Some(1024));
        assert!(profile_for(9999).is_none());
    }

    // ---- the C++ mirror lock ----------------------------------------------
    //
    // Zero-dependency parser for the two C++ files (no regex crate).  It is
    // deliberately strict: a row shape it does not understand fails the test
    // instead of being skipped, so a reformatted kProfiles[] cannot silently
    // turn the lock off.

    fn header_source() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../mapper_mmc3_rust.h"
        ))
        .expect("src/mapper_mmc3_rust.h must be readable")
        .replace("\r\n", "\n")
    }

    fn cpp_profile_source() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../mapper_mmc3_rust.cpp"
        ))
        .expect("src/mapper_mmc3_rust.cpp must be readable")
        .replace("\r\n", "\n")
    }

    /// Resolve a C++ token (`4`, `kSentinelMalisb`, `fceu11::kMmc3BoardKof97`)
    /// using the constants declared in the two files.
    fn resolve(tok: &str, header: &str, cpp: &str) -> u32 {
        let tok = tok.trim();
        let tok = tok.strip_prefix("fceu11::").unwrap_or(tok);
        if let Ok(n) = tok.parse::<u32>() {
            return n;
        }
        for line in header.lines() {
            if let Some(i) = line.find("constexpr uint32_t ") {
                let decl = &line[i + "constexpr uint32_t ".len()..];
                if let Some((name, rest)) = decl.split_once('=') {
                    if name.trim() == tok {
                        let digits: String = rest
                            .chars()
                            .skip_while(|c| !c.is_ascii_digit())
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        return digits.parse().unwrap_or_else(|_| panic!("bad constant line: {line}"));
                    }
                }
            }
        }
        for line in cpp.lines() {
            if let Some(i) = line.find("constexpr uint32_t ") {
                let decl = &line[i + "constexpr uint32_t ".len()..];
                if let Some((name, rest)) = decl.split_once('=') {
                    if name.trim() == tok {
                        let rhs = rest.trim().trim_end_matches(';').trim();
                        if let Ok(n) = rhs.parse::<u32>() {
                            return n;
                        }
                        let inner = rhs.strip_prefix("fceu11::").unwrap_or(rhs);
                        return resolve(inner, header, cpp);
                    }
                }
            }
        }
        panic!("cannot resolve C++ board profile token {tok:?}");
    }

    fn parse_cpp_rows() -> Vec<Mmc3Profile> {
        let header = header_source();
        let cpp = cpp_profile_source();
        let start = cpp
            .find("constexpr BoardProfile kProfiles[] = {")
            .expect("kProfiles[] must exist in src/mapper_mmc3_rust.cpp");
        let body_start = start + cpp[start..].find('{').unwrap() + 1;
        let end = cpp[body_start..]
            .find("};")
            .expect("kProfiles[] must be closed")
            + body_start;
        let block = &cpp[body_start..end];
        let mut rows = Vec::new();
        for raw_line in block.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            assert!(line.starts_with('{'), "unexpected kProfiles[] line: {line}");
            let inner = line.trim_start_matches('{').split('}').next().unwrap();
            let parts: Vec<&str> = inner.split(',').collect();
            assert_eq!(parts.len(), 6, "kProfiles[] row must have 6 fields: {line}");
            let code = resolve(parts[0], &header, &cpp);
            let prg_kb: u16 = parts[1].trim().parse().expect("prg_kb");
            let chr_kb: u16 = parts[2].trim().parse().expect("chr_kb");
            let wram_kb: u16 = parts[3].trim().parse().expect("wram_kb");
            let battery_from_info = match parts[4].trim() {
                "true" => true,
                "false" => false,
                other => panic!("bad bool {other:?} in kProfiles[]"),
            };
            let label = parts[5]
                .trim()
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .expect("quoted label");
            rows.push(Mmc3Profile {
                code,
                prg_kb,
                chr_kb,
                wram_kb,
                battery_from_info,
                label: Box::leak(label.to_string().into_boxed_str()),
            });
        }
        rows
    }

    /// G13 formalisation lock: the C++ profile table and this Rust table must
    /// agree field for field on every row, in the same order.
    #[test]
    fn the_cpp_profile_table_matches_the_rust_mirror() {
        let cpp_rows = parse_cpp_rows();
        assert_eq!(
            cpp_rows.len(),
            MMC3_PROFILES.len(),
            "kProfiles[] has {} rows, MMC3_PROFILES has {}",
            cpp_rows.len(),
            MMC3_PROFILES.len()
        );
        for (i, (cpp_row, rust_row)) in cpp_rows.iter().zip(MMC3_PROFILES.iter()).enumerate() {
            assert_eq!(cpp_row.code, rust_row.code, "row {i}: code differs");
            assert_eq!(cpp_row.prg_kb, rust_row.prg_kb, "board {}: prg_kb differs", rust_row.code);
            assert_eq!(cpp_row.chr_kb, rust_row.chr_kb, "board {}: chr_kb differs", rust_row.code);
            assert_eq!(cpp_row.wram_kb, rust_row.wram_kb, "board {}: wram_kb differs", rust_row.code);
            assert_eq!(
                cpp_row.battery_from_info, rust_row.battery_from_info,
                "board {}: battery_from_info differs",
                rust_row.code
            );
            assert_eq!(cpp_row.label, rust_row.label, "board {}: label differs", rust_row.code);
        }
        // The resolver itself must be able to read the symbolic constants;
        // a silent fallback to 0 would make the lock pass vacuously.
        assert_eq!(resolve("kSentinelMalisb", &header_source(), &cpp_profile_source()), 306);
        assert_eq!(resolve("fceu11::kMmc3BoardKof97", &header_source(), &cpp_profile_source()), 317);
    }
}
