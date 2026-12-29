# FCEUX11 — mapper 全量 Rust 迁移 · P3 族划分与并行执行协议

> **状态：P3 第 1 批已完成（r3）· 第 2 批锚先行已完成（r5）· P3-2B pilot 已完成（r6）· 本协议 r6 为剩余 16 族迁移基线**
> 计划主线：docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md（r20）
> 事实底座：docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md + 当前生成器族表
> 族划分生成器：scripts/mapper_audit/mapper_legacy_audit.py --families（可复跑，族表不是手搓的）
> 记录日期：2026-12-29 · 基线：main @ d310223
>
> **本文件回答一个问题**：接下来的阶段能开**多少个 agent 同时干**而不打架。
> 结论：**P1 必须串行（并行度 1）· P3 可并行 4–8（族为单位）· 红利最大的是「锚先行」阶段**。

---

## 〇、结论

| 阶段 | 可并行度 | 判定理由 |
|---|---:|---|
| **P1 框架五步** | **1（必须串行）** | 五步全部撞在同 5 个共享文件上：`ffi.rs` · `plan.rs` · `build.rs` · `mapper_rust_exec.cpp` · `mapper_rust_bridge.*` |
| **P2 三板试点** | **1–2（建议串行）** | 90 / vrc6 / mmc5 分别是 C1 / C2 / C3+C4 的代表，**各自依赖 P1 的不同能力** ⇒ 天然有先后 |
| **P3 板批次** | **4–8** | 当前 120 个 legacy 板文件切出 **61 族**（最大 8 板/族）⇒ 族是天然并行单元 |
| **P3 的「锚先行」** | **4–8（红利最大）** | 纯读 legacy + 写各自 `golden_mapper/<name>.bin` ⇒ **几乎零共享面** |
| **P-final 清零** | **1** | 删 legacy 内核 + 守卫收口 + 计数同步，全局一致 |

**机器现实**：12 逻辑核 / 15.9 GB RAM；每个隔离构建 ≈ 2.3 GB（build dir）+ 4.2 GB（cargo target）
⇒ **建议并发 3–4 个 agent，其中 1 个是集成者（只合并，不干活）**。

---

## 一、族划分（P3 的并行单元）

### 1.1 划分原则（写死在生成器里，便于反查）

1. 一个**族 = 一份 Rust 板模块 = 一个并行执行单元**。
2. 同族成员必须**共享同一套能力面**（IRQ 形态 / 档位成因 / 音频芯片 / 外设 /
   handler·cells·plan 的量级）—— 否则它们需要不同的 op 与不同的锚手段，
   硬凑一族会让 agent 在共享文件上反复打架。
3. 任何族**不得超过 8 块板**；超过就按 mapper 号排序切块（一个 agent 一次能安全交付的板数有限）。
4. 划分**互斥且穷尽**：每个已注册 legacy 板文件恰好属于一个族。

### 1.2 划分结果（生成器实跑）

| 项 | 读数 |
|---|---:|
| 族数 | **59**（最大 **8** 板/族） |
| 风险分布 | 低 **16** · 中 **12** · 中高 **6** · 高 **25** |
| 无锚板合计 | **63**（当前生成器口径；P0 历史基线为 64） |
| **UNIF-only 族**（成员无 iNES 号，只有 UNIF 板名） | **8** | ⚠️ 这 8 族**不能走 iNES 夹具路线**（全仓 0 个 `.unf` 夹具）⇒ 它们的锚**只能**是「Rust ↔ legacy 同进程对照」的族级冻结指纹（外部 MMC3 计划的 `golden_extmmc3_fingerprint.txt` 就是这条路） |

**风险判据**：含 `C1-cpu-tick`（每指令热路径）⇒ **高**；含 `C2-audio` / `C4-periph` ⇒ **高**；
纯 `C4-*` / `C3-*` ⇒ **中高**；纯 `B-*`（只需框架扩容）⇒ **中**；无能力成因 ⇒ **低**。

### 1.3 族表（r6 当前树，生成器实跑）

| 族 | 风险 | 板文件（成员） | iNES 号 | IRQ | 档 | 能力成因 | handler/cells/plan | 锚缺口 |
|---|---|---|---|---|---|---|---|---:|
| **F01** | 低 | 151.cpp, subor.cpp, 206.cpp, bmc42in1r.cpp, 230.cpp, 244.cpp, 354.cpp, 12in1.cpp | 151, 166,167, 206, 226,233, 230, 244, 354 | none | A | - | 2/2/0 | 5 板无锚 |
| **F02** | 低 | 80013-B.cpp, ax5705.cpp, bb.cpp, bs-5.cpp, eh8813a.cpp, gs-2004.cpp, gs-2013.cpp, hp898f.cpp | - | none | A | - | 2/2/0 | 8 板无锚 |
| **F03** | 低 | ks7016.cpp, ks7031.cpp, ks7057.cpp, le05.cpp, t-262.cpp | - | none | A | - | 2/2/0 | 5 板无锚 |
| **F04** | 高 | 40.cpp, 42.cpp, 43.cpp, 50.cpp, tengen.cpp, 65.cpp, 67.cpp, ks7032.cpp | 40, 42, 43, 50, 64, 65, 67, 142 | cpu-tick | C | C1-cpu-tick | 2/2/0 | 0 |
| **F05** | 高 | 3d-block.cpp, cityfighter.cpp, vrc7p.cpp | - | cpu-tick | C | C1-cpu-tick | 2/2/0 | 2 板无锚 |
| **F06** | 低 | 175.cpp, 193.cpp, n625092.cpp, 232.cpp, 234.cpp, ac-08.cpp, bmc64in1nr.cpp, ks7010.cpp | 175, 193, 221, 232, 234 | none | A | - | 3/2/0 | 6 板无锚 |
| **F07** | 低 | ks7013.cpp | - | none | A | - | 3/2/0 | 1 板无锚 |
| **F08** | 中 | 34.cpp, 82.cpp, 99.cpp, lh32.cpp, 156.cpp, 177.cpp, 246.cpp, ks7012.cpp | 34, 82, 99, 125, 156, 177, 246 | none | B | B-cheat-cell | 3/3/0 | 2 板无锚 |
| **F09** | 低 | 28.cpp, 01-222.cpp, bonza.cpp, 225.cpp, 228.cpp | 28, 132,172,173, 216, 225,255, 228 | none | A | - | 4/2/0 | 3 板无锚 |
| **F10** | 低 | inlnsf.cpp, 235.cpp, 8157.cpp, bmc70in1.cpp | 31, 235 | none | A | - | 2/2/1 | 3 板无锚 |
| **F11** | 高 | ffe.cpp, yoko.cpp, 178.cpp | 6,17, 83, 178 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 7/3/0 | 0 |
| **F12** | 低 | 117.cpp, 183.cpp, tf-1201.cpp | 117, 183 | hblank | A | - | 2/2/0 | 1 板无锚 |
| **F13** | 高 | 252.cpp, 253.cpp | 252, 253 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 3/4/0 | 2 板无锚 |
| **F14** | 高 | 18.cpp, lh53.cpp | 18 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 5/3/0 | 1 板无锚 |
| **F15** | 中 | sc-127.cpp, famicombox.cpp | 35 | hblank | B | B-cheat-cell | 4/3/0 | 1 板无锚 |
| **F16** | 低 | 185.cpp, bmc13in1jy110.cpp | 181,185 | none | A | - | 2/2/2 | 1 板无锚 |
| **F17** | 低 | 77.cpp, ghostbusters63in1.cpp | 77 | none | A | - | 2/3/0 | 1 板无锚 |
| **F18** | 低 | 103.cpp, ks7030.cpp | 103 | none | A | - | 7/3/0 | 1 板无锚 |
| **F19** | 中 | 15.cpp, edu2000.cpp | 15 | none | B | B-cheat-cell | 3/3/1 | 1 板无锚 |
| **F20** | 高 | 106.cpp | 106 | cpu-tick | C | C1-cpu-tick | 3/3/0 | 0 |
| **F21** | 高 | vrc3.cpp | 73 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 3/3/0 | 0 |
| **F22** | 高 | vrc2and4.cpp | 21,22,23,25 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 3/3/1 | 0 |
| **F23** | 高 | transformer.cpp | - | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 3/3/4 | 1 板无锚 |
| **F24** | 高 | 09-034a.cpp | - | cpu-tick | C | C1-cpu-tick | 4/2/0 | 1 板无锚 |
| **F25** | 高 | ks7017.cpp | - | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 4/3/2 | 1 板无锚 |
| **F26** | 高 | vrc5.cpp | 220,547 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 4/4/0 | 1 板无锚 |
| **F27** | 高 | mmc1.cpp | 1,105,155,171 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C4-ts-pending-ruling | 4/8/2 | 0 |
| **F28** | 高 | onebus.cpp | 256 | cpu-tick | C | B-cheat-cell, C1-cpu-tick | 7/3/1 | 1 板无锚 |
| **F29** | 高 | fns.cpp | - | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C4-ts-pending-ruling | 7/7/0 | 1 板无锚 |
| **F30** | 高 | 90.cpp | 209,211 | cpu-tick | C | B-op10-ntamem, C1-cpu-tick, C3-hook2, C3-ppu-hook, C4-nt-map | 10/2/0 | 1 板无锚 |
| **F31** | 高 | bandai.cpp | 16,153,157,159 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C4-periph:barcode,eeprom | 6/6/1 | 0 |
| **F32** | 高 | coolgirl.cpp | 342 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C3-ppu-hook, C4-periph:cfi,flash, C4-ts-pending-ruling | 3/4/0 | 1 板无锚 |
| **F33** | 高 | n106.cpp | 19,210 | cpu-tick | C | B-cheat-cell, B-op10-ntamem, C1-cpu-tick, C2-audio:N106, C4-nt-map | 8/5/0 | 0 |
| **F34** | 高 | 69.cpp | 69 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C2-audio:NSF | 7/3/0 | 0 |
| **F35** | 高 | vrc6.cpp | 26 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C2-audio:VRC6 | 4/3/0 | 0 |
| **F36** | 高 | vrc7.cpp | 85 | cpu-tick | C | B-cheat-cell, C1-cpu-tick, C2-audio:VRC7 | 3/3/0 | 0 |
| **F37** | 中 | 164.cpp | 162,163,164 | hblank | B | B-cheat-cell | 6/5/0 | 0 |
| **F38** | 低 | rt-01.cpp | - | none | A | - | 1/2/6 | 1 板无锚 |
| **F39** | 低 | dream.cpp | - | none | A | - | 2/3/1 | 1 板无锚 |
| **F40** | 低 | novel.cpp | - | none | A | - | 2/3/2 | 1 板无锚 |
| **F41** | 低 | malee.cpp | - | none | A | - | 2/3/4 | 1 板无锚 |
| **F42** | 低 | sb-2000.cpp | - | none | A | - | 4/3/0 | 1 板无锚 |
| **F43** | 中 | 112.cpp | 112 | none | B | B-cheat-cell | 3/3/2 | 0 |
| **F44** | 中 | ks7037.cpp | - | none | B | B-cheat-cell, B-op9-mirrorw | 3/4/0 | 1 板无锚 |
| **F45** | 中 | pec-586.cpp | 257 | none | B | B-cheat-cell | 5/3/0 | 1 板无锚 |
| **F46** | 中 | 190.cpp | 190 | none | B | B-cheat-cell | 5/5/1 | 0 |
| **F47** | 中 | 32.cpp | 32 | none | B | B-cheat-cell | 6/3/0 | 0 |
| **F48** | 中 | 186.cpp | 186 | none | B | B-cheat-cell | 6/3/1 | 0 |
| **F49** | 中 | 68.cpp | 68 | none | B | B-cheat-cell | 9/3/0 | 0 |
| **F50** | 中 | sachen.cpp | 133,136,137,138,139,141,143,145,146,147,148,149,150,160,243 | none | B | B-op9-mirrorw | 11/23/4 | 0 |
| **F51** | 中高 | datalatch.cpp | 218 | none | C | C4-mirroring, C4-nt-map | 1/2/1 | 1 板无锚 |
| **F52** | 中高 | 96.cpp | 96 | none | C | C3-ppu-hook | 2/2/0 | 0 |
| **F53** | 中高 | mmc2and4.cpp | 9,10 | none | C | B-cheat-cell, C3-ppu-hook | 3/3/0 | 1 板无锚 |
| **F54** | 中高 | inx007t.cpp | 470 | none | C | C4-mirroring | 3/4/0 | 1 板无锚 |
| **F55** | 中高 | 80.cpp | 80,95,207 | none | C | C3-ppu-hook | 5/2/0 | 0 |
| **F56** | 中高 | dance2000.cpp | - | none | C | B-cheat-cell, C3-ppu-hook | 4/3/0 | 1 板无锚 |
| **F57** | 高 | cheapocabra.cpp | 111 | none | C | B-op10-ntamem, C4-nt-map, C4-periph:flash | 4/4/0 | 0 |
| **F58** | 高 | unrom512.cpp | 30 | none | C | C4-mirroring, C4-periph:cfi,flash | 3/10/0 | 0 |
| **F59** | 高 | mmc5.cpp | 5 | none | C | B-cheat-cell, C2-audio:MMC5, C4-ppu-io | 7/8/0 | 0 |

> 机器可读版：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分.csv`（逐板一行：族 / 风险 / 文件 / iNES 号 / UNIF 板名 / IRQ / 档 / 容量需求 / 能力成因）。
> 重新生成：
> ```powershell
> python scripts\mapper_audit\mapper_legacy_audit.py --out build\mapper_audit --families
> Copy-Item build\mapper_audit\families.csv docs\plans\FCEUX11-mapper全量Rust迁移-P3-族划分.csv -Force
> ```

### 1.4 派活建议（谁先干）

| 批次 | 族 | 理由 |
|---|---|---|
| **第 1 批** | ✅ 已完成（r3） | 低风险、有锚、非 UNIF-only；已全部合并 |
| **第 2 批·锚先行** | ✅ 已完成（r5） | 18 族 / 55 文件 / 42 真实无锚；4 个组级锚门禁已合入 |
| **第 2 批·pilot** | ✅ 已完成（r6） | origF40/F41（222/471）已迁 Rust；主树 ctest 92/92 |
| **第 2 批·剩余迁移** | 16 族（稳定键 origF02/F03/F04/F06/F07/F11/F12/F14/F19/F20/F21/F43/F44/F45/F46/F49） | 锚已齐；按迁移基线分 4 组 |
| **第 3 批** | 风险「中 / 中高」 | 需先有对应框架能力（已具备） |
| **第 4 批** | 风险「高」 | C1 tick / C2 音频 / C4 外设 |

### 1.5 第 2 批迁移基线（r6）

- 剩余 16 族 / 55 文件 / 42 真实无锚；锚已由 P3-2A 冻结，迁移不得重捕获。
- handler 225/226 已被 pilot 消耗；剩余预留仍为 147..224 与 227..231。
- sentinel 600..629 仍只预留，不提前写 unif.rs。
- 详见 docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批迁移基线-2026-12-29.md。

---

## 二、文件所有权协议（**冲突面的正式划分**）

### 2.1 agent 独占（族内私有，族间不冲突）

| 文件 | 说明 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/<新族>/**` | 族的 Rust 板模块（纯状态机） |
| `src/rust/crates/fceux11-mapper/src/boards/<新族>/profiles.rs` | 族的 profile 表（板码 / 写窗口 / 状态标签） |
| `tests/fixtures/golden_<族>_fingerprint.txt` | 族的冻结指纹（**一族一份** ⇒ 族间不冲突）。⚠️ 对 **UNIF-only 族**，这是**唯一**可用的锚手段 |
| `src/rust/crates/f11qa/src/runner/mapper_cases/<族>.rs` | 族的 byte-diff case 模块（**一族一个文件** ⇒ 族间不冲突；由 A1 拆出） |
| `tests/fixtures/golden_mapper/<板名>.bin` | 逐板金标（**按名唯一** ⇒ 不冲突） |
| `tests/fixtures/mapper_<板名>.nes` | 逐板夹具 ROM |
| `tests/f11qa/boards/mapper_<族>_test.cpp` | 族的 C++ 门禁 |
| `src/rust/crates/fceux11-mapper/src/boards/<新族>/tests.rs` | 族的 Rust 锁测试 |

### 2.2 集成者独占（**任何 agent 都不许直接改**）

| 文件 | 为什么集中 | 冲突性质 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | 族模块声明（每族一行） | 追加行冲突 |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs`（`FAMILIES` 表） | 族的分派行 | 追加行冲突 |
| `src/rust/crates/fceux11-mapper/src/ffi.rs` | C ABI 面（P1 冻结面） | 同一函数体冲突 |
| `src/rust/crates/fceux11-mapper/src/plan.rs`（op kind） | op 编号是**全局稀缺资源** | 编号撞车 |
| `src/rust/build.rs`（**手写** `#define` 清单） | 生成头的常量块（cbindgen 不覆盖） | 追加行冲突 |
| `src/mapper_rust_exec.cpp` | 执行器（op 9/10、22/23 的实现） | 同一 switch 冲突 |
| `src/mapper_rust_bridge.*` | 共享桥（HookHolder / ctx / cells） | 同一函数体冲突 |
| `src/rust/crates/f11qa/src/runner/mapper_cases/mod.rs`（`all()` 的拼装） | 每族一行 `out.extend(<族>::cases())` | 追加行冲突（**A1 已把 176 条旧 case 拆到 `migrated.rs`**，新族各自一个模块，不再改同一张表） |
| `tests/f11qa/boards/mapper_load_test.cpp`（A1 名单） | 每迁一板减一条 | 追加行冲突 |
| `tests/f11qa/boards/unif_load_test.cpp` · `tests/CMakeLists.txt` · `tests/tests.json` | 计数与注册 | 追加行冲突 |
| `src/rust/fceux11_rust.h`（**生成头，落在源树且 gitignored**） | 任何 Rust 改动都会重生成它 | 抢写 ⇒ 必须 worktree 隔离 |
| `build/`（**ninja 无锁**） | 编译产物 | 抢写 ⇒ 必须独立 build dir |
| 计划文档（主计划 / 本文件 / 逐板矩阵） | 取证档案 | 同段冲突 |

### 2.3 全局稀缺资源（**必须由集成者分配，agent 只能申请**）

| 资源 | 现状 | 需求上限 | 裁决 |
|---|---|---:|---|
| **op kind** | 已实装 1..26（26 = SetChr2r） | 下一号 27 | agent 提交需求清单，集成者按编号顺序发放 |
| **handler id** | 已用 0..226（硬上限 255，aux: u8） | 剩余迁移预留 147..224、227..231；缓冲 232..255 | 撞号 = 静默错配，必须集中分配 |
| **板码（board code）** | iNES 235 / UNIF 158；sentinel 300..335 已满 | 剩余 30 个 sentinel 预留 600..629 | 3 个 UNIF 名称复用 132 / 226 / 221；迁移时再写 unif.rs |

> op kind 与 handler id 是全局稀缺资源；剩余 sentinel 只预留，不提前写入 unif.rs。

---

## 三、隔离协议（**每个 agent 一个世界**）

### 3.1 工作树与构建目录

```powershell
# 集成者为每个 agent 建一个独立工作树（worktree 给的是完整源树副本 ⇒
# 生成头 src/rust/fceux11_rust.h 各写各的，天然解决抢写）
git worktree add --detach ..\wt-F07 main  # no branch
cd ..\wt-F07

# 每个 agent 用自己的 build 目录（ninja 在同一个 build 目录里无锁 ⇒ 并行必坏）
#   并且让 cargo 也落进自己的目录（src/rust/target 上 cargo 自带文件锁，
#   不隔离只会排队阻塞，不会损坏，但会拖慢别人）
$env:CARGO_TARGET_DIR = "$PWD\build-agent\cargo"
cmake -S . -B build-agent -G Ninja
cmake --build build-agent --config Release
ctest --test-dir build-agent -j 4 -LE perf
```

### 3.2 资源账

| 项 | 单 agent 占用 | 4 agent 并行 |
|---|---:|---:|
| build 目录 | ≈ 2.3 GB | ≈ 9.2 GB |
| cargo target | ≈ 4.2 GB | ≈ 16.8 GB |
| 编译 CPU | 4 并行编译 | 12 核只够 3 个同时满载 |

⇒ **磁盘要留 30 GB+**；**并发 3–4 个 agent 是甜点**；再加并发只会让每个都变慢，
总吞吐不再上升。

---

## 四、交付物格式（**agent 交什么，集成者才收什么**）

每个 agent 的交付 = **一个 commit（在自己的 worktree）** + **一份需求清单**（表格，随 commit 放在同目录的
`docs/plans/agent/<族>.md`）+ 自己的锚文件 + 变异体记录。

需求清单模板：

```markdown
| 需要 | 值 | 用途 |
|---|---|---|
| 新 op kind | 22 = SetMirrorW | ks7037 / sachen 的运行期镜像 |
| 新 handler id | 102 | 板自己的写处理器 |
| 板码 | 340 | 族的 board code |
| byte-diff case | mapper_ks7037 | 逐板金标 |
| A1 名单 | 移除 176 | 迁走后不再是「未注册板」 |
| 新测试 | tests/f11qa/boards/mapper_ks7037_test.cpp | 族门禁 |
```

**自检清单（agent 必须自证，缺一不算交付）**：
1. 自己的 worktree 里 `ctest -LE perf` **全绿**，且**四族冻结指纹逐字不变**；
2. 每条新断言**配了变异体并实跑**（注入 → 红 → 还原 → 绿），把读数写进交付文档；
3. 锚是**从 legacy 侧捕获**的（不是自捕获）——仓内教训：自捕获指纹曾 615 条断言全绿却零信息量；
4. 提交信息写明「族 / 板 / 锚来源 / 变异体读数」。

### 4.1 r4 实际交付口径

- 每族两个 detached commits：① legacy 锚提交；② 迁移提交。
- 不创建任何分支；集成者用 git merge --no-ff <commit> 合入 main。
- 锚先行 worker 只写族私有锚文件与交付文档，不改产品源码。

---

## 五、集成流程（**每批一次，串行**）

```text
agent 提交（各自 detached HEAD 的两个 commit）
   └─► 集成者：① 按编号顺序合并共享文件（op / handler id / 板码 / case / A1 / CMake / tests.json）
        ② 全量门禁：build + ctest -LE perf + Rust 锁测试 + 四族指纹零漂移
        ③ 合并到 main（一个集成提交，附本批读数）
        ④ 推 main ⇒ 一条 CI（f11qa）
   └─► 下一批
```

**一批 = 一轮集成 = 一次全量门禁 + 一条 CI** ⇒ 批次不宜太大；按 §1.4 的四批推进。

---

## 六、红线（**并行时最容易踩的五个坑**）

1. **撞编号**：两个 agent 各自申请同一个 op kind / handler id ⇒ 合并后静默错配 ⇒ **必须集中分配**。
2. **自捕获指纹**：并行时最容易图省事跳过 legacy 侧捕获 ⇒ 零信息量，纪律上直接判不合格。
3. **变异体污染**：注入期间**同一工作树不能有别人跑门禁** ⇒ worktree 隔离是前提。
4. **族边界重叠**：同一板被两个 agent 迁两次 ⇒ 划分必须互斥（靠 §1.3 的族表 + 集成者复核）。
5. **抢写生成头 / build 目录**：⇒ 隔离（worktree + 独立 build dir + `CARGO_TARGET_DIR`）。

---

## 七、前置动作（**并行开跑之前必须先做**）

| # | 动作 | 归属 | 为什么 |
|---|---|---|---|
| **A1** | **把共享的板级名单按族拆开** —— ✅ **已完成（2026-12-27）**：`mapper_byte_diff.rs` 的 176 条 case 表 → `runner/mapper_cases/{mod.rs, migrated.rs}`（新族各自加一个模块，集成者只在 `all()` 里加一行） | P1-5 的一个子项 | **不拆，当前 61 个族里每个族都要在 5 个共享文件上排队，并行收益归零** |
| **A2** | 出「族 ↔ 文件 ↔ 需求」映射表 | **已完成**（§1.3 + CSV） | 派活与冲突复核的底账 |
| **A3** | 确认 runtime 的子 agent 并发上限 | 首次派活时读工具返回的 `child_task_limit` | 决定并发数上限 |
| **A4** | P1 五步完成后，再启动 P3 | 计划 §四 | P3 依赖 P1 的能力面 |

> ⚠️ **A1 会动 `mapper_byte_diff.rs` 的结构** —— 它不在 rev 6 冻结的 ABI 面内（case 表不是 C ABI），
> 但仍属「共享文件重排」，**必须单独评审 + 单独提交**，且要在 P3 开跑前完成。

### 7.1 A1 的实测收敛（2026-12-27）

| 原计划的拆分对象 | 实际处置 | 理由（实测） |
|---|---|---|
| `mapper_byte_diff.rs` 的 case 表（176 条） | ✅ **已拆** → `runner/mapper_cases/{mod.rs, migrated.rs}`；`mapper_cases()` 改为拼装 `mapper_cases::all()` | 每个 P3 族必碰、顺序敏感（和 C++ 表 + 帧预算锁死）、有 `assert_eq!(len, 176)` 计数锁 ⇒ 单个共享文件 = 串行点。拆分**行为中性**：仍 176 条、顺序不变（新增 `table_order_is_frozen` 锁住；变异体交换两条 case ⇒ 红 ⇒ 还原 ⇒ 绿） |
| `mapper_extmmc3_probe.h` 的 fingerprint 表 | ❌ **不拆** | 它是**外部 MMC3 一族**的产物（该族已迁完）⇒ **没有 P3 族会碰它**；新族各自一个 `golden_<族>_fingerprint.txt` ⇒ 本来就无冲突 |
| `kUnregisteredBoardPowerMappers[]`（A1 名单 43 个号） | ❌ **不拆**（留集成者独占） | 实测 43 个号散在 **21 个族**里（另有 8 个号不对应已注册板文件）⇒ 拆成 21 个头文件得不偿失；它是一个**集合**（无序）⇒ 「删一行」的合并不冲突，集成者一次搞定 |
| `tests/CMakeLists.txt` / `tests/tests.json` | ❌ **不拆**（留集成者独占） | 每族新增一个测试文件 = 追加一行，**只追加** ⇒ 合并不冲突 |

---

### 7.2 r4 前置（已完成 / 待执行）

| # | 动作 | 状态 |
|---|---|---|
| A5 | 审计锚盘点改为读取 runner/mapper_cases/*.rs | ✅ 已完成；修复 A1 拆分后的零 case 误读 |
| A6 | op 26 SetChr2r + mapper_op_chr2r_test | ✅ 已完成；执行器与 Rust 编号变异闭合 |
| A7 | 刷新族表 CSV / 协议 r4 / 第 2 批执行基线 | ✅ 本次完成 |
| A8 | 30 个 sentinel 板码只预留、不提前写 unif.rs | ✅ 预留 600..629；迁移时逐族落表 |

### 7.2 r6 前置（已完成）

| # | 动作 | 状态 |
|---|---|---|
| A9 | P3-2B pilot origF40/F41 迁移 | ✅ 已完成；handler 225/226，锚原样通过 |
| A10 | pilot 后刷新族表/协议/迁移基线 | ✅ 本次完成（59 族 / 低 16） |

## 八、与主计划的关系

- 主计划 §四 的**阶段编排与出口判据不变** —— 并行是**编排内部的执行方式**，不改变任何出口判据。
- 本文件是 §四「P3..Pn · 按族分批」的**执行细则**；§1.4 的四批划分可直接作为 P3 的批次顺序。
- P0 的逐板矩阵（141 文件 × 13 维度）是本协议的**事实底座** —— 族划分、风险分级、共享文件预测
  全部从它推导，不必重新清点。

---

## 九、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r6** | **2026-12-29** | **P3-2B pilot 完成并刷新剩余迁移基线**：origF40/F41（222/471）迁 Rust，handler 225/226；主树构建 EXIT=0 · ctest **92/92** · mapper **340/0** · formats 171/0 · f11qa 185/0 · license 698/58 · UNIF 67/0 · 审计基线 rebase 后 self-test 6/6；生成器刷新为 59 族 / 低 16 / 无锚 63，剩余 16 族按稳定键进入迁移。 |
| **r5** | **2026-12-29** | **P3-2A 锚先行完成**：4 个 detached worker 交付 18 族 / 55 文件 / 42 真实无锚的 legacy 冻结锚（1758 步、1806 断言、14/14 变异）；4 个组级锚门禁合入 `main`，主树 ctest **91/91**；未迁板、未改产品源码/handler/op/sentinel。下一阶段 = P3-2B 迁移，先做 `origF40/F41` pilot。 |
| **r4** | **2026-12-29** | **第 2 批派活基线刷新**：A1 拆分后的审计锚盘点修复（读取 mapper_cases/*.rs）；当前生成器 61 族 / 低 18 / 无锚 65；第 2 批 18 族 / 55 文件 / 42 真实无锚；op 26 SetChr2r 前置；handler 147..231 保守预留；30 个 sentinel 预留 600..629（3 个 UNIF 名称复用 132/226/221）；worktree 改为 detached、交付改为锚提交 + 迁移提交。 |
| **r3** | **2026-12-29** | **P3 第 1 批执行完成（F01 / F05 / F15 / F47 / F48）**：按 §1.4 选「低风险 ∧ 锚缺口 0 ∧ 非 UNIF-only」五族，4+1 个 worker 在 detached worktree 并行（未建分支），各自先 legacy 捕获族级指纹再迁移 → 集成者 5 个 `--no-ff` 合并。新增加性 op **24/25**（SetPrg16r/SetPrg32r，F05 supervision 需要；执行器 + 测试）；handler id **113..=146** 按族分块发放；UNIF 覆盖 64→67；主树构建 EXIT=0 · ctest **86/86** · mapper 316/0 · formats 171/0 · f11qa 185/0 · license 694/58 · 审计自检 6/6 · 变异体 73/73。下一空闲 handler id **147**、op kind **26**。逐族细账见各族 `docs/plans/agent/Fxx.md` 与 `docs/plans/FCEUX11-mapper全量Rust迁移-P3-第一批收口-2026-12-29.md`。 |
| **r2** | **2026-12-27** | **A1 已完成（共享名单按族拆开的第一刀）**：① `mapper_byte_diff.rs` 的 **176 条 case 表** → `runner/mapper_cases/{mod.rs, migrated.rs}`（新族各自加模块；集成者只在 `all()` 里加一行）；② `mapper_cases()` 改为拼装 `mapper_cases::all()`，**行为中性**：仍 **176 条**、**顺序不变**（新增 `table_order_is_frozen` 锁，变异体 M-A7 交换两条 case ⇒ 红 ⇒ 还原 ⇒ 绿）；③ 实测收敛：fingerprint probe ❌ 不拆（单族产物，无 P3 族碰）、A1 名单 ❌ 不拆（43 号散在 21 族，且是无序集合）、CMakeLists/tests.json ❌ 不拆（只追加）⇒ 这三处留集成者独占；④ 验证：`cargo test -p f11qa` **185/0**（184 + 1 新锁）· 集成 15/0 · `ctest -LE perf` **72/72** · 四族指纹零漂移。**未改产品代码、未改 ABI、未迁板。** |
| **r1** | **2026-12-27** | **P3 族划分与并行执行协议定稿。** ① 族划分由**生成器**产出（`scripts/mapper_audit/mapper_legacy_audit.py --families`）：141 个已注册 legacy 板文件 → **66 族**（最大 8 板/族），风险 **低 23 / 中 12 / 中高 6 / 高 25**，无锚 **64**；② 文件所有权协议：agent 独占 7 类 / 集成者独占 13 类，**op kind 与 handler id 是全局稀缺资源，必须集中分配**；③ 隔离协议：每 agent 一个 `git worktree` + 独立 build dir + `CARGO_TARGET_DIR`（生成头落在源树 ⇒ worktree 隔离自动解决抢写）；④ 交付物格式 + 四批派活建议 + 五条红线；⑤ 前置动作 **A1**（把共享的板级名单按族拆开）是并行的**结构性前提**，归 P1-5 子项。**未迁板、未改产品源码、未 push。** |