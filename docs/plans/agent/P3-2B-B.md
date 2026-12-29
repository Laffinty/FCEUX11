# P3 第 2 批·迁移 worker B 交付（origF11 / origF12 / origF14）

> worktree：detached `build/wt-p3b`（基线 `81a4f9f`，无分支）· 构建目录 `build/wt-p3b-build`
> 交付提交：`f75ae1e`（origF11）→ `8633d96`（origF12）→ **本提交**（origF14 + 本文档；amend 后 hash 以 `git log` 为准），未 push
> 范围：把稳定键 **origF11 / origF12 / origF14**（当前生成器族号 F09 / F10 / F12）的 12 个 legacy 板迁移到 Rust 后端；**锚与金标原样复用，未重捕获**。

## 一、稳定键 ↔ 迁移面

| 稳定键 | 生成器族号 | 迁移板（iNES / UNIF） | legacy 文件（裁剪为 Init 蹦床 + 注册） | Rust 模块 | handler id | 金标（只读） |
|---|---|---|---|---|---|---:|---|
| **origF11** | F09 | iNES 28/132/172/173/216/225/255/228；UNIF `22211` 复用 132 | `28.cpp`, `01-222.cpp`, `bonza.cpp`, `225.cpp`, `228.cpp` | `boards/f11.rs` | 186..199（14） | `golden_origF11_fingerprint.txt`（9 场景 / 215 步） |
| **origF12** | F10 | iNES 31/235；UNIF `8157`→605、`70in1`→606、`70in1B`→607 | `inlnsf.cpp`, `235.cpp`, `8157.cpp`, `bmc70in1.cpp` | `boards/f12.rs` | 200..206（7） | `golden_origF12_fingerprint.txt`（7 场景 / 160 步） |
| **origF14** | F12 | iNES 117/183；UNIF `TF1201`→608 | `117.cpp`, `183.cpp`, `tf-1201.cpp` | `boards/f14.rs` | 207..209（3） | `golden_origF14_fingerprint.txt`（3 场景 / 150 步） |

- 只使用预留 handler id **186..209**，未新增 op kind，未改 A1 名单；`plan.rs` 有冻结测试 `the_p3b_*_handler_ids_are_frozen_and_disjoint`。
- 12 个 legacy 文件均已裁剪为：GPL 头 + CRLF、保留 `MapperEntry` / `Cart` 注册与公共 Init 符号，Init 仅转发 `fceu11::F1xRustInit(info, board)`；legacy 静态量 / 处理器 / `StateRegs` / `AddExState` / `GameStateRestore` 全部移除（由 `lib.rs` 三族守卫 `p3b_origf1x_is_rust_backed` 扫描 forbiddens 与桥 needles）。

## 二、提交与共享接线（最小追加）

| 提交 | 主题 | 统计 |
|---|---|---:|
| `f75ae1e` | `feat(mapper): migrate origF11 (28/132/172/173/216/225/255/228) to the Rust backend (P3 batch 2 B)` | 20 files, +1293 / −508 |
| `8633d96` | `feat(mapper): migrate origF12 (31/235 + 8157/70in1/70in1B) to the Rust backend (P3 batch 2 B)` | 16 files, +1914 / −311 |
| 本提交 | `feat(mapper): migrate origF14 (117/183 + UNIF TF1201) to the Rust backend (P3 batch 2 B)`（含本文档） | 16 files（含文档），+1887 / −256（代码部分） |

共享文件改动（三提交累计，均为**追加式**最小接线）：

- 新增/扩展桥：`src/mapper_p3b_rust.h`、`src/mapper_p3b_rust.cpp`（三族 C ABI 唯一执行点；F11/F12/F14 的 thunk、cells 注册、spec 折叠、HBlank 钩子、`F1xRustInit/Power/Reset/StateRestore`）。
- handler id 表：`src/rust/crates/fceux11-mapper/src/plan.rs`（186..209 + 冻结测试）、`src/rust/build.rs`（`#define FCEUX11_MAPPER_HANDLER_P3B_*`）、`src/mapper_rust_exec.cpp`（对应 `static_assert`）。
- 分发：`src/rust/crates/fceux11-mapper/src/dispatch.rs`（`impl MapperBoard for F11/F12/F14` + `FAMILIES` 第 14..16 行）、`boards/mod.rs`。
- 守卫：`src/rust/crates/fceux11-mapper/src/lib.rs`（三族 `p3b_origf11/12/14_is_rust_backed`：legacy forbiddens + 注册保留 + 桥 needles + Reset 安装面断言；F12 同时断言 `register_cells_f12(init)` 与 `AddExState(&g_f12_cell_table.entries[0], ~0u, 0, nullptr)`；F14 断言桥不含 `F14RustReset`）。
- UNIF 板码：`src/rust/crates/fceux11-formats/src/unif.rs`（`8157`=605、`70in1`=606、`70in1B`=607、`TF1201`=608；`UNIF_RUST_BOARD_COUNT` 68→72；冻结测试覆盖 72 / legacy 86，上限 335→629 对应 P3 协议 600..629 预留段）。
- 构建/审计：`src/CMakeLists.txt`（`mapper_p3b_rust.cpp` 入 `SRC_CORE`）、`tests/CMakeLists.txt`（新增 `mapper_p3b_migration_test` 目标与 `add_test`）、`scripts/mapper_audit/mapper_legacy_audit.py`（`RUST_IMPL_FILES` 加 `src/mapper_p3b_rust.cpp`）。
- 测试：`tests/f11qa/boards/mapper_p3b_migration_test.cpp`（直接 C ABI 门禁，834 断言）、`tests/f11qa/boards/mapper_unif_table_test.cpp`（matched 46 && unregistered_covered 26；covered 72；legacy 86）。
- **未改动**：`src/rust/crates/fceux11-mapper/src/state.rs`、`src/mapper_rust_bridge.cpp`、锚测试 `mapper_p3b_anchor_test.cpp` / `mapper_p3b_anchor_probe.h`、三份金标 `golden_origF11/F12/F14_fingerprint.txt`、其它族文件、`docs/plans/FCEUX11-mapper全量Rust迁移-*` 主计划与协议、版本号 / CHANGELOG / AGENTS；未设 `FCEUX11_P3B_ANCHOR_CAPTURE`，未 rebase `PLAN_BASELINE`。

## 三、门禁读数（全量门禁在 commit3 源码上实测，随后仅在注入/还原变异时复用 cargo 测试与脚本）

| 门禁 | 读数 |
|---|---|
| 构建 | `D:\Program Files\Microsoft Visual Studio\18\Community\...\cmake.exe --build build/wt-p3b-build --parallel 10` **EXIT=0**（1118 步；含重编 ~526 obj + 重链 ~91 exe） |
| `ctest -LE perf` | **93/93 passed，0 failed，EXIT=0**（Total Test time 182.19 s） |
| 重点 4 项 ctest | **4/4 passed**（`mapper_p3b_anchor_test` 2.90s / `mapper_p3b_migration_test` 0.09s / `mapper_unif_table_test` 0.14s / `mapper_load_test` 1.04s，EXIT=0） |
| 锚测试（原样，未 capture） | `fceux11_mapper_p3b_anchor_test.exe`（cwd `tests`）：**Passed: 534 / Failed: 0，EXIT=0**（三族 525 step + 9 族级检查；三份金标逐字通过） |
| 迁移 ABI 门禁 | `fceux11_mapper_p3b_migration_test.exe`：**Passed: 834 / Failed: 0，RESULT: PASSED，EXIT=0**（origF11 5 组 + origF12 4 组 + origF14 3 组 ABI 检查：cells/power/write 分支/HBlank/IRQ/resync/reset/snapshot） |
| `cargo test -p fceux11-mapper --lib` | **402 passed / 0 failed**（EXIT=0；其中 f11.rs 20 单测 / f12.rs 18 / f14.rs 18） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed**（EXIT=0） |
| `cargo test -p f11qa --lib` | **185 passed / 0 failed**（EXIT=0） |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 72, mismatches 0`，**EXIT=0** |
| license header check | `scanned: 700 / allowed (whitelist): 58 / OK`，**EXIT=0** |
| `mapper_legacy_audit.py --self-test` | **仅 M6 FAIL**（按约束不 rebase PLAN_BASELINE，预期：`ines_rust 121 vs 133; ines_legacy 114 vs 102; unif_rust 67 vs 72; unif_legacy 91 vs 86; init_rust 155 vs 171; init_legacy 186 vs 170; registered_legacy_init 173 vs 157; legacy_files_registered 118 vs 106; legacy_lines_registered 20318 vs 18907`），M1–M5 全 PASS |

## 四、实跑变异（8/8 闭合：注入→红→还原→绿，无残留）

> 变异门禁为 `cargo test -p fceux11-mapper --lib`（M7 另含 `gen_unif_board_codes.py --check` 与 `cargo test -p fceux11-formats --lib`）；每条均在注入后实测红、按字节还原后重跑实测绿（`restored_identical=true`），收尾对 5 个被改文件逐一 grep 确认变异点已回到原值、`git status` 与提交一致。**未在 CMake 重编期间改 Rust 源**（变异期间未触发任何 cmake/ninja 构建；`cargo test` 不重写 `fceux11_rust.h`）。

| # | 族 | 类型 | 变异点 | 门禁红读数（注入） | 还原后绿读数 |
|---|---|---|---|---|---|
| M1 | F11 | 写/映射分支 | `boards/f11.rs` `sync_225`：`SetMirror(mirr ^ 1)` → `SetMirror(mirr)` | mapper **401 passed / 1 failed**（`m225_power_write_reset_and_low_ram_gate`），EXIT=101 | 402/0，EXIT=0 |
| M2 | F11 | reset | `boards/f11.rs` `reset_into` M28：`wr(self.c2, 0, 15)` → `14` | mapper **401 passed / 1 failed**（`m28_reset_sets_outer_prg_and_syncs`），EXIT=101 | 402/0，EXIT=0 |
| M3 | F12 | 写/映射分支（8157 split） | `boards/f12.rs` `sync_8157` split 分支：`setprg16r(chip,0x8000,bank)` / `(chip,0xC000,lbank)` → `bank`/`lbank` 互换 | mapper **401 passed / 1 failed**（`m8157_split_prg_chip_uses_setprg16r_with_base_chip`），EXIT=101 | 402/0，EXIT=0 |
| M4 | F12 | reset（70in1 hw_switch） | `boards/f12.rs` 70in1 reset：`(rd(c1,0) + 1) & 0x0F` → `+ 2` | mapper **400 passed / 2 failed**（`m70in1_reset_increments_hw_switch_after_sync` / `m70in1b_uses_large_bank_and_skips_chr8`，断言 `DPSW = 0D+1` / `06+1`），EXIT=101 | 402/0，EXIT=0 |
| M5 | F14 | HBlank/IRQ | `boards/f14.rs` 608 HBlank：`if c == 237` → `236` | mapper **401 passed / 1 failed**（`m608_chr_nibbles_scanline_irq_write_and_hblank`），EXIT=101 | 402/0，EXIT=0 |
| M6 | F14 | 写分支 | `boards/f14.rs` 117 `$E000`：`(rd(c0,0) & !1) \| (val & 1)` → `\| 0` | mapper **400 passed / 2 failed**（`m117_hblank_decrements_only_when_armed_with_bit0_set` / `m117_register_writes_and_irq_cases`），EXIT=101 | 402/0，EXIT=0 |
| M7 | UNIF | UNIF 板码 | `fceux11-formats/src/unif.rs` TF1201：`board_code: 608` → `-1` | 脚本 EXIT=1：`MISMATCH: bmap TF1201 code 608 vs unif.rs TF1201 code -1` + `mismatches 1`；formats **169 passed / 2 failed**（`test_board_codes_have_their_expected_values` / `test_board_table_counts_and_coverage_are_frozen`），EXIT=101 | 脚本 `mismatches 0` EXIT=0；formats 171/0，EXIT=0 |
| M8 | 桥 | 桥 cells 接线 | `src/mapper_p3b_rust.cpp`：`register_cells_f12(init)` → `register_cells(init)` | mapper **401 passed / 1 failed**（`tests::p3b_origf12_is_rust_backed`，needle 断言），EXIT=101 | 402/0，EXIT=0 |

> **M2 注记**：首轮选 `wr(self.c4, 0, 63)` → `62`（reset 的 outer prg）**未红**（402/0）。经查该测试在 `mode & 0x3C == 0x10` 分支下 `prglo = (outb & !2) | ((prg << 1) & 2)`，`prg=15` 的 `<<1 & 2` 强制置 bit1 ⇒ `outb=124/126` 均得 `0x7E`，该变异语义等价（非门禁空洞）；改用非等价变异（`prg: 15→14`）后红，已入上表。

## 五、关键语义决策（逐字对齐 legacy，均被测/锚覆盖）

- **F11**：28 的 16 个 `mode & 0x3C` 映射分支 + `prg_mask = PRGsize[0]-1`（`spec.prg_kb*1024-1`）；`Mirror()` 仅 `MODE.bit1==0` 时改 bit0；132/172/173 的 `setprg32` 取 `reg[2].bit2`，172 CHR scramble = `((cmd^reg2)>>3&2)|((cmd^reg2)>>5&1)`，其余 `reg2&3`；216 `$5000` 写空操作 / 读 0；225/255 `$5000` 低 RAM 门控 `A&0x800`、`extraRAM[A&3]=V&0x0F`、CHR 低 0x3F+bit6 bank、`mirror = mirr^1`、`mode?prg16×2:prg32(prg>>1)`；228 `page=(areg>>7)&0x3F` 的 `page&0x30==0x30 → -0x10`、`prgl=(page<<1)+((areg>>6&1)&(areg>>5&1))`、`prgh=prgl+((areg>>5&1)^1)`、CHR=`(vreg&3)|((areg&0xF)<<2)`；Reset 仅 28/225/255/228，Restore 一律只 Sync。
- **F12**：31 为 8×`setprg4r`；235 读 openbus 为读副作用（清标志），`PRGROMSize=spec.prg_kb*1024`，Reset 的 `urom` 切换按 `prgrom & 0x20000`；8157 `base=((cmdreg&0x060)|((cmdreg&0x100)>>1))>>2`、`bank=(cmdreg&0x01C)>>2`、`lbank=``&0x200→7 / &0x80→bank / else 0`，split（`split_prg_chip!=0`）走 `setprg16r(base>>3, ...)`，镜像 `((cmdreg&2)>>1)^1`；70in1/70in1B dip-switch 初值 0x0D/0x06，`is_large_banks`（70in1B）写 `large_bank=(A&3)<<3` 且 Sync 不发 `setchr8`，Reset 后 `hw_switch=(v+1)&0x0F`；桥注册短标签走 `register_cells_f12`（SFORMAT-link + 4 字节零填充，`AddExState(&g_f12_cell_table.entries[0], ~0u, 0, nullptr)`）。
- **F14**：117 `$8000-$8003` PRG / `$A000-$A007` CHR 全量 Sync（`prgreg=~3/~2/~1/~0`、`setchr1`×8）、`$C001` latch、`$C003` 装载+`IRQA|=2`、`$E000` 置清 `IRQA.bit0`、`$C002` IRQEnd、`$D000` 只写 mirror 不 Sync；HBlank 递减（`IRQA==3 && IRQCount`→`--`→0 时 `IRQA&=1`+IRQBegin）；183 `prg[3]=A&0x3F`、`$8800/$A800/$A000`→`prg[0..2]` + 固定 `~0`、`$9800` mirror、`$B000-$E00C` 八 CHR nibble 寄存器（`index=((A>>11)-6)|(A>>3)`）、`$F000/$F004` IRQC、`$F008` IRQA（val==0 时清 IRQPre）+ IRQEnd、`$F00C` IRQPre=16；HBlank 递增且 `(count - pre) == 238` 触发；608 先做 `a=(A&0xF003)|((A&0xC)>>2)`、`$8000/$A000` PRG0/PRG1、`$9000` mirror、`$9001` swap、`$B000-$E003` CHR nibble、`$F000/$F002` IRQC、`$F001/$F003` `IRQA=V&2` + IRQEnd + `bus_value`（legacy `scanline_ref()<240` 由桥在写瞬间采样为 1/0）→ `IRQCount-=8`；HBlank 递增 `==237` 触发；`SyncPrg` 发射顺序为 legacy 的 `8000 → C000 → A000 → E000`（非地址升序）；608 保留 legacy `StateRegs` 怪癖：`PRG0`/`PRG1` 两 chunk 均绑 `prg0`（真实 `prg1` 不存档），两 cell 写时镜像到 `prg0`，`resync_into` 按 legacy 加载顺序（PRG1 后于 PRG0）重放；三板均无 legacy Reset ⇒ 不设 `info->Reset`、桥无 `F14RustReset`；HBlank 经 `HookHolder g_hooks.install_hb(&F14RustHBlank)` → `fceux11_mapper_event(ctx, EVENT_HBLANK, sl, slref, &plan)`。
- 三族共享 16 字节 StrategyA 快照 `encode_snapshot`（`state.rs` 未改）；所有状态变更先写 cell 再 emit 计划，保证 `StateRegs` chunk 顺序/标签/长度与 legacy 逐字节一致。

## 六、假设、限制与残留

1. **UNIF sentinel 600..629 合法**：按 P3 协议与第 2 批迁移基线预留段落表（F12 用 605/606/607；F14 用 608）；`unif.rs` 冻结测试上限相应从 335 放宽到 629，`gen_unif_board_codes.py --check` 与 `mapper_unif_table_test` 已同步冻结（72 covered / 86 legacy）。
2. **audit M6 不匹配为预期**：按任务约束不 rebase `PLAN_BASELINE`，`mapper_legacy_audit.py --self-test` 仅 M6 红（实测值即迁移后的新计数），M1–M5 全 PASS。
3. **锚与金标原样**：未设 `FCEUX11_P3B_ANCHOR_CAPTURE`；三份 golden 与锚测试文件内容未改；锚测试 534/0 直接通过。
4. **F12 短标签桥注册**：`register_cells_f12` 的 4 字节零填充与 `AddExState` link 方式由 `p3b_origf12_is_rust_backed` 守卫（M8 已证该守卫有效）。
5. **构建耗时**：本次全量构建期间有并行 worktree 构建争用 CPU，耗时较长；构建产物与 commit3 源码内容一致。变异注入/还原后源码字节还原（`git status` 干净），未重跑全量 CMake 构建（无源码内容变化）。
6. **EOL**：新增 Rust 文件（`f11.rs`/`f12.rs`/`f14.rs`）保持 LF；新增/裁剪 C++ 文件与桥接为 GPL 头 + CRLF（`license_headers/check.py` scanned 700 / allowed 58 / OK）。仓库 `core.autocrlf` 会在后续 checkout 时按 git 配置转换，`f14.rs` 提交时 git 提示 `LF will be replaced by CRLF` 属配置行为，提交 blob 为 LF。
7. **未推送**：三个提交只在 detached worktree `build/wt-p3b` 上；主树与其它 worktree 未触碰；未建分支/worktree。
