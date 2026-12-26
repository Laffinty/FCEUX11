//! Mapper state byte-diff regression harness (Task 1 — migration).
//!
//! Re-implements the functionality of the original C++
//! `tests/core/mapper_byte_diff_test.cpp` in pure Rust. For each mapper
//! test ROM, the harness:
//!
//! 1. Fresh-initialises the engine per ROM (mirrors the C++ harness's
//!    per-case `core_init()` / `core_shutdown()` cycle).
//! 2. Loads the ROM via [`SutAdapter::load`].
//! 3. Runs `frames` frames via [`SutAdapter::step`].
//! 4. Captures `Cart::save_mapper_state()` via the new
//!    `kagami_bridge_save_mapper_state` FFI.
//! 5. Compares the captured body against the golden file
//!    `fixtures/golden_mapper/<name>.bin` (16-byte header + body):
//!    - missing golden → SKIP (allowed; the C++ harness treats it the same)
//!    - header magic/version/size mismatch → FAIL
//!    - body size mismatch → FAIL
//!    - byte-diff at offset j → FAIL
//!    - byte-identical → PASS
//!
//! Mirrors the C++ behaviour at
//! `tests/core/mapper_byte_diff_test.cpp` (169-case table + SKIP/FAIL
//! classification). Exit 0 iff every non-skipped case passes.

use std::path::Path;

use crate::adapter::trait_def::{InputSpec, SutAdapter};
use crate::core::QaError;

/// Size of the golden header (magic 8 + version 4 + body_size 4).
///
/// Re-exported from [`crate::runner::test_helpers`] (shared utilities —
/// the Rust equivalent of `tests/core/test_helpers.h`).
pub use crate::runner::test_helpers::{
    GOLDEN_HEADER_SIZE as HEADER_SIZE, GOLDEN_MAGIC as MAGIC, GOLDEN_VERSION as VERSION,
    resolve_rom_path, validate_golden_header,
};

/// One entry in the mapper test table (mirrors `RomTestCase`
/// in `tests/core/mapper_byte_diff_test.cpp:54-246`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomMapperCase {
    pub filename: String,
    pub name: String,
    pub frames: u32,
}

/// The canonical 175-entry table from `mapper_byte_diff_test.cpp`.
///
/// Order, names and frame budgets are byte-identical to the C++ array
/// (including the duplicated MMC3-pirate entries that appear in both the
/// Phase E.2 step-5 block and the step-9.5 block — parity requires the
/// same iteration order).
pub fn mapper_cases() -> &'static [RomMapperCase] {
    use std::sync::OnceLock;
    static CELL: OnceLock<Vec<RomMapperCase>> = OnceLock::new();
    // P3 protocol A1: the table is composed from per-family modules
    // (see runner/mapper_cases/mod.rs).  The migrated block still comes
    // first, in its frozen order.
    CELL.get_or_init(crate::runner::mapper_cases::all)
}

/// Outcome of comparing one ROM's live mapper state against its golden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapperCaseVerdict {
    Pass { body_size: u32 },
    /// Golden file not present (or empty on both sides) — allowed, not a
    /// regression (mirrors the C++ `[SKIP]` classification).
    Skip,
    Fail { reason: String },
}

/// Outcome of running the mapper_byte_diff harness once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MapperDiffOutcome {
    pub total: usize,
    pub passed: usize,
    pub skipped: usize,
    pub failed: usize,
    /// (case name, reason) for every failure, in iteration order.
    pub failures: Vec<(String, String)>,
    /// The goldens a `Generate` run captured, in iteration order.
    pub generated: Vec<GeneratedGolden>,
}

// ---------------------------------------------------------------------------
// Golden file I/O
// ---------------------------------------------------------------------------

/// Read a golden file. Returns `None` on error / not found.
fn read_golden_file(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let path = dir.join(format!("{}.bin", name));
    std::fs::read(path).ok()
}

/// Write a golden file: the 16-byte header (magic + version + body size)
/// followed by the body bytes.
///
/// The header layout is the engine's contract, not the harness's: it is the
/// same one `validate_golden_header` checks and the same one the retired C++
/// harness wrote, so a golden captured here is byte-identical to one captured
/// by the old tool.
pub fn write_golden_file(dir: &Path, name: &str, body: &[u8]) -> std::io::Result<()> {
    use crate::runner::test_helpers::{GOLDEN_HEADER_SIZE, GOLDEN_MAGIC, GOLDEN_VERSION};

    let mut data = Vec::with_capacity(GOLDEN_HEADER_SIZE + body.len());
    data.extend_from_slice(&GOLDEN_MAGIC);
    data.extend_from_slice(&GOLDEN_VERSION.to_le_bytes());
    data.extend_from_slice(&(body.len() as u32).to_le_bytes());
    data.extend_from_slice(body);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(format!("{}.bin", name)), &data)
}

/// What the harness does with the golden files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoldenMode {
    /// Compare the live body against the golden (the historical behaviour).
    Verify,
    /// Capture the live body of the named cases into the golden directory.
    ///
    /// Only the **named** cases are captured, and only when their golden
    /// file does not exist yet: an existing golden is never overwritten, so a
    /// capture run can never silently replace a frozen baseline. The empty
    /// name list is rejected by the caller — a blanket "capture everything
    /// that is missing" would quietly turn every skipped case into a pass and
    /// move the frozen baseline without anybody deciding to.
    Generate(Vec<String>),
}

/// One case the harness captured during a `Generate` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedGolden {
    pub name: String,
    pub body_size: usize,
}

// ---------------------------------------------------------------------------
// Mapper-state abstraction. Same pattern as FrameSource / StateSnapshot:
// NOT a SutAdapter method (Stage-3 freeze), so we define a separate trait
// that Fceux11DirectAdapter implements via the new
// kagami_bridge_save_mapper_state FFI.
// ---------------------------------------------------------------------------

/// Snapshot the current cart's mapper state into a freshly allocated
/// byte buffer (the body of the golden file, excluding the 16-byte
/// header).
pub trait MapperStateSource {
    fn snapshot_mapper_state(&self) -> Result<Vec<u8>, QaError>;

    /// Per-ROM engine teardown+re-init. Default no-op (mock adapters in
    /// unit tests). `Fceux11DirectAdapter` overrides this to call
    /// `kagami_bridge_full_reset`, mirroring the C++ harness's per-case
    /// `core_init()`/`core_shutdown()` cycle.
    fn reset_fresh(&mut self) -> Result<(), QaError> {
        Ok(())
    }
}

#[cfg(feature = "direct-adapter")]
impl MapperStateSource for crate::adapter::direct::Fceux11DirectAdapter {
    fn snapshot_mapper_state(&self) -> Result<Vec<u8>, QaError> {
        // First call asks for the size (cap=0), then allocate + fetch.
        let mut written: u32 = 0;
        let rc = unsafe { kagami_bridge_save_mapper_state(std::ptr::null_mut(), 0, &mut written) };
        if rc != 0 {
            return Err(QaError::unsupported(format!(
                "kagami_bridge_save_mapper_state (size probe) failed: rc={}",
                rc
            )));
        }
        let mut buf = vec![0u8; written as usize];
        if written > 0 {
            let rc2 =
                unsafe { kagami_bridge_save_mapper_state(buf.as_mut_ptr(), written, &mut written) };
            if rc2 != 0 {
                return Err(QaError::unsupported(format!(
                    "kagami_bridge_save_mapper_state (fetch) failed: rc={}",
                    rc2
                )));
            }
            buf.truncate(written as usize);
        }
        Ok(buf)
    }

    fn reset_fresh(&mut self) -> Result<(), QaError> {
        self.full_reset()
    }
}

#[cfg(feature = "direct-adapter")]
unsafe extern "C" {
    fn kagami_bridge_save_mapper_state(dst: *mut u8, cap: u32, written_out: *mut u32) -> i32;
}

// ---------------------------------------------------------------------------
// Per-ROM collection + comparison
// ---------------------------------------------------------------------------

/// Drive one case: fresh engine → load → run N frames → capture mapper
/// state. Returns the captured body, or `Err` on load/step failure.
fn collect_mapper_state<A>(
    adapter: &mut A,
    case: &RomMapperCase,
    workdir: &Path,
) -> Result<Vec<u8>, QaError>
where
    A: SutAdapter + MapperStateSource,
{
    adapter.reset_fresh()?;
    let rom_path = resolve_rom_path(workdir, &case.filename);
    let spec = InputSpec {
        rom_path: Some(rom_path.to_string_lossy().to_string()),
        script_path: None,
        frames: case.frames,
        probe_addr: 0x6000,
        reset_after: -1,
        sut_input: None,
    };
    adapter.load(&spec)?;
    for _ in 0..case.frames {
        adapter.step()?;
    }
    adapter.snapshot_mapper_state()
}

/// Compare one case's live body against its golden file.
fn classify_case<A>(
    adapter: &mut A,
    case: &RomMapperCase,
    workdir: &Path,
    golden_dir: &Path,
) -> MapperCaseVerdict
where
    A: SutAdapter + MapperStateSource,
{
    let body = match collect_mapper_state(adapter, case, workdir) {
        Ok(b) => b,
        Err(_) => {
            // C++ prints "[FAIL] <name>: core_init/load_rom failed".
            return MapperCaseVerdict::Fail {
                reason: "core_init or load_rom failed".into(),
            };
        }
    };

    let golden = match read_golden_file(golden_dir, &case.name) {
        None => return MapperCaseVerdict::Skip,
        Some(g) => g,
    };

    let expected_body_size = match validate_golden_header(&golden) {
        Err(reason) => {
            return MapperCaseVerdict::Fail {
                reason: format!("golden header validation failed: {}", reason),
            };
        }
        Ok(sz) => sz,
    };

    if body.len() != expected_body_size as usize {
        return MapperCaseVerdict::Fail {
            reason: format!(
                "body size {} (golden expects {})",
                body.len(),
                expected_body_size
            ),
        };
    }

    if expected_body_size == 0 {
        // Both sides are empty: pass-through (C++ `[SKIP]`).
        return MapperCaseVerdict::Skip;
    }

    for j in 0..expected_body_size as usize {
        if body[j] != golden[HEADER_SIZE + j] {
            return MapperCaseVerdict::Fail {
                reason: format!(
                    "byte-diff at offset {} (live=0x{:02X}, golden=0x{:02X})",
                    j, body[j], golden[HEADER_SIZE + j]
                ),
            };
        }
    }

    MapperCaseVerdict::Pass {
        body_size: expected_body_size,
    }
}

/// Run the full harness against the golden directory.
pub fn run_regression<A>(
    adapter: &mut A,
    workdir: &Path,
    golden_dir: &Path,
) -> MapperDiffOutcome
where
    A: SutAdapter + MapperStateSource,
{
    run_regression_mode(adapter, workdir, golden_dir, &GoldenMode::Verify)
}

/// Run the harness in the given mode.
///
/// In [`GoldenMode::Generate`] mode the named cases are captured into the
/// golden directory and **not** compared: the outcome reports them as
/// "passed" so the exit code stays 0, and the generated list says exactly
/// what was written.
pub fn run_regression_mode<A>(
    adapter: &mut A,
    workdir: &Path,
    golden_dir: &Path,
    mode: &GoldenMode,
) -> MapperDiffOutcome
where
    A: SutAdapter + MapperStateSource,
{
    let mut outcome = MapperDiffOutcome::default();
    match mode {
        // A capture run's "total" is the number of cases it was asked to
        // capture, not the size of the whole table.
        GoldenMode::Verify => outcome.total = mapper_cases().len(),
        GoldenMode::Generate(names) => {
            outcome.total = mapper_cases()
                .iter()
                .filter(|c| names.iter().any(|n| n == &c.name))
                .count();
        }
    }

    for case in mapper_cases() {
        if let GoldenMode::Generate(names) = mode {
            if !names.iter().any(|n| n == &case.name) {
                continue;
            }
            match capture_golden(adapter, case, workdir, golden_dir) {
                Ok(info) => {
                    outcome.passed += 1;
                    outcome.generated.push(info);
                }
                Err(reason) => {
                    outcome.failed += 1;
                    outcome.failures.push((case.name.clone(), reason));
                }
            }
            continue;
        }
        match classify_case(adapter, case, workdir, golden_dir) {
            MapperCaseVerdict::Pass { .. } => outcome.passed += 1,
            MapperCaseVerdict::Skip => outcome.skipped += 1,
            MapperCaseVerdict::Fail { reason } => {
                outcome.failed += 1;
                outcome.failures.push((case.name.clone(), reason));
            }
        }
    }
    outcome
}

/// Capture one case's live mapper-state body into the golden directory.
///
/// An existing golden is never overwritten: the capture exists to fill a
/// **gap** (a board with no anchor at all), not to re-baseline a board that
/// already has one.
fn capture_golden<A>(
    adapter: &mut A,
    case: &RomMapperCase,
    workdir: &Path,
    golden_dir: &Path,
) -> Result<GeneratedGolden, String>
where
    A: SutAdapter + MapperStateSource,
{
    let path = golden_dir.join(format!("{}.bin", case.name));
    if path.exists() {
        return Err(format!(
            "the golden {} already exists; a capture never overwrites one",
            path.display()
        ));
    }
    let body = collect_mapper_state(adapter, case, workdir)
        .map_err(|_| "core_init or load_rom failed".to_string())?;
    if body.is_empty() {
        return Err(
            "the board produced an empty mapper-state body (no anchor can be built from it)"
                .to_string(),
        );
    }
    write_golden_file(golden_dir, &case.name, &body)
        .map_err(|e| format!("cannot write the golden: {e}"))?;
    Ok(GeneratedGolden {
        name: case.name.clone(),
        body_size: body.len(),
    })
}

/// Format the harness summary the way the C++ harness prints it.
pub fn format_summary(outcome: &MapperDiffOutcome) -> String {
    let mut s = String::new();
    s.push_str("=== Summary ===\n");
    s.push_str(&format!("Total:     {}\n", outcome.total));
    s.push_str(&format!("Passed:    {}\n", outcome.passed));
    s.push_str(&format!("Skipped:   {}\n", outcome.skipped));
    s.push_str(&format!("Failed:    {}\n", outcome.failed));
    for (name, reason) in &outcome.failures {
        s.push_str(&format!("  [FAIL] {}: {}\n", name, reason));
    }
    for g in &outcome.generated {
        s.push_str(&format!(
            "  [GENERATED] {}: {} body bytes\n",
            g.name, g.body_size
        ));
    }
    s.push_str(&format!(
        "RESULT:    {}\n",
        if outcome.failed == 0 { "PASS" } else { "FAIL" }
    ));
    s
}

pub fn regression_exit_code(outcome: &MapperDiffOutcome) -> i32 {
    if outcome.failed == 0 {
        0
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use crate::adapter::trait_def::{InputSpec, SutAdapter, TestResult};
    use crate::core::{ErrorKind, QaConfig, QaError};
    use crate::manifest::schema::TestManifest;

    /// Mock adapter with a fixed mapper-state body, counting calls.
    struct MockAdapter {
        body: Vec<u8>,
        load_calls: u32,
        step_count: u32,
        reset_fresh_calls: u32,
        fail_load: bool,
    }

    impl MockAdapter {
        fn new(body: Vec<u8>) -> Self {
            Self {
                body,
                load_calls: 0,
                step_count: 0,
                reset_fresh_calls: 0,
                fail_load: false,
            }
        }
    }

    impl SutAdapter for MockAdapter {
        fn init(&self, _config: &QaConfig) -> Result<(), QaError> {
            Ok(())
        }
        fn run_test(&self, _test: &TestManifest) -> Result<TestResult, QaError> {
            unimplemented!()
        }
        fn load(&mut self, input: &InputSpec) -> Result<(), QaError> {
            self.load_calls += 1;
            if self.fail_load {
                return Err(QaError {
                    kind: ErrorKind::TestExecFailed,
                    message: "mock load failure".into(),
                });
            }
            let _ = input;
            Ok(())
        }
        fn step(&mut self) -> Result<(), QaError> {
            self.step_count += 1;
            Ok(())
        }
        fn read_oracle_probe(&self, _addr: u32) -> Result<u8, QaError> {
            Ok(0)
        }
        fn reset(&mut self) -> Result<(), QaError> {
            Ok(())
        }
    }

    impl MapperStateSource for MockAdapter {
        fn snapshot_mapper_state(&self) -> Result<Vec<u8>, QaError> {
            Ok(self.body.clone())
        }
        fn reset_fresh(&mut self) -> Result<(), QaError> {
            self.reset_fresh_calls += 1;
            Ok(())
        }
    }

    fn golden_path() -> PathBuf {
        // CARGO_MANIFEST_DIR → src/rust/crates/kagami-qa; up 4 → root.
        let manifest_dir =
            std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| String::from("."));
        PathBuf::from(manifest_dir)
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("golden_mapper")
    }

    fn write_golden(dir: &Path, name: &str, body: &[u8]) {
        std::fs::create_dir_all(dir).unwrap();
        let mut data = Vec::with_capacity(HEADER_SIZE + body.len());
        data.extend_from_slice(&MAGIC);
        data.extend_from_slice(&VERSION.to_le_bytes());
        data.extend_from_slice(&(body.len() as u32).to_le_bytes());
        data.extend_from_slice(body);
        std::fs::write(dir.join(format!("{}.bin", name)), data).unwrap();
    }

    // ---------------- Golden header validation --------------------------

    #[test]
    fn golden_header_valid() {
        let mut data = Vec::new();
        data.extend_from_slice(&MAGIC);
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(&[1, 2, 3]);
        assert_eq!(validate_golden_header(&data), Ok(3));
    }

    #[test]
    fn golden_header_bad_magic() {
        let mut data = vec![0u8; 20];
        data[0] = b'X';
        assert!(validate_golden_header(&data).is_err());
    }

    #[test]
    fn golden_header_bad_version() {
        let mut data = Vec::new();
        data.extend_from_slice(&MAGIC);
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        assert!(validate_golden_header(&data).is_err());
    }

    #[test]
    fn golden_header_size_mismatch() {
        let mut data = Vec::new();
        data.extend_from_slice(&MAGIC);
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&5u32.to_le_bytes()); // claims 5, has 0
        assert!(validate_golden_header(&data).is_err());
    }

    // ---------------- Classification -------------------------------------

    #[test]
    fn classify_pass_when_body_matches() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_pass");
        let _ = std::fs::remove_dir_all(&tmp);
        write_golden(&tmp, "nrom", &[0xDE, 0xAD, 0xBE, 0xEF]);
        let mut a = MockAdapter::new(vec![0xDE, 0xAD, 0xBE, 0xEF]);
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "nrom".into(),
            frames: 60,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        assert_eq!(
            v,
            MapperCaseVerdict::Pass { body_size: 4 }
        );
        assert_eq!(a.step_count, 60);
        assert_eq!(a.reset_fresh_calls, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_skip_when_golden_missing() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_skip");
        let _ = std::fs::remove_dir_all(&tmp);
        let mut a = MockAdapter::new(vec![1, 2, 3]);
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "no_such_mapper".into(),
            frames: 60,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        assert_eq!(v, MapperCaseVerdict::Skip);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_fail_on_byte_diff() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_diff");
        let _ = std::fs::remove_dir_all(&tmp);
        write_golden(&tmp, "mmc1", &[1, 2, 3, 4]);
        let mut a = MockAdapter::new(vec![1, 2, 0xFF, 4]);
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "mmc1".into(),
            frames: 60,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        match v {
            MapperCaseVerdict::Fail { reason } => {
                assert!(reason.contains("byte-diff at offset 2"));
            }
            other => panic!("expected Fail, got {:?}", other),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_fail_on_body_size_mismatch() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_size");
        let _ = std::fs::remove_dir_all(&tmp);
        write_golden(&tmp, "vrc6", &[1, 2, 3]);
        let mut a = MockAdapter::new(vec![1, 2, 3, 4]);
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "vrc6".into(),
            frames: 90,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        assert!(matches!(v, MapperCaseVerdict::Fail { .. }));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_fail_on_load_error() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_load");
        let _ = std::fs::remove_dir_all(&tmp);
        let mut a = MockAdapter::new(vec![]);
        a.fail_load = true;
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "nrom".into(),
            frames: 60,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        assert!(matches!(v, MapperCaseVerdict::Fail { .. }));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_skip_on_empty_body_both_sides() {
        let tmp = std::env::temp_dir().join("kagami_mapper_test_empty");
        let _ = std::fs::remove_dir_all(&tmp);
        write_golden(&tmp, "empty", &[]);
        let mut a = MockAdapter::new(vec![]);
        let case = RomMapperCase {
            filename: "fixtures/x.nes".into(),
            name: "empty".into(),
            frames: 60,
        };
        let v = classify_case(&mut a, &case, Path::new("."), &tmp);
        assert_eq!(v, MapperCaseVerdict::Skip);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ---------------- Table integrity ------------------------------------

    #[test]
    fn table_matches_cxx_count() {
        // The C++ tests[] array had 175 entries (including the duplicated
        // MMC3-pirate rows present in both step-5 and step-9.5 blocks).
        // External MMC3 board plan P0 added mapper 199 (an MMC3-family board
        // that had no case at all) ⇒ 176.
        assert_eq!(mapper_cases().len(), 176);
    }

    #[test]
    fn table_order_is_frozen() {
        // P3 protocol A1 moved the 176 pre-split cases into
        // runner/mapper_cases/migrated.rs.  The order is part of the
        // contract (the C++ table and the frame budgets are in lockstep
        // with it): this string was captured before the split.
        const EXPECTED: &str = "nrom,mmc1,mmc3,vrc6,uxrom,cnrom,axrom,colordreams,gnrom,vrc2and4,vrc7,mmc5,cprom,mapper28,mapper32,mapper33,mapper34,mapper36,mapper38,mapper40,mapper41,mapper42,mapper43,mapper46,mapper50,vrc22,vrc23,vrc25,mapper12,mapper37,mapper44,mapper45,mapper47,mapper49,mapper52,mapper74,mapper105,mapper114,mapper115,mapper116,mapper118,mapper119,mapper165,mapper205,mapper245,mapper249,mapper250,mapper254,mapper406,mapper192,mapper194,mapper195,mapper198,mmc2,mmc4,mapper15,mapper48,bandai,mapper18,vrc6var26,mapper70,mapper78,mapper86,mapper87,mapper89,mapper94,mapper97,mapper51,mapper57,mapper61,mapper62,mapper64,mapper65,mapper67,mapper68,mapper71,mapper72,mapper73,mapper75,mapper77,mapper79,mapper80,mapper82,mapper90,mapper91,mapper92,mapper93,mapper96,mapper99,mapper53,mapper58,mapper60,mapper76,mapper95,mapper88,mapper6,mapper17,mapper19,mapper210,mapper105,mapper114,mapper115,mapper116,mapper118,mapper119,mapper165,mapper192,mapper194,mapper195,mapper198,mapper205,mapper245,mapper249,mapper250,mapper254,mapper406,mapper69,mapper206,mapper59,mapper103,mapper106,mapper108,mapper112,mapper117,mapper120,mapper121,mapper151,mapper156,mapper177,mapper178,mapper111,mapper123,mapper125,mapper132,mapper133,mapper136,mapper137,mapper138,mapper139,mapper141,mapper142,mapper143,mapper145,mapper146,mapper147,mapper148,mapper149,mapper150,mapper160,mapper162,mapper163,mapper164,mapper166,mapper167,mapper168,mapper170,mapper172,mapper173,mapper175,mapper176,mapper181,mapper183,mapper185,mapper186,mapper187,mapper188,mapper189,mapper190,mapper193,mapper199,mapper14,mapper27,mapper30,mapper31,mapper35,mapper83";
        let got = mapper_cases()
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(got, EXPECTED, "the byte-diff case order changed");
    }

    #[test]
    fn table_names_unique_except_known_dupes() {
        let names = mapper_cases().iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        // The 19 duplicated names are exactly the MMC3-pirate set.
        let mut seen = std::collections::HashMap::new();
        let mut dupes = Vec::new();
        for n in &names {
            let e = seen.entry(*n).or_insert(0u32);
            *e += 1;
        }
        for (n, c) in &seen {
            if *c > 1 {
                dupes.push(*n);
            }
        }
        // 16 names appear twice (105/114/115/116/118/119/165/192/194/195/
        // 198/205/245/249/250/254/406 → that's 17; 192/194/195/198 appear
        // in step-6 AND step-9.5 → 4 more pairs). We only assert the
        // duplicates are within the MMC3-pirate family.
        for d in &dupes {
            assert!(
                d.starts_with("mapper")
                    && matches!(
                        *d,
                        "mapper105" | "mapper114" | "mapper115" | "mapper116" | "mapper118"
                            | "mapper119" | "mapper165" | "mapper192" | "mapper194"
                            | "mapper195" | "mapper198" | "mapper205" | "mapper245"
                            | "mapper249" | "mapper250" | "mapper254" | "mapper406"
                    ),
                "unexpected duplicate: {}",
                d
            );
        }
    }

    // ---------------- Real fixture smoke ---------------------------------

    #[test]
    fn real_golden_dir_present() {
        let gp = golden_path();
        if !gp.exists() {
            eprintln!("skipping: golden_mapper not checked out at {}", gp.display());
            return;
        }
        let entries = std::fs::read_dir(&gp).unwrap().count();
        assert!(entries >= 150, "expected >=150 goldens, found {}", entries);
    }
}
