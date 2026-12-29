# P3-2B-pilot 交付文档（origF40 目 222 + origF41 目 471）

> 角色：Worker（P3 第 2 批 · 迁移 pilot）
> 工作树：`build/wt-p3a`（detached worktree，基于 `28ad530`，无分支）
> 提交：① `2422f1e` feat(mapper): migrate origF40 (mapper 222) to the Rust backend (P3 batch 2 pilot) · ② 本提交（origF41 / mapper 471 + 交付文档）
> 稳定键：`origF40`（mapper 222，当前生成器 F37）· `origF41`（mapper 471，当前生成器 F38）
> 依据：协议 r4（§四 交付物格式）+ 第 2 批执行基线（§四 迁移出口）

---

## 一、需求清单

| 需要 | 值 | 用途 |
|---|---|---|
| 新 op kind | **无**（复用既有 1..26） | 两族只用到 SetPrg16/32、SetChr8、InstallRead/Write、IrqBegin(20)/IrqEnd(21) |
| 新 handler id | **225** `HANDLER_P3_F40_WRITE`（origF40，legacy M222Write）· **226** `HANDLER_P3_F41_WRITE`（origF41，legacy Write） | 预分配 id 原样使用；C 宏为 `FCEUX11_MAPPER_HANDLER_P3_F40_WRITE` / `..._P3_F41_WRITE`；读统一 CartBR id 0 |
| 板码 board code | 222（origF40）· 471（origF41）；**不新增 UNIF sentinel** | iNES 号即 board code |
| UNIF 表 | **未改**（`unif.rs` 零改动） | 两族均非 UNIF-only |
| byte-diff case | **无新增**（`mapper_cases/` 不变） | 两族走族级冻结指纹 golden |
| A1 名单 | **不改**（222 保持未注册；471 保留注册） | 迁移不改变注册状态，集成者合并时复核 |
| 新测试 | `tests/f11qa/boards/mapper_p3_pilot_test.cpp`（复用 `mapper_p3c_anchor_probe.h` 的 `Driver`；ctest `mapper_p3_pilot_test`） | 两族 legacy golden（只读比对）+ 两族直接 ABI 断言 |
| Rust 单测 | `boards/f40.rs` 内 **10** 条 + `boards/f41.rs` 内 **10** 条（含 owns/BadSpec/cells/power/write/HBlank/reset/resync/snapshot）；cargo mapper 317 → 329（F40）→ **340**（F41） | 逐分支锁 |
| 交付文档 | `docs/plans/agent/P3-2B-pilot.md` | 本文件 |

---

## 二、锚来源（legacy 捕获，禁止重捕获）

- 锚已在 P3-2A 锚先行阶段由 legacy 捕获，本次**只读比对、未重捕获**：
  - `tests/fixtures/golden_origF40_fingerprint.txt`（board `ines_222`，**39 步**）
  - `tests/fixtures/golden_origF41_fingerprint.txt`（board `ines_471`，**23 步**）
- 探针复用既有 `tests/f11qa/boards/mapper_p3c_anchor_probe.h`（`Driver`），`mapper_p3_pilot_test.cpp` 以 `--child <variant>` 子进程驱动 `kMapper222` / `kMapper471`，逐字复现 `mapper_p3c_anchor_test` 的 222/471 步骤；**无 capture 模式**。
- 既有 `mapper_p3c_anchor_test` 原样保留且必须通过（含 222/471 在内的 5 族锚）。

---

## 三、迁移说明

### origF40（mapper 222 · `boards/f40.rs` · 613 行）

- `F40`，`owns_board` 只认 222；未知 board → `BadSpec`。
- cells 顺序/tag/长度逐字 legacy：`IRQC(1), IRQA(1), PRG(2), CHR(8), MIRR(1)`；`STATE_LEN = 16`。
- power：`SetPrg16(0xC000, !0u32)`、`InstallRead(CART_BR, 0x8000, 0xFFFF)`、`InstallWrite(HANDLER_P3_F40_WRITE, 0x8000, 0xFFFF)`。
- write：按 `addr & 0xF003` 分支（PRG/CHR/mirror 等），**无条件 Sync**（无 case 的 $8000-$FFFF 地址也 Sync）；`$F000` 写：`irqa = val`、`irqc = if bus_value != 0 { val.wrapping_sub(8) } else { val.wrapping_add(4) }`（legacy `scanline < 240` 分支），先 `IrqEnd(1)` 再 Sync。
- HBlank（legacy `M222IRQ`）：`irqa != 0` 时 `irqc = irqc.wrapping_add(1)`；`>= 238` 发 `IrqBegin(1)`，**不清 irqa**。
- resync（`GameStateRestore`）= Sync；reset 为空 plan（不设 `info->Reset`）。
- snapshot：16 字节 StrategyA body（`encode_snapshot(mapper_number, mirror, wram_size_hdr, bat_wram_hdr)`）。
- 未知 event kind → `BadSpec`。

### origF41（mapper 471 · `boards/f41.rs`）

- `F41`，`owns_board` 只认 471；未知 board → `BadSpec`。
- cells：单 `LATC(4)`（u32 LE，tag `"LATC"`）。
- power：`InstallRead(CART_BR, 0x8000, 0xFFFF)`、`InstallWrite(HANDLER_P3_F41_WRITE, 0x8000, 0xFFFF)`，随后 `do_reset`：`latch = 0` + `SetPrg32(0x8000, 0)` + `SetChr8(0, 0)`。
- write：`IrqEnd(1)` → `set_latch(addr)`（**全 16 位地址**，写值 V 忽略）→ Sync（`SetPrg32(0x8000, latch)` + `SetChr8(0, latch)`）。
- reset（`info->Reset = F41RustReset`）：`latch = 0` + Sync，**无 IRQ ops**（不清 IRQ line）。
- HBlank（legacy `HBHook`）：恒 `IrqBegin(1)`（忽略 scanline）。
- resync = Sync（不动 latch）；snapshot 16 字节 StrategyA body；未知 event kind → `BadSpec`。

### C++ 桥（唯一 C-ABI 调用点；新增文件 GPL 头 + CRLF）

- `src/mapper_f40_rust.{h,cpp}`：`F40RustInit(info, 222)` / `F40RustPower` / `F40RustStateRestore`；写 thunk id 225，采样 `fceu11::cpu_instance().scanline_ref() < 240 ? 1 : 0` 作为 `bus_value`；HBlank thunk 转发 `FCEUX11_MAPPER_EVENT_HBLANK`（a=scanline, b=scanline_ref）；`register_cells(init)`；不设 `info->Reset`。
- `src/mapper_f41_rust.{h,cpp}`：`F41RustInit(info, 471)` / `F41RustPower` / `F41RustReset` / `F41RustStateRestore`；写 thunk id 226；HBlank thunk 转发 `EVENT_HBLANK`（a=0, b=0，legacy HBHook 忽略 scanline）；`register_cells(init)`；`info->Power = F41RustPower; info->Reset = F41RustReset`。
- `src/boards/222.cpp` 裁剪为 trampoline：`Mapper222_Init` 只调 `fceu11::F40RustInit(info, 222)`；保留 GPL 头与既有 include；未改 `ines_bmap.h`（222 仍无 `MapperEntryRegister`，A1 状态不变）。
- `src/boards/471.cpp` 裁剪为 trampoline：`Mapper471_Init` 调 `fceu11::F41RustInit(info, 471)`；保留 `kMapper471Register`（`MapperEntry{471, "Impact Soft IM1", &Mapper471_Init, Mapper471Cart}`）、`simple_carts.h` include、GPL/negativeExponent 头与 NES 2.0 说明注释。

---

## 四、变异体（11/11 实跑闭合：注入→红→还原→绿，无残留）

Rust 腿（`cargo test -p fceux11-mapper --lib`；基线 317/0 → F40 后 329/0 → F41 后 340/0）：

| # | 注入点 | 预期红点 | 实跑读数 |
|---|---|---|---|
| M1 | `f40.rs` `$F000` 写分支 `wrapping_sub(8)` ↔ `wrapping_add(4)` | 写分支 | 红：327 passed / **2 failed**（`f000_write_sets_irqa_and_count_from_the_scanline_branch`、`hblank_counts_only_with_irqa_and_triggers_at_238_without_clearing_it`），exit 101 → 还原 329/0 |
| M2 | `f40.rs` `IRQ_THRESHOLD` 238 → 239 | HBlank 阈值 | 红：328 passed / 1 failed（hblank 测试），exit 101 → 还原 329/0 |
| M3 | `f40.rs` `PRG` cell 长度 2 → 1 | cells 顺序/长度 | 红：328 / 1（`cells_are_the_legacy_state_regs_order`）→ 还原 329/0 |
| M4 | **C++ 桥** `mapper_f40_rust.cpp` `kWrites` 条目 id `FCEUX11_MAPPER_HANDLER_P3_F40_WRITE` → `FCEUX11_MAPPER_HANDLER_CART_BW` | 桥 handler 注册 | 红：重编 `--target fceux11_mapper_p3_pilot_test` BUILD_EXIT=0 后 pilot **CTEST_EXIT=8**，多条 `FAIL: origF40/ines_222/*`（windows / w_8000_01 等）→ 还原 + 重编 → ctest Passed、CTEST_EXIT=0 |
| M5 | `f40.rs` snapshot `mapper_number` → `mapper_number + 1` | snapshot | 红：328 / 1（`snapshot_is_the_16_byte_strategy_a_body`）→ 还原 329/0 |
| M6 | `f41.rs` write `self.set_latch(addr)` → `self.set_latch(addr & 0x7FFF)` | 全地址 latch | 红：335 passed / **5 failed**（f41 hblank/power/reset/resync/write 测试），exit 101 → 还原 340/0 |
| M7 | `f41.rs` `do_reset` 删 `self.set_latch(0);` | reset 清零 | 红：338 / 2（`power_installs_windows_then_resets_and_syncs`、`reset_clears_latch_and_syncs_without_irq_ops`）→ 还原 340/0 |
| M8 | `f41.rs` `add_cell(&mut cells, b"LATC\0", 4)` → `b"LATX\0"` | cells tag | 红：339 / 1（`cells_are_the_single_latch_cell`）→ 还原 340/0 |
| M9 | `f41.rs` `event_into` HBlank `IrqBegin` → `IrqEnd` | HBlank IRQ | 红：339 / 1（`hblank_always_emits_irq_begin`）→ 还原（须带 `EVENT_HBLANK => {` 上下文，`IrqEnd` 非唯一）→ 340/0 |
| M10 | `f41.rs` snapshot `mapper_number` → `mapper_number + 1` | snapshot | 首次注入时 M9 尚未完全还原，读数 338/2 含 hblank 残留；**M9 还原后单独复跑**：`boards::f41` 9 passed / 1 failed（`snapshot_is_the_16_byte_strategy_a_body`），exit 101 → 还原全量 **340/0** |
| M11 | **C++ 桥** `mapper_f41_rust.cpp` 注释 `mapper_bridge::register_cells(init);` | 桥 cells 注册 | 红：重编 `--target fceux11_mapper_p3_pilot_test` 后 pilot **CTEST_EXIT=8**，**Passed 165 / Failed 4**（`origF41/ines_471/state_power`、`state_mid`、`state_restored`、`state_end`）→ 还原 + 重编 → pilot **169/0**、目标门禁 3/3 Passed、CTEST_EXIT=0 |

说明：M11 只被 golden 捕获（`abi_check_f41` 直接调用 `fceux11_mapper_create` 验证 Rust 侧 cells，不经过桥）；即 golden 的 `k=LATC:4:...` 步真实锁住了桥的 `register_cells`。

---

## 五、门禁读数

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-p3a-build --parallel 3`） | **EXIT=0**；最终复核 `ninja: no work to do`（BUILD_EXIT2=0） |
| `ctest -LE perf` | **92/92 passed**，0 failed，96.90s，CTEST_LE_EXIT=0（基线 91 + 新增 `mapper_p3_pilot_test`；含 `mapper_p3_pilot_test` 1.34s、`mapper_p3c_anchor_test` 2.81s、`mapper_load_test` 4.08s 全绿） |
| `cargo test -p fceux11-mapper --lib` | **340 passed / 0 failed**（基线 317；F40 后 329；F41 后 340） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | 全绿：lib **185/0** + 集成 5/0、6/0、4/0（退出 0） |
| `scripts/license_headers/check.py` | scanned **698** / allowed **58**，OK，**EXIT=0** |
| `mapper_p3_pilot_test` 直接计数 | **Passed 169 / Failed 0 / RESULT: PASSED**（commit 1 时 121/0，commit 2 加 F41 ABI 断言 +48） |
| `mapper_p3c_anchor_test` | ctest Passed（commit 1 实测 273/0）；golden 原样通过未重捕获 |
| `mapper_load_test`（A1） | ctest Passed |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 67, mismatches 0`，EXIT=0 |
| `mapper_legacy_audit.py --self-test` | **5/6**（仅 M6 对 PLAN_BASELINE 失败；按约定未改 PLAN_BASELINE） |
| 变异体 | **11 / 11** 闭合 |

**`mapper_legacy_audit.py --self-test` M6 偏差（参考，PLAN_BASELINE 未改）**：`ines_rust` 119→**121**（+2）、`ines_legacy` 116→**114**（−2）、`init_rust` 153→**155**（+2）、`init_legacy` 188→**186**（−2）、`registered_legacy_init` 175→**173**（−2）、`unregistered_legacy_init` 13→13、`legacy_files_registered` 120→**118**（−2，222.cpp/471.cpp 不再含 legacy 实现体）、`legacy_lines_registered` 20498→**20318**（−180）。集成者合并后按偏差表 rebase PLAN_BASELINE。

---

## 六、共享文件改动逐项 + 合并注意

| 文件 | 最小改动 | 合并注意 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +2 行 `pub mod f40;` `pub mod f41;`（commit 1/2 各 1） | 追加 |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | +import F40/F41、`f40_owns/create_f40` / `f41_owns/create_f41`、`impl MapperBoard for F40/F41`、`FAMILIES` 末尾两行；测试名单/owns 索引 11（222）/12（471）/create 断言 | 表序 `...,f48,f40,f41`；其他族合并时保持追加末尾并同步名字/索引测试 |
| `src/rust/crates/fceux11-mapper/src/plan.rs` | +`HANDLER_P3_F40_WRITE: u8 = 225`、`HANDLER_P3_F41_WRITE: u8 = 226`；header-sync 列表 +2；冻结测试 commit 2 改写为 `the_p3_pilot_handler_ids_are_frozen_and_disjoint`（225/226 互异且 ≥225） | id 独占 225/226，不可复用 |
| `src/rust/build.rs` | +2 行 `#define FCEUX11_MAPPER_HANDLER_P3_F40_WRITE 225` / `..._P3_F41_WRITE 226` | 与 plan.rs 常量锁绑定 |
| `src/mapper_rust_exec.cpp` | +2 条 `static_assert`（225/226） | 无新 op switch |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | C-ABI 调用名单 + `src/mapper_f40_rust.cpp`、`src/mapper_f41_rust.cpp`（按字母序）；共享模板名单 + 两者（末尾）；守卫测试 `mapper222_is_rust_backed` / `mapper471_is_rust_backed` | 名单为精确集合，合并按字母序并入 |
| `src/CMakeLists.txt` | `fceux11_core` 源列表 + `mapper_f40_rust.cpp`、`mapper_f41_rust.cpp` | 追加（改动会触发 CMake reconfigure ⇒ 全量重编） |
| `tests/CMakeLists.txt` | 注册 `fceux11_mapper_p3_pilot_test`（含 `mapper_p3c_anchor_probe.h` 依赖 + `git_info_stub.cpp`）与 `add_test(NAME mapper_p3_pilot_test ...)` | 追加；ctest 总数 91 → 92（-LE perf） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` + `src/mapper_f40_rust.cpp`、`src/mapper_f41_rust.cpp`（**未改 PLAN_BASELINE**） | 集成者合并后统一 rebase PLAN_BASELINE（见 §五偏差表） |
| `src/boards/222.cpp`、`src/boards/471.cpp` | 裁剪 legacy 实现为 `F40RustInit`/`F41RustInit` trampoline（见 §三） | 族内独占（222 无注册；471 保留注册与 `Mapper471Cart`） |
| `src/mapper_f40_rust.{h,cpp}`、`src/mapper_f41_rust.{h,cpp}` | 新桥 | 新增文件 |
| `src/rust/crates/fceux11-mapper/src/boards/f40.rs`、`f41.rs` | 新族模块（纯状态机 + 单测） | 新增文件 |
| `tests/f11qa/boards/mapper_p3_pilot_test.cpp` | 新门禁测试（两族 golden 只读 + 两族直接 ABI 断言） | 新增文件；复用已有 probe 头 |
| `tests/fixtures/golden_origF40_fingerprint.txt`、`..._origF41_fingerprint.txt` | **只读未改（禁止重捕获）** | — |
| `src/rust/.../ffi.rs`、`state_cells.rs`、`events.rs`、`mapper_rust_bridge.*`、`unif.rs`、`mapper_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h` | **未改** | — |

---

## 七、Caveat / 未验证项

1. **origF40 的 scanline 条件经由既有 ABI `bus_value` 传入**：桥在写 thunk 里采样 `cpu_instance().scanline_ref() < 240 ? 1 : 0` 作为 `bus_value`，Rust 侧做 `-8` / `+4` 运算；未改 `ffi.rs`（ABI 冻结面无改动）。语义与 legacy `scanline < 240` 二值分支一致，但严格来说把 legacy 的「读 scanline」折进了调用约定，集成者评审时请知悉。
2. **origF41 的 HBlank thunk 传 a=0,b=0**（legacy HBHook 忽略 scanline，Rust event 忽略 a/b）。
3. **legacy 怪癖逐字保留而非修正**：222 写无地址过滤 + 无条件 Sync、`$F000` 先 `IrqEnd(1)` 再 Sync、HBlank `>= 238` 触发 `IrqBegin(1)` 不清 `irqa`；471 写全 16 位地址 latch（V 忽略）、`Reset` 清 latch+Sync 不清 IRQ line、HBlank 恒 `IrqBegin(1)`。
4. **注册状态不变**：222 仍无 `MapperEntryRegister`（A1 名下保持未注册），471 保留 `MapperEntryRegister` + `Mapper471Cart`（`MapperStrategyA` 捕获 `F41RustPower`/`F41RustReset`）。
5. **PLAN_BASELINE 未 rebase**（按要求不改）：`--self-test` 5/6（M6 偏差见 §五），集成者合并后需更新。
6. **树内文档换行**：本文件与既有交付文档一致使用 CRLF；新增 C++ 文件 GPL 头 + CRLF；Rust 新增文件 LF（worktree `core.autocrlf=true`，index 为 LF）。
7. **全量重编成本**：`src/CMakeLists.txt` 改动触发 CMake reconfigure，`src/rust/build.rs` 改动重写生成头 `src/rust/fceux11_rust.h`（未跟踪）⇒ C++ 全量重编；后续仅改 Rust 板逻辑应只需 Rust 静态库 + 链接。
8. **变异纪律**：M9 还原须带 `EVENT_HBLANK => {` 上下文（`IrqEnd` 多处出现）；全部变异已还原，最终 `cargo test -p fceux11-mapper --lib` 340/0、pilot 169/0、`ctest -LE perf` 92/92 复核。
9. **未验证项**：未跑 perf 类测试（`-L perf` 过滤）、未跑 CI、未跑 `mapper_legacy_audit.py --expect-baseline` 的完整对齐（仅 `--self-test` 5/6）；未改版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / P3 协议 / 第 2 批基线文档；未重捕获任何 golden；未 push、未建分支、未触碰主树。
