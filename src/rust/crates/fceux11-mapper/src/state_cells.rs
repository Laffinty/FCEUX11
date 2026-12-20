//! MMC3 framework expansion P1-b — shared state cells.
//!
//! Legacy MMC3 boards expose a variable number of small state blocks to the
//! savestate engine with `AddExState(ptr, len, 0, tag)` (`EXPR`, `KTEX`,
//! `CMDI`, `PPUC`, `CHRR`, ...). Before rev 5 the ABI had two fixed slots
//! (`latche_ptr` / `dipswitch_ptr`). `StateCells` generalises that to a
//! bounded table of up to `MAX_CELLS` cells:
//!
//! * every cell owns its heap buffer, so the address handed to C++ stays
//!   stable for the whole context lifetime (the savestate loader writes
//!   straight through it);
//! * tags are kept in insertion order — the chunk order in a savestate is part
//!   of the format;
//! * beyond `MAX_CELLS` the table refuses the cell rather than growing.
//!
//! `latche` and `dipswitch` stay as their own fields (r4 = a: the three
//! existing families do not change ABI).
//!
//! Process-level cells (`mmc3opts` / `isRevB`) are a separate mechanism:
//! they are process-global, survive every context close, and are **not**
//! registered as ex-state. They are exposed only through
//! `fceux11_mapper_process_cell`.

use core::cell::UnsafeCell;
use core::ffi::c_char;

/// Serialises the tests that touch the process-level cells (they are process
/// wide by design, so parallel tests would race on the initial values).
#[cfg(test)]
pub(crate) static PROCESS_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Maximum number of per-context cells (Q4 = a; calibrated against the 41
/// MMC3 Initi in P0: the widest board has 15+ labels, with the table capped
/// well below the plan's 24 limit).
pub const MAX_CELLS: usize = 24;

/// One cell as it crosses the C ABI. Mirrors `PlanOp`'s style: fixed layout,
/// pinned by `std::mem` tests here and `static_assert`s in
/// `src/mapper_rust_exec.cpp`.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct MapperCell {
    /// Stable address of the cell's bytes.
    pub ptr: *mut u8,
    /// Length of the cell in bytes.
    pub len: u32,
    pub _pad: u32,
    /// NUL-terminated tag, borrowed from the Rust-side static string.
    pub tag: *const c_char,
}

/// Why a cell could not be added.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CellError {
    /// The table already holds `MAX_CELLS` cells.
    TooManyCells,
    /// A zero-length cell or a tag without a trailing NUL.
    BadCell,
}

struct OwnedCell {
    buf: Box<[u8]>,
    tag: &'static [u8],
    /// Length exposed to C++ (`MapperCell::len` / `AddExState`).  The backing
    /// buffer may be larger: MMC3 boards expose only the legacy `AddExState`
    /// byte count for `EXPR` (1/2/3/4/5) while the C++ read handlers and the
    /// Rust state machine address the full 8-byte `EXPREGS` register file.
    exposed_len: usize,
}

/// A bounded, order-preserving table of shared state cells.
pub struct StateCells {
    cells: Vec<OwnedCell>,
}

impl Default for StateCells {
    fn default() -> Self {
        Self::new()
    }
}

impl StateCells {
    pub const fn new() -> Self {
        Self { cells: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Add a zero-initialised cell of `len` bytes with a NUL-terminated
    /// static tag. Returns the stable address of the cell's bytes.
    ///
    /// The address stays valid until the `StateCells` is dropped; adding more
    /// cells never moves an existing cell's bytes.
    pub fn add(&mut self, tag: &'static [u8], len: usize) -> Result<*mut u8, CellError> {
        self.add_view(tag, len, len)
    }

    /// Add a cell whose exposed length (`len`, what C++ registers with
    /// `AddExState`) is smaller than its backing capacity.
    ///
    /// `len` is the savestate chunk length and the value reported by
    /// `build_ffi`; `capacity` is how many bytes the cell owns (always >= len)
    /// so a C++ read handler can address bytes past the saved prefix (MMC3's
    /// `EXPREGS[2]`/`[5]`, which legacy never saves but keeps in the same
    /// global array).
    pub fn add_view(
        &mut self,
        tag: &'static [u8],
        len: usize,
        capacity: usize,
    ) -> Result<*mut u8, CellError> {
        if len == 0 || capacity < len || tag.last().copied() != Some(0) {
            return Err(CellError::BadCell);
        }
        if self.cells.len() >= MAX_CELLS {
            return Err(CellError::TooManyCells);
        }
        let mut buf = vec![0u8; capacity].into_boxed_slice();
        let ptr = buf.as_mut_ptr();
        self.cells.push(OwnedCell {
            buf,
            tag,
            exposed_len: len,
        });
        Ok(ptr)
    }

    /// Stable address of cell `index`, if it exists.
    pub fn ptr_at(&self, index: usize) -> Option<*mut u8> {
        self.cells
            .get(index)
            .map(|c| c.buf.as_ptr() as *mut u8)
    }

    /// Length of cell `index`, if it exists.
    pub fn len_at(&self, index: usize) -> Option<u32> {
        self.cells.get(index).map(|c| c.exposed_len as u32)
    }

    /// Backing capacity of cell `index` (>= `len_at`).
    pub fn capacity_at(&self, index: usize) -> Option<u32> {
        self.cells.get(index).map(|c| c.buf.len() as u32)
    }

    /// Tag bytes (without counting the NUL in lengths) of cell `index`.
    pub fn tag_at(&self, index: usize) -> Option<&'static [u8]> {
        self.cells.get(index).map(|c| c.tag)
    }

    /// Build the contiguous C ABI table, preserving insertion order.
    ///
    /// The returned table is owned by the caller (the context stores it for
    /// the life of the context), so its base address is stable too.
    pub fn build_ffi(&self) -> Box<[MapperCell]> {
        self.cells
            .iter()
            .map(|c| MapperCell {
                ptr: c.buf.as_ptr() as *mut u8,
                len: c.exposed_len as u32,
                _pad: 0,
                tag: c.tag.as_ptr() as *const c_char,
            })
            .collect::<Vec<_>>()
            .into_boxed_slice()
    }
}

// ---------------------------------------------------------------------------
// Process-level cells (Q5 = a): shared across contexts, never freed on close,
// never registered as ex-state.
// ---------------------------------------------------------------------------

/// Process-cell id for legacy `mmc3opts` (`uint8`, initial 0).
pub const PROCESS_CELL_MMC3OPTS: u32 = 0;
/// Process-cell id for legacy `isRevB` (`int`, initial 1).
pub const PROCESS_CELL_ISREVB: u32 = 1;
/// Number of process cells defined by this ABI revision.
pub const PROCESS_CELL_COUNT: u32 = 2;

#[repr(transparent)]
struct ProcessCell<T>(UnsafeCell<T>);

// SAFETY: the emulator is single-threaded on this path; the cell exists so
// C++ can hold a stable address, not for concurrent access. The same pattern
// the legacy C++ statics used.
unsafe impl<T> Sync for ProcessCell<T> {}

static MMC3OPTS_CELL: ProcessCell<u8> = ProcessCell(UnsafeCell::new(0));
static ISREVB_CELL: ProcessCell<i32> = ProcessCell(UnsafeCell::new(1));

/// Address and byte length of process cell `id`, or (null, 0) when unknown.
pub fn process_cell(id: u32) -> (*mut u8, u32) {
    match id {
        PROCESS_CELL_MMC3OPTS => (MMC3OPTS_CELL.0.get() as *mut u8, 1),
        PROCESS_CELL_ISREVB => (ISREVB_CELL.0.get() as *mut u8, core::mem::size_of::<i32>() as u32),
        _ => (core::ptr::null_mut(), 0),
    }
}

/// Stable address of the Rust-owned process cell `mmc3opts` (legacy
/// `uint8 mmc3opts`). Used by future MMC3 board code; legacy C++ reaches the
/// same address through `fceux11_mapper_process_cell`.
pub fn mmc3opts_ptr() -> *mut u8 {
    MMC3OPTS_CELL.0.get() as *mut u8
}

/// Stable address of the Rust-owned process cell `isRevB` (legacy
/// `static int isRevB = 1`).
pub fn isrevb_ptr() -> *mut u8 {
    ISREVB_CELL.0.get() as *mut u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const T_EXPR: &[u8] = b"EXPR\0";
    const T_KTEX: &[u8] = b"KTEX\0";
    const T_CHRR: &[u8] = b"CHRR\0";

    #[test]
    fn the_cell_layout_is_stable() {
        assert_eq!(core::mem::size_of::<MapperCell>(), 24);
        assert_eq!(core::mem::align_of::<MapperCell>(), 8);
        assert_eq!(core::mem::offset_of!(MapperCell, ptr), 0);
        assert_eq!(core::mem::offset_of!(MapperCell, len), 8);
        assert_eq!(core::mem::offset_of!(MapperCell, tag), 16);
    }

    #[test]
    fn the_table_is_bounded_at_max_cells() {
        assert_eq!(MAX_CELLS, 24);
        let mut cells = StateCells::new();
        for i in 0..MAX_CELLS {
            let tag: &'static [u8] = if i % 2 == 0 { T_EXPR } else { T_KTEX };
            assert!(cells.add(tag, 1).is_ok(), "cell {i} must fit");
        }
        assert_eq!(cells.len(), MAX_CELLS);
        assert_eq!(cells.add(T_CHRR, 1), Err(CellError::TooManyCells));
        assert_eq!(cells.len(), MAX_CELLS);
    }

    #[test]
    fn a_zero_length_cell_or_unterminated_tag_is_refused() {
        let mut cells = StateCells::new();
        assert_eq!(cells.add(T_EXPR, 0), Err(CellError::BadCell));
        assert_eq!(cells.add(b"EXPR", 1), Err(CellError::BadCell));
        assert_eq!(cells.len(), 0);
    }

    #[test]
    fn cell_addresses_are_stable_across_growth_and_table_builds() {
        let mut cells = StateCells::new();
        let first = cells.add(T_EXPR, 4).unwrap();
        let second = cells.add(T_KTEX, 1).unwrap();
        // Adding more cells reallocates the Vec of cell descriptors, not the
        // heap buffers the pointers refer to.
        for _ in 0..20 {
            cells.add(T_CHRR, 2).unwrap();
        }
        assert_eq!(cells.ptr_at(0), Some(first));
        assert_eq!(cells.ptr_at(1), Some(second));
        let table = cells.build_ffi();
        assert_eq!(table[0].ptr as *mut u8, first);
        assert_eq!(table[1].ptr as *mut u8, second);
        assert_eq!(table.len(), 22);
        // The bytes are shared, not copied.
        unsafe { *first = 0x5A };
        unsafe { *second = 0x77 };
        assert_eq!(unsafe { *table[0].ptr }, 0x5A);
        let table2 = cells.build_ffi();
        assert_eq!(unsafe { *table2[1].ptr }, 0x77);
        // Rebuilding the FFI table does not move the cells either.
        assert_eq!(table2[0].ptr as *mut u8, first);
        assert_eq!(table2[1].ptr as *mut u8, second);
    }

    #[test]
    fn tag_order_is_insertion_order() {
        let mut cells = StateCells::new();
        cells.add(T_KTEX, 1).unwrap();
        cells.add(T_EXPR, 5).unwrap();
        cells.add(T_CHRR, 2).unwrap();
        let table = cells.build_ffi();
        let tag_bytes = |cell: &MapperCell| -> Vec<u8> {
            let mut out = Vec::new();
            let mut p = cell.tag as *const u8;
            loop {
                let b = unsafe { *p };
                if b == 0 {
                    break;
                }
                out.push(b);
                p = unsafe { p.add(1) };
            }
            out
        };
        assert_eq!(tag_bytes(&table[0]), b"KTEX");
        assert_eq!(tag_bytes(&table[1]), b"EXPR");
        assert_eq!(tag_bytes(&table[2]), b"CHRR");
        assert_eq!(table[0].len, 1);
        assert_eq!(table[1].len, 5);
        assert_eq!(table[2].len, 2);
        assert_eq!(table.len(), 3);
    }

    #[test]
    fn process_cells_are_frozen_sized_and_not_exstate() {
        assert_eq!(PROCESS_CELL_MMC3OPTS, 0);
        assert_eq!(PROCESS_CELL_ISREVB, 1);
        assert_eq!(PROCESS_CELL_COUNT, 2);

        let (mmc3opts, len_m) = process_cell(PROCESS_CELL_MMC3OPTS);
        let (isrevb, len_r) = process_cell(PROCESS_CELL_ISREVB);
        assert!(!mmc3opts.is_null());
        assert!(!isrevb.is_null());
        assert_eq!(len_m, 1, "mmc3opts is legacy uint8");
        assert_eq!(len_r, 4, "isRevB is legacy int");
        assert_eq!(mmc3opts as *mut u8, mmc3opts_ptr());
        assert_eq!(isrevb as *mut u8, isrevb_ptr());

        let (bad, bad_len) = process_cell(99);
        assert!(bad.is_null());
        assert_eq!(bad_len, 0);

        // A process cell is not a member of any StateCells table.
        let cells = StateCells::new();
        assert!(cells.is_empty());
    }

    #[test]
    fn process_cells_keep_initial_values_and_survive() {
        let _lock = PROCESS_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (mmc3opts, _) = process_cell(PROCESS_CELL_MMC3OPTS);
        let (isrevb, _) = process_cell(PROCESS_CELL_ISREVB);
        // SAFETY: single-threaded test; save and restore so the test leaves
        // the process globals as it found them (Q5 = a makes them process
        // wide by design).
        let saved_opts = unsafe { *mmc3opts };
        let saved_rev = unsafe { *(isrevb as *const i32) };
        assert_eq!(saved_opts, 0, "mmc3opts starts at 0");
        assert_eq!(saved_rev, 1, "isRevB starts at 1 (static int = 1)");
        unsafe {
            *mmc3opts = 0x03;
            *(isrevb as *mut i32) = 0;
        }
        let (again_opts, _) = process_cell(PROCESS_CELL_MMC3OPTS);
        let (again_rev, _) = process_cell(PROCESS_CELL_ISREVB);
        assert_eq!(again_opts, mmc3opts);
        assert_eq!(again_rev, isrevb);
        assert_eq!(unsafe { *mmc3opts }, 0x03);
        assert_eq!(unsafe { *(isrevb as *const i32) }, 0);
        unsafe {
            *mmc3opts = saved_opts;
            *(isrevb as *mut i32) = saved_rev;
        }
    }
}
