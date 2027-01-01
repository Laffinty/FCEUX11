# P3 第 3 批 · Worker D 交付文档（origH11 / origH12 → Rust 后端）

> 状态：已交付（detached worktree `build/wt-3b-d`，基线 `2e24cb1`，不建分支、不 push）。
> 范围：`origH11`（iNES 68 / UNIF NTBROM→68）与 `origH12`（iNES 133,136,137,138,139,141,143,145,146,147,148,149,150,160,243 共 15 面）迁到 Rust 后端。
> 约束：锚未重捕获、golden 未改；A1 名单（含 243）未改；`plan.rs` / `build.rs` / `mapper_rust_exec.cpp` / `ffi.rs` / `mapper_rust_bridge.*` / `mapper_load_test.cpp` / `tests.json` / `mapper_cases/` / `unif_load_test.cpp` / `unif_bmap.h` / 版本号 / CHANGELOG / AGENTS.md / 主计划未改。

---

## 一、族 ↔ 板映射

| 稳定键 | 板文件（trampoline） | Rust 板文件 | 板号 | 说明 |
|---|---|---|---|---|
| `origH11` | `src/boards/68.cpp` | `src/rust/crates/fceux11-mapper/src/boards/h11.rs` | 68 | iNES 68；UNIF `NTBROM` 也映射到 68（`unif.rs` 新增 `NTBROM=68`） |
| `origH12` | `src/boards/sachen.cpp` | `src/rust/crates/fceux11-mapper/src/boards/h12.rs` | 133,136,137,138,139,141,143,145,146,147,148,149,150,160,243 | 15 个 `*_Init` 符号原名保留为 trampoline；同时 15 个 UNIF board_code 在 `unif.rs` 建立映射 |

桥：`src/mapper_p3h_rust.h` / `src/mapper_p3h_rust.cpp`，入口 `fceu11::P3HRustInit(CartInfo* info, uint32_t board)`（另有 Power/Reset/Close/StateRestore 驱动）。

Trampoline 形如 `void X_Init(CartInfo* info) { fceu11::P3HRustInit(info, <literal>); }`：
- `68.cpp`：`Mapper68_Init` → `P3HRustInit(info, 68)`；保留 `kMapper68Register`（`MapperEntryRegister`）。
- `sachen.cpp`：15 个 `*_Init`，每条 `P3HRustInit(info, 133/136/.../243)`；14 个 `MapperEntryRegister`（143 TCA01 无 iNES 板号，仅 UNIF 名）。

## 二、逐族资源

### origH11（board 68）
- state cells（8 个，**全部由 Rust 拥有**）：`WRAM`(8192) / `NT1`(1) / `NT2`(1) / `MIRR`(1) / `PRG`(1) / `KGME`(1) / `CNT`(4) / `CHR`(4)。
- WRAM 填充仍由 C++ 桥做 `FCEU_MemoryRand`（保持 `RAMInitOption` 语义），battery 通过 `addSaveGameBuf`；`apply_begin` 负责映射。
- handler id：读 `kP3H_M68_READ = 232`；写 `kP3H_M68_WRITE_LO=232` / `WRITE_CHR=233` / `WRITE_NT1=234` / `WRITE_NT2=235` / `WRITE_MIR=236` / `WRITE_ROM=237`。
- `meta()` 的 latche/dip 为 null（legacy 68 不设 `info->Latche` / DIP）。

### origH12（sachen 15 面）
| 板号 | Init 符号 | cells（tag(len)） | 写 handler | 读 handler |
|---|---|---|---|---|
| 133 / 145 / 146 / 160 | SA72008 / SA72007 / SA0161M / SA009 | LATC(1) | SA_WRITE (241) | - |
| 136 | TCU02 | LATC(1) | TCU02_WRITE (244) | TCU02_READ (234) |
| 137 / 138 / 139 / 141 | S8259D / B / C / A（type 3/1/2/0） | LATC(8), CMD(1) | S8259_WRITE (240) | - |
| 143 | TCA01 | **无** | 无 | TCA01_READ (235) |
| 147 | TCU01 | LATC(1) | TCU01_WRITE (243) | - |
| 148 / 149 | SA0037 / SA0036 | LATC(1) | SAD_WRITE (242) | - |
| 150 | S74LS374N | LATC(5), CMD(1), DIP(1) | S74LS374N_WRITE (238) | S74LS374N_READ (233) |
| 243 | S74LS374NA | LATC(5), CMD(1) | S74LS374NA_WRITE (239) | - |

- handler 表恰好 `kReads[]`（4 项：232 M68 / 233 374N / 234 TCU02 / 235 TCA01）与 `kWrites[]`（13 项：232..244）。
- **cells 红线**：h12 不新增框架 cell 上限（各面 cell 数 ≤ 24 上限内，最大 150 为 3 个）。
- `meta()` 的 latche/dip 全 null（legacy sachen 从不设 `info->Latche` / DIP）。
- 关键语义保真（已在 h12.rs 注释与测试锁定）：
  - 写地址窗口门控（与 legacy 写 handler 窗口一致）：S74/S8259 `0x4100-0x7FFF`；SA `0x4100-0x5FFF`；SAD `0x8000-0xFFFF`；TCU `0x4100-0xFFFF`；TCA01 无写。
  - S8259 type 0/1/2/3 的 bank 公式与 type 3 每 x 发 `SetChr1(0x400*x)` + `SetChr4(0x1000, ~0)`。
  - 243（S74LS374NA）resync 复用 `sync_n`（NA 的 resync 语义怪癖，legacy 保留）；新增判别测试（先写 case4 使 latch1=2 再 resync）。
  - 150 `sync_n`；150/243 写 cmd 均 `cmd = V & 7`。
  - 136（TCU02）latch=`V+3` 回绕；147（TCU01）原值。
  - 镜像选择：S8259 由 `latch[7] & 1` 决定 `MI_V`，否则 `mirror_sync(latch[7] >> 1)`；S74LS374N/NA 走 `mirror_sync`。

## 三、共享文件精确增量

| 文件 | 增量 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | 在 f49 后新增 `pub mod h11;` / `pub mod h12;`（2 行） |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | 导入 H11/H12；新增 `impl MapperBoard for H11` 与 `impl MapperBoard for H12`；新增 `create_h11` / `create_h12`；`FAMILIES` 表尾追加 h11/h12 两行；测试 names 列表尾部追加 `"h11","h12"` 与 `FAMILIES[29]/[30]` 的 owns 断言 |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | 两处桥名单加入 `src/mapper_p3h_rust.cpp`；新增守卫测试 `orig_h11_boards_are_rust_backed`、`orig_h12_boards_are_rust_backed`、`the_p3h_handler_ids_match_across_languages` |
| `src/rust/crates/fceux11-formats/src/unif.rs` | 新增 16 个 UNIF board_code 映射（NTBROM=68, SA-002=136, SA-0036=149, SA-0037=148, SA-009=160, SA-016-1M=146, SA-72007=145, SA-72008=133, SA-NROM=143, Sachen-74LS374N=150, Sachen-74LS374NA=243, Sachen-8259A=141, Sachen-8259B=138, Sachen-8259C=139, Sachen-8259D=137, TC-U01-1.5M=147）；`UNIF_RUST_BOARD_COUNT` 100→116；断言更新为 `covered==116`、`158-covered==42` |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | 更新为 `matched==61 && unregistered_covered==55`、`covered==116`、`legacy==42` |
| `src/CMakeLists.txt` | `SRC_CORE` 在 `mapper_p3d_rust.cpp` 后追加 `mapper_p3h_rust.cpp`（1 行） |
| `tests/CMakeLists.txt` | 在 `mapper_b3d_anchor_test` 之后、vcpkg PATH 块之前新增 `fceux11_mapper_p3h_migration_test` 目标与 `add_test(NAME mapper_p3h_migration_test ...)`（13 行） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` 追加 `"src/mapper_p3h_rust.cpp"`（1 行）；**未改 `PLAN_BASELINE`** |
| `src/boards/68.cpp` | 裁剪为 `Mapper68_Init` trampoline（保留 GPL 头、原 includes + `#include "mapper_p3h_rust.h"`、`kMapper68Register`） |
| `src/boards/sachen.cpp` | 裁剪为 15 个 trampoline + 14 个 `MapperEntryRegister`（保留 GPL 头、原 includes + `#include "mapper_p3h_rust.h"`） |

**新增文件**
- `src/rust/crates/fceux11-mapper/src/boards/h11.rs`（LF）
- `src/rust/crates/fceux11-mapper/src/boards/h12.rs`（LF）
- `src/mapper_p3h_rust.h` / `src/mapper_p3h_rust.cpp`（LF）
- `tests/f11qa/boards/mapper_p3h_migration_test.cpp`（CRLF；直接 ABI 门禁，4097 checks）
- `docs/plans/agent/P3-3B-D.md`（本文档）

**锚与 golden（只读，未改）**：`tests/f11qa/boards/mapper_b3d_anchor_test.cpp`、`mapper_b3d_anchor_probe.h`、`tests/fixtures/golden_origH11_fingerprint.txt`（45 步）、`golden_origH12_fingerprint.txt`（400 步）。

## 四、门禁读数（最终态复跑）

| 门禁 | 结果 |
|---|---|
| 增量构建 `cmake --build build-agent -j 3` | **EXIT=0**（take 4：801→802 步骤完成；此后仅改测试期望，目标重建 EXIT=0） |
| `ctest -LE perf --output-on-failure -j 2` | **102/102 passed, 0 failed**（首次 102.77 s；还原后最终态复跑 91.61 s；含 `mapper_b3d_anchor_test` / `mapper_p3h_migration_test` / `mapper_unif_table_test`） |
| `cargo test -p fceux11-mapper --lib` | **578 passed / 0 failed** |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | **185 passed / 0 failed**（lib 主套件 185/0，其余子套件 0/5/6/4 全 ok，EXIT=0） |
| `scripts/license_headers/check.py` | **EXIT=0**（scanned 708 / allowed 58 / OK） |
| `scripts/.../gen_unif_board_codes.py --check` | **EXIT=0**（checked 158 names, rust-covered 116, mismatches 0） |
| `mapper_legacy_audit.py --self-test` | M1–M5 PASS，**M6 FAIL（预期，见 §六）** |
| 直接跑 `fceux11_mapper_p3h_migration_test.exe` | **PASSED，checks 4097 / failed 0** |
| 直接跑 `fceux11_mapper_b3d_anchor_test.exe` | **PASSED，452 / 0**（未重捕获，逐字绿） |

## 五、变异清单（实跑：注入 → 红 → 按字节还原 → 绿；共 15 条）

Rust 侧变异用 `cargo test -p fceux11-mapper --lib`（独立 `CARGO_TARGET_DIR=build-agent/cargo-mut`，避免污染 cmake 的 Rust 构建产物）；板文件与跨语言变异见 M13–M15。

| # | 注入点 | 注入 | 判红读数 | 还原后 |
|---|---|---|---|---|
| M1 | h11.rs `read_into` 阈值 | `if next == 1784` → `1783` | `boards::h11::tests::read_counts_and_resyncs_at_1784`（577/1） | 578/0 |
| M2 | h11.rs MIRR bit4 表 | `1 => [nt1, nt1, nt2, nt2]` → `[nt1, nt2, nt1, nt2]` | `boards::h11::tests::mirr_bit4_maps_nametables_into_chr`（577/1） | 578/0 |
| M3 | h11.rs `begin` WRAM cell 长度 | `WRAM_LEN as u32` → `(WRAM_LEN / 2) as u32` | `boards::h11::tests::begin_maps_the_wram_chip`（577/1） | 578/0 |
| M4 | h12.rs SAD 写窗口 | `(0x8000..=0xFFFF)` → `(0x0000..=0xFFFF)` | `boards::h12::tests::sa_write_gate_and_wsync_values`（577/1） | 578/0 |
| M5 | h12.rs `sync_na` chr8 | `lat_r(l, 1)` → `lat_r(l,1)|lat_r(l,3)|lat_r(l,4)` | `boards::h12::tests::s74ls374na_write_logic_and_resync_quirk`（577/1） | 578/0 |
| M6 | h12.rs resync 243 | 把 `Kind::S74ls374N \| Kind::S74ls374NA => self.sync_n(plan)` 拆成 N→`sync_n`、NA→`sync_na` | **首次存活**（原测试 `0x0B\|8 == 0x0B` 不判别）⇒ 补判别测试（先 case4 写 `latch1=2`，resync 期望 `0x02\|8`）⇒ 红 `s74ls374na_write_logic_and_resync_quirk`（577/1） | 578/0 |
| M7 | h12.rs S8259 type3 位偏移 | `<< 4` → `<< 3`（x=1 bank） | `boards::h12::tests::s8259_write_cmd_alias_and_type3_chr_math`（577/1） | 578/0 |
| M8 | h12.rs TCU02 `latch=V+3` | `val.wrapping_add(3)` → `val` | `resync_per_face_and_uninstalled_reset` + `tcu01_and_tcu02_write_logic`（576/2） | 578/0 |
| M9 | h12.rs handler id 常量 | `kP3H_S8259_WRITE: u8 = 240` → `241` | `tests::the_p3h_handler_ids_match_across_languages`（577/1） | 578/0 |
| M10 | h11.rs 1784 读的 chip 字面 | `SetPrg16r, 0, 0x8000` 的 chip `0` → `1` | `boards::h11::tests::read_counts_and_resyncs_at_1784`（577/1） | 578/0 |
| M11 | h12.rs `mirror_sync` case2 | `(0,1,1,1)` → `(0,1,1,0)` | `s74ls374n_write_and_reset` + `s8259_write_cmd_alias_and_type3_chr_math`（576/2） | 578/0 |
| M12 | h12.rs S8259 cmd 落锥 | `wr(self.cmd, val)` → `wr(self.cmd, val & 7)` | **Rust 侧存活**（Rust 单测只看 latch 索引，未看 CMD 全字节）⇒ 由 M15 的 C++ 直接 ABI 门禁兜住 | — |
| M13 | `src/boards/sachen.cpp` trampoline | `P3HRustInit(info, 150)` → `151` | `tests::orig_h12_boards_are_rust_backed`（577/1；cargo-mut） | 578/0 |
| M14 | `src/boards/68.cpp` trampoline | `P3HRustInit(info, 68)` → `67` | `tests::orig_h11_boards_are_rust_backed`（577/1；cargo-mut） | 578/0 |
| M15 | h12.rs S8259 cmd（同 M12 注入）+ 目标重建 | `wr(self.cmd, val)` → `wr(self.cmd, val & 7)` | Rust lib **578/0 存活**；`fceux11_mapper_p3h_migration_test.exe` **FAILED 4093/4**（`FAIL: H12/S8259A/B/C/D: CMD = 0xFF`） | 还原 + 重建 + 复跑：Rust 578/0、迁移测试 **4097/0 PASSED**、锚 452/0 PASSED |

> 说明：M1–M12 的 h11.rs/h12.rs 还原以 `build-agent/mutbak/*.bak` 字节核对（复跑 578/0 确认）；M13–M15 用 `tools.edit` 精确改回原文（`git diff` 对 68.cpp/sachen.cpp 归一为 trampoline 态）。

## 六、遗留问题与交接

1. **`mapper_legacy_audit.py --self-test` M6 失败（预期，归集成者 rebase）**：派活基线 line 90 明确「不要改 `PLAN_BASELINE`，由集成者 rebase」。本批实测值：`ines_rust 167 / ines_legacy 68`；`unif_rust 116 / unif_legacy 42`；`init_rust 231 / init_legacy 110`；`registered_legacy_init 97`；`legacy_files_registered 63`；`legacy_lines 14855`。第 2 批先例（`c2ba5ca`）同样以 5/6 记账。
2. **`tests/f11qa/boards/unif_load_test.cpp` 未改（只报告）**：本批在 `unif.rs` 新增 16 个 UNIF board_code（总覆盖 100→116，`legacy==42`）；`mapper_unif_table_test.cpp` 已同步更新并通过。若集成者要求 `unif_load_test.cpp` 跟踪新覆盖数，需另行纳入（本 worker 禁改该文件）。
3. **锚纪律**：`mapper_b3d_anchor_test` 与两份 golden 未改、未重捕获（禁用 `FCEUX11_MAPPER_B3D_CAPTURE`），逐字绿（452/0）。
4. **迁移测试期望更正记录**：S8259 两处初版期望写错（非 type3 的首个 CHR2 位于 `op[1]` 而非 `op[2]`；`latch[7]` 需奇数才得 `MI_V`，已用 `0xAB`）——以 legacy 源码与锚（golden）为准更正，最终 4097/0。
5. **构建历史**：首次后台增量构建（take 3）因进程运行 1 小时上限被终止（非代码错误，日志止于 364/412 无 error）；take 4 用显式长 timeout 续跑成功（801/802→EXIT=0）。另：`cargo test` 若复用 `build-agent/cargo` 会刷新 Rust 产物时间戳导致 C++ 全量重编（869 步），后续 Rust 测试应使用独立 `CARGO_TARGET_DIR`（如 `build-agent/cargo-mut`）。
6. **未改动的只读项**：`dispatch.rs` 的 `an_unclaimed_board_is_a_bad_spec`（spec(99) 归 A）未改；A1 名单 243 条目未改；`unif_bmap.h` 未改；其它 worker 文件与黄金/计划文档未改；`docs/plans/FCEUX11-mapper全量Rust迁移-P3-3B-迁移派活基线-2027-01-01.md` 保持未跟踪、未纳入本次提交。
