# FCEUX11 — mapper Rust 移植：框架化与 datalatch 族收口 · 构建计划

> **STATUS: 已收口（2026-12-12 立项 r1 → 2026-12-13 r14；内容冻结，14 轮全部落地）** ——
> **业主原则（r4）：Rust 迁移尽量不保留 legacy 代码**。由此 **P3 的出口从"迁 N 板"改为"整族清零"**
> （26/26 迁完 + `Latch_Init` 与共享静态量删除）。
> 两个硬前置：**前置 A** 扩 `setchr8r` op kind（**r7 落地**）· **前置 B** UNIF 装载器专项（**r8 落地**，另立计划并归档）。
> **P0 ✅（r3）· P1 ✅（r5，五提交）· P2 ✅（r6，两提交）· P3-0 ✅（r7/r8）· P3 ✅（r9–r13）· P4 ✅（r14）。**
> **终态实测**：`datalatch.cpp` 30 个 `LatchRustInit` 蹦床 / 30 条注册 / `Latch_Init(` = 0 ·
> A1 名单 75 → 62 · `ctest -LE perf` **61/61** · latch 指纹 **40 用例 / 615 断言全绿** ·
> mapper crate **104/0** · 175 案 byte-diff **169 pass / 6 skip / 0 fail**。
> **版本号未动；未 push、未 tag、未发版**（须业主另行明示）。
> **坐标口径**：`main` @ `4281c68`（v2.1.1 发布后）读码，2026-12-12 实测。
> **前置成果**：mapper 0（NROM）随 **v2.1.0** 发布、datalatch 族四板（2/3/7/13）随 **v2.1.1** 发布；
> 两次迁移的范式（零依赖叶子 crate + 冻结指纹 + 变异腿 + 唯一 C ABI 调用点）见
> `docs/history/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md` 与
> `docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md`（均已归档、内容冻结）。
> **本计划的定位**：不再按"数量"扩面，而是**先把两次成功的经验沉淀成一套框架**，
> 再用它**一次性整族清零**（datalatch 剩余 26 处调用 + 删除整套共享机制）——**半迁不留 legacy 岛**。

> 📌 **文档现状（r8 补记）—— §一 是立项时的快照，不是当前事实。**
> 今天（2026-12-12）P1 / P2 / 两个前置都已落地，下面这些**已被推翻**，别照着做：
> ① **§1.1 两套执行器 / 两套 ABI**（P1 收敛为 `src/mapper_rust_exec.*` + 唯一一套 `fceux11_mapper_*`）；
> ② **§1.5 的四条覆盖洞全部关闭**（P2 修 1/2/3 · 前置 B 修 4）；
> ③ **§〇 G1/G2 的"现状"列**、**§六 G3 的"1..13"**、**§七 R5 的"UNIF 无锚"**、**§八 登记项 4/5**
>    均已按 r5–r8 更新（各节就地标注了）。
> **当前状态以 §四 各收口块与 §九 变更记录为准**；坐标以源码为准（AGENTS 治理表同款口径）。

---

## 〇、定位与范围

| 编号 | 目标 | 现状 |
|---|---|---|
| **G1** | **框架收敛**：单一计划执行器 · 统一 C ABI · op/handler 常量进生成头 · board profile 扩展 · 共享指纹夹具库 | ~~两套执行器、两套 ABI、常量到不了 C++、夹具各写一份~~ ⇒ **r5 已收敛**（`mapper_rust_exec.*` + 唯一 `fceux11_mapper_*` + `golden_common.h`） |
| **G2** | **失败语义与覆盖洞**：Rust 路径的 init 失败必须让装载失败（并修掉"失败标志只由 `NROM_Init` 清零"的连锁毒化）· `$6000` 写窗口 op 补断言 | ~~失败标志只写不读 / 只由一处清零；该 op 零覆盖~~ ⇒ **r6 已关闭**（唯一共享标志 + loader 入口清零 · W1 用例） |
| **G3** | **datalatch 族整族清零（✅ r9–r13 完成）**：26 处 `Latch_Init` 调用**全部**迁到 Rust 并**注册为单一拓扑** ⇒ 删除 `Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` 与 8 个共享静态量。**出口是"legacy 清零"，不是"迁了多少板"** | ✅ 终态实测：`datalatch.cpp` 内 `Latch_Init(` = **0**、共享静态量零命中、30 个蹦床 / 30 条注册（26 + 已迁四板）、A1 名单 **75 → 62**、`addrlatch.cpp` 零改动 |
| **G4** | **不扩到别的家族**：addrlatch（需新 ABI 维度）· MMC3/MMC5（需定时/事件通道）· 一次性板（无耦合收益）**一律不动** | — |

**成功长什么样**：
① `src/` 下**只有一份** plan 执行器与**一套** board 参数化的 C ABI；② op/handler 常量在生成头里可见
（C++ 不再写字面量）；③ 两套既有冻结指纹（mapper 0 与 latch 四板）在收敛后**逐字不变**；
④ Rust init 失败会让装载失败，且有一条**可红**的锁；⑤ **P3 达成时**：
`grep -c "Latch_Init(" src/boards/datalatch.cpp` == **0**、8 个共享静态量清零、
**26 板全部注册（单一拓扑）**、A1 名单同步、`mapper_load_test` 与 175 案全绿、其余文件零回归。

**明确排除**：

- **不改任何金标/期望值**：`tests/fixtures/golden_mapper/*.bin`、`golden_savestate_hashes.json`、
  `tests/tests.json`、两份冻结指纹 JSON。出现漂移一律视为**实现错**。
- **不动 `src/boards/addrlatch.cpp`**（它有**自己独立**的 `Latch_Init` 与静态量，且维度更多，见 §1.3）。
- **不动 MMC3 / MMC5 及任何带 IRQ / 定时 / 扩展音频的板**（见 §2.7 的框架前提）。
- **不修 UNIF 装载器**（三条缺陷已在 datalatch 计划 R21–R23 登记，属另立专项 + 发版评审）。
- **不"按 NESdev 规范修正"任何行为**（parity-first 口径不变）。
- 不做性能优化、不改版本号、不动 F11QA 期望值文件。
- **push / tag / 建分支 / 发版**：须业主另行明示。

---

## 一、事实底座（全部实测，2026-12-12）

### 1.1 框架重复面（G1 的依据）

| 维度 | 实测 | 后果 |
|---|---|---|
| 计划执行器 | `src/mapper0_rust.cpp` 与 `src/mapper_latch_rust.cpp` **各有一份** `apply_op` / `apply_plan` | op 表冻结 13 kind，两份实现必然漂移（latch 版已多出 handler id 分支与硬错误语义） |
| C ABI | `ffi.rs` **7** 处 `#[unsafe(no_mangle)]` + `ffi_latch.rs` **9** 处 ⇒ 两套手写符号 | 符号数随家族线性增长；两套各自维护 |
| 常量到不了 C++ | `src/rust/build.rs` 的 `extract_body` 合并各 crate 头时**丢掉所有 `#define`**，而 cbindgen 把 Rust `const` 发成 `#define` | `HANDLER_LATCH_WRITE` 在 C++ 只能写**字面量 1 + 注释**（datalatch 计划 R18）⇒ 错配只靠指纹兜底 |
| 指纹夹具 | `mapper0_golden_test.cpp` **13,281 B** · `mapper_latch_golden_test.cpp` **45,421 B** · `mapper210_mirror_test.cpp` **21,994 B** —— 各自合成 ROM、各自探针、各自捕获模式 | 每个新家族的固定成本降不下来 |
| board profile | 现 trait 只覆盖四板；`power()` 里写窗口是**硬编码 `0x8000-0xFFFF`**（注释明说"是常量而不是板方法"） | 剩余 26 板的写窗口有 **9 种**（§1.2）⇒ 必须扩 profile |

### 1.2 datalatch 族剩余规模与维度（G3 的依据）

`src/boards/datalatch.cpp`：**27 处 `Latch_Init(`**（1 定义 + **26 调用**），去重后 **24 个 sync 函数**。

**引擎调用面**（逐个 sync 体实测）：只用 `setprg16` / `setprg32` / `setprg8r` / `setchr8` / `setchr4` /
`setmirror` —— **全部落在现有 13 个 op kind 内**；**唯一例外是 `setchr8r`，只有 `M29Sync`（mapper 29）用**
⇒ 26 处里 **25 处**无需扩 op 表。

**维度分布**：

| 维度 | 取值 |
|---|---|
| 写窗口（`adr0-adr1`） | **9 种**：`0x8000-0xFFFF`（多数）· `0x8001-0xFFFF` · `0x7000-0x7FFF` · `0x6000-0x6FFF` · `0x6000-0xFFFF` · `0x6000-0x7FFF` · `0x4100-0x7FFF` · `0x4020-0x5FFF` |
| 初值（`latcheinit`） | `0`（多数）· **`~0`**（M86 / M87 / M97 / M101 / M107，5 板） |
| `wram` | `1`（M29 / M240 / M241，3 板）· 其余 `0` |
| `busc` | **26 处全为 0**（无 bus conflict） |
| 其它静态量 | **只有 `M78Sync` 读 `submapper`**（已在 `LatchSpec` 内） |

**已有的状态体金标**：`tests/fixtures/golden_mapper/` 共 **152** 个；本次可映射的 11 个板
（11 / 38 / 66 / 70 / 78 / 86 / 87 / 89 / 93 / 94 / 97）**全部已有状态体金标** ⇒ P3 的状态体维度有现成锚，
新增工作量集中在**总线效果**（窗口 / 镜像 / WRAM）。其余板的清点见 P0。

### 1.3 addrlatch 家族：为什么**不是**下一个（实测）

`src/boards/addrlatch.cpp` 有**自己独立**的 `Latch_Init`，**24 处调用**，且维度更多：

- `latche` 是 **uint16**（不是 uint8）；
- 多一个 **`defread`（`readfunc`）**：`Latch_Init(info, proc, readfunc func, linit, adr0, adr1, wram)`，
  传空时回落 `CartBROB`（开放总线读）⇒ 需要"安装**自定义读处理器**"的 op，现表只有 `INSTALL_READ(aux=0 → CartBR)`；
- 多一个 **`dipswitch`** 静态量与 **`Reset` 钩子**（`info->Reset = LatchReset`）。

⇒ 它需要的是**新 ABI 维度**（16 位 latch / 读处理器 / Reset 相位），不是"再迁一族"那么简单。

### 1.4 规模与覆盖率（引用时必须写明分母）

- iNES board 条目 **221**（`ines_bmap.h` 真实表行 236 − UNIF/UNL 15；口径见 v2.0.5 计划 R15）
- 冻结金标板 **152**（`tests/fixtures/golden_mapper/*.bin`）
- 已迁 **5**（mapper 0 + 2/3/7/13）⇒ **2.3%**（分母 221）/ **3.3%**（分母 152）

### 1.5 既有覆盖洞（G2 的依据）

1. **Rust init 失败不会让装载失败**：`src/mapper_latch_rust.cpp` 的 `g_init_failed` /
   `g_last_plan_len` / `g_last_plan_errors` 在匿名命名空间里**全仓无读者**（datalatch 计划 §8.9）。
2. **失败标志只由 `NROM_Init` 清零**：`clear_mapper_init_failed()` 只在 `src/mapper0_rust.cpp:144` 调，
   而 `src/ines_init.cpp:99` 与 `src/unif_load.cpp:121` **两个 loader 都查** `mapper_init_failed()`
   ⇒ 任何非 NROM 板级 init 失败会**连锁毒化后续所有装载**（datalatch 计划 R23）。
3. **`$6000` 写窗口（`CartBW`）op 零覆盖**：现有 15 个指纹用例的程序只写 `$8000`
   ⇒ 误删该 op 门禁不会红（datalatch 计划 §8.8）。
4. **UNIF 路径无任何 parity 锚**（datalatch 计划 R16/R21–R23）：迁的板越多，"parity 只覆盖 iNES"这句话的
   适用范围越需要被明确写出来。

> 📌 **r6/r8 补记：本节四条已全部关闭** —— ① ② 由 **P2** 关闭（唯一共享失败标志 + 两个 loader 入口清零
> ⇒ 修 R23；`mapper_init_failure_test` 是可红锁）· ③ 由 **P2 的 W1 用例**关闭（指纹 236 → 252）·
> ④ 由 **前置 B** 关闭（仓内首个 `.unf` 夹具 + `unif_load_test` 14 条 + 解析器 8 条单测）。
> 本节其余内容是立项快照。

---

## 二、架构裁决

### 2.1 单一计划执行器

把 `apply_op` / `apply_plan` 收敛为**一份**（建议落在新的 `src/mapper_rust_exec.{h,cpp}`），
`mapper0_rust.cpp` 与 `mapper_latch_rust.cpp` 只保留各自的 trampoline / 生命周期 / Cart 子类。
**硬错误语义统一**：未知 op kind、未知 handler id 一律 `FCEU_PrintError` + 置失败标志 + 停止应用。
**验收**：收敛后两份冻结指纹逐字不变。

### 2.2 统一 C ABI（board 参数化）

latch 那套已经是"create 时按 board 分派"的形态 ⇒ **把 mapper 0 折进同一套 ABI**，全仓只留一套符号。
**常量进生成头**：`build.rs` 增加一段显式常量块（`enum` 或 `static const`，绕开被丢掉的 `#define`），
把 op kind 与 handler id 编号导出到 `fceux11_rust.h` ⇒ C++ 侧**不再写字面量**。
⚠️ 改 `build.rs` 后必须**直接查生成头内容**（坑 10：两个 cargo target 目录共用该头，谁最后跑谁写）。

### 2.3 board profile 扩展

`LatchBoard`（或更名后的通用 trait）新增：**写窗口 `adr0/adr1`** · **初值 `init`** ·
**`wram` 默认值**（已有）· **是否支持 bus conflict**（已有）· **可选读处理器**（为 addrlatch 预留，本轮不实现）。
`power()` 不再硬编码 `0x8000-0xFFFF`。

### 2.4 op 表：**扩容一处（前置 A），推翻 r2 的 Q2**

`setchr8r`（mapper 29）不在 13 个 kind 内。**业主裁决（r4，推翻 r2 的 Q2）：扩** ——
理由是**"不保留 legacy"原则不允许留 legacy 岛**，而 mapper 29 是整族清零的硬前置。
扩容面（**必须一次改齐**）：`plan.rs` 常量（`SetChr8r = 14`）· 生成头常量块 · 执行器 ·
守卫断言（op kind 编号表扩到 14）· `MAX_PLAN_OPS` 余量单测复核（26 板实测最大 8 op/plan，16 仍充裕）。
⚠️ 这是**跨家族契约**的变更 ⇒ 单独提交、单独评审，不与 P1 混在一起。

### 2.5 失败语义契约

**init 失败必须让装载失败**（与 mapper 0 的契约一致）。落地要点：
① 每个 Rust 板级 init **开头清标志**（修掉 R23 的连锁毒化）；② loader 侧继续查 `mapper_init_failed()`；
③ **必须配一条可红的锁**（否则是哑弹）——本轮把"失败路径"做成**可触发**（例如注入式：
`#[cfg(test)]` 或环境变量探针，参照 GBA 线的 `INJECT_FRAME_PANIC` 范式），并做双向变异验证。

### 2.6 共享指纹夹具库

把三处重复的**ROM 合成 / 探针 / 捕获模式**抽成 `tests/f11qa/boards/` 下的公共头（header-only），
各 golden test 只写"用例矩阵 + 期望"。**验收**：抽库后两份既有指纹**逐字不变**，
且新家族的夹具代码量显著下降（给出实测行数对比）。

### 2.7 业主裁决（r4 终态；r2 三项已被 r4 部分推翻）

| 编号 | 问题 | **裁决** |
|---|---|---|
| **原则** | Rust 迁移是否允许留 legacy 岛 | ✅ **不允许**（r4）：迁移的出口是**legacy 清零**，半迁（留 1/2/15 个 legacy 用户）视为**不达标** |
| **Q1** | 规模：26 处一次迁完 / 只做框架 / 小试点 | ✅ **26 处一次迁完**（r2 定，r4 保留）—— 且**必须 26/26**，否则达不到"清零" |
| **Q2** | mapper 29（需 `setchr8r`）：保留 legacy / 扩 op kind | 🔄 **r4 推翻 r2：扩 op kind**（前置 A）。"保留 legacy"与原则冲突 |
| **Q3** | 失败语义范围：只接 latch / 全局统一（含修 R23） | ✅ **全局统一（含修 R23）**（r2 定，r4 保留） |
| **Q4** | C 类两板（UNIF-only `A65AS` / `11160`）：剔除 / 先修 UNIF 再迁 | ✅ **暂不迁**（r4）：它们今天不工作（R22）、无 legacy 行为可对齐、无锚 ⇒ 依赖**前置 B**（UNIF 装载器专项） |
| **Q5** | B 类 13 板的状态体口径：空体+不注册 / 注册+统一体 | ✅ **注册 + 统一 17 字节体**（r4，**修正 P0 时的建议**）：整族清零要求单一拓扑；且**状态体不进存档**（唯一消费者是 175 案 harness）⇒ 零用户可见影响，反而让这 13 板首次进入 byte-diff 覆盖 |

⇒ 裁决已写入 §2.4（op 扩容）、§三（单一拓扑）、§四（P3 暂停 + P3-0 两个前置 + P3 出口改写）、
§六（守卫）、§七（风险）与 §八（登记项）。**本计划无未决项。**

### 2.8 框架设计的工程合理性核查（r4 新增，全部实测）

| # | 核查项 | 结论 |
|---|---|---|
| 1 | **单一拓扑是否安全**（26 板全部注册后，Power/Reset 会不会递归） | ✅ **安全**。`MapperStrategyA` 构造时**显式排除 forwarder**（`mapper_strategy_a.h:56-66`：`Power != &CartInfo_PowerForward` 才捕获）⇒ 捕获到的是板级指针，forwarder 装上后不会回环；`latch` 板**不设 `info->Reset`** ⇒ `legacy_reset_` 保持 null ⇒ `on_reset()` 空实现（与今天未注册时的 no-op 等价） |
| 2 | **统一 ABI 是否可行** | ✅ mapper 0 现为 6 符号（`probe/create/power/write/snapshot/close`），latch 为 8（多 `begin` / `resync`）。NROM 补 `begin`（空 plan）与 `resync`（幂等重放）即可折进同一套 board 参数化 ABI |
| 3 | **op 容量** | ✅ `MAX_PLAN_OPS = 16`；26 板实测单 plan 最大 **8** op（`BMCA65ASSync` 4 op + power 期 4 op）⇒ 扩容 `setchr8r` 后仍充裕 |
| 4 | **注册带来的语义变化（必须显式记录）** | ⚠️ 两处：① **Close** —— 注册后 `info->Close` 被 forwarder 顶掉 ⇒ legacy `LatchClose`（关闭时释放 WRAM）**不再运行** ⇒ WRAM 改为"下次 init 释放"（与已迁四板一致，**非字节可见**）；② **A1 名单** —— 13 个号须从 `kUnregisteredBoardPowerMappers`（75 号）移出，`mapper_load_test` 的 A1-S1/S2 需同步（A1-S2 已支持条件断言：注册 ⇒ 断言 `Power` 是 forwarder） |
| 5 | **状态体统一是否安全** | ✅ `save_mapper_state()` 全仓唯一调用点是 `src/f11qa_bridge.cpp:360`（175 案 harness），**不进存档** ⇒ 给 B 类补 17 字节体**零用户可见影响**；这 13 板今天无金标，故也不存在"金标漂移" |
| 6 | **是否需要"双拓扑 + close 分叉"过渡设计** | ❌ **不需要**（r4 修正 P0 时的中间建议）。既然 P3 要求 26/26 全部注册，终态就是**单一拓扑**；B 类"未注册直连"只是**今天**的形态，不是要保留的目标态 ⇒ 框架少一套语义，更统一 |

---

## 三、目标架构

```
src/rust/crates/fceux11-mapper/        零依赖叶子 crate（不变）
  plan.rs            op kind 表：13 个冻结 + 【前置 A】SetChr8r = 14
  core/              【新增】板无关核心：spec / 状态体骨架 / 生命周期相位
  boards/
    nrom.rs          mapper 0
    latch/…          datalatch 族（现有四板 + 剩余 26 板的 profile 与 sync）
  ffi.rs             【收敛】唯一一套 C ABI（board 参数化；NROM 的 begin/resync 取空/幂等实现）
src/mapper_rust_exec.{h,cpp}           【新增】唯一 plan 执行器 + 失败标志
src/mapper0_rust.{h,cpp}               只留 trampoline / 生命周期 / Cart
src/mapper_latch_rust.{h,cpp}          同上
src/boards/datalatch.cpp               【P3 终态】26 处调用全部走 Rust trampoline；
                                       Latch_Init / LatchPower / LatchWrite / LatchClose /
                                       StateRestore 与 8 个共享静态量【全部删除】
tests/f11qa/boards/golden_common.h     【新增】ROM 合成 / 探针 / 捕获模式
```

**不变式**：Rust 不读总线、不回调 C++、不持函数指针；C++ 是唯一写 Bus 的地方；
"bank 号 → 页表指针"的掩码数学仍只有一份实现。
**拓扑不变式（r4）**：**单一拓扑** —— 所有迁到 Rust 的板**一律注册**（`MapperEntry` + Rust Cart），
Power/Reset/Close 一律走 forwarder → `MapperStrategyA` 捕获的板级指针；**不存在"未注册直连"的 Rust 板**。

---

## 四、阶段编排

> ⚠️ **出口判据写法**（沿用 datalatch 计划的规矩）：先写"**允许的改动范围**"，再写"**必须为空的检查**"，
> 不写"零改动"这种绝对句。

### P0 · 清点与基线（不写业务）—— ✅ **已收口（r3）**

1. **26 处调用的精确清单**：板号 / 名称 / Init / sync / 写窗口 / init / wram / busc / 状态体形状与长度 /
   是否已有 `golden_mapper` 金标 / Cart 子类是否自定义 `save_mapper_state()`。
2. **op 需求表**：逐板列出 sync 用到的引擎调用，标出落在 13 kind 内的与**不在**内的（预期仅 `setchr8r`）。
3. **框架重复面基线**：两套执行器 / 两套 ABI / 夹具体量 / 生成头常量缺失 —— 逐项留证。
4. **不动任何实现**；两份既有指纹与全部门禁保持绿（作为 P1 收敛的对照基线）。

**出口**：清单与需求表入档（**§十 附录 A**）；`git diff` 只含 `docs/plans/`。
**收口结论（r4）**：26 处**分三类形态**（A 11 已注册 / B 13 在 A1 名单内未注册 / C 2 UNIF-only）；
P0 推翻了 r1/r2 的隐含假设"26 处是同一种迁移形态"，并直接导致 r4 的范围重构（整族清零 + 单一拓扑）。

### P1 · 框架收敛（不迁新板）—— ✅ **已收口（r5，五个提交）**

**收口读数（2026-12-12，五个提交全部本地提交、未 push）**：

| 提交 | 内容 |
|---|---|
| `2075a8e` | ① 单一计划执行器 `src/mapper_rust_exec.{h,cpp}`（Env 参数化：tag / wram / 额外处理器表 / 每族各自标志存储） |
| `a9fe6f1` | ② 统一 C ABI（`fceux11_mapper_*` 8 符号）+ crate 按 §三 重组（`core/` + `boards/`，`ffi_latch.rs` 删除，ABI_REVISION 2+1 ⇒ 3） |
| `2761202` | ③ op / handler 常量进生成头（build.rs 手工常量块 17 条 + 执行器 16 条 static_assert + Rust 头锁） |
| `df95b0a` | ④ board profile 扩展（`write_window()` / `latch_init()` + 测试板证明核心真的读 profile） |
| `7ad9697` | ⑤ `tests/f11qa/boards/golden_common.h`（两个 golden test 的重复夹具抽公共头）+ G1/G2 源码扫描守卫 |

**门禁（终态实测）**：全量构建 exit 0 · `ctest -LE perf` **58/58** · mapper0 指纹 **64/0** ·
latch 指纹 **236/0** · `mapper0_phase_test` **8/0**（`plan_len==8`）· `mapper_load_test` **10/10** ·
CI 同款两条 cargo **全 0 failed**（mapper **115/0** · f11qa 184/0 · formats 160/0 · gba-core 249/0/2 ignored ·
debug 94/0 · media 52/0 · lua 54/0 · utils 51/0 · core 33/0 · rom-tests 2/0 · GBA 隔离 303/0/20 ignored）·
许可证头 EXIT=0 · `tests/fixtures/` 与 `src/boards/` 零改动。

**变异腿（P1 期间闭合 5 条）**：G4 头锁（删一条常量 ⇒ RED）· profile 写窗口硬编码 ⇒ RED ·
profile 初值硬编码 ⇒ RED · G1+G2（临时放第二个执行器定义 + 第三个 ABI 调用点 ⇒ 双双 RED）·
全部还原后全绿、工作树无 `MUTATION-` 残留。

**收口时的三处口径更正 / 登记**（如实记录）：
1. **G1 的字面写法不可能成立** —— `grep -rln "apply_plan" src/*.cpp` 会命中三个文件（两个桥接是**调用方**）
   ⇒ 判据应读作「只有 `src/mapper_rust_exec.cpp` **定义**它」，已落成 Rust 锁
   `only_one_cpp_file_defines_the_plan_executor`。
2. **新登记一条构建观察**：改 `build.rs` 后**首次**全量构建会撞生成头竞态（TU 在 cargo 重写
   `fceux11_rust.h` 之前被编译 ⇒ 13 个 case 全报 C2065）⇒ 重跑即绿；根治要给含该头的 TU 加对
   rust build 目标的顺序依赖，属构建系统改动，**不在 P1 范围**，另立小项。
3. **两条既有夹具缺陷只登记不修**（诊断面，改它们属「顺手改」）：`diff_bytes` 三处调用传同一个
   vector（死代码）· `field_after` 无上界（缺字段会静默取到下一个用例的值）。
   另：`mask_in_place` 在公共头里**逐字沿用无跳过扫描**（加「匹配后跳过」会改变自重叠 needle
   的掩码结果，与指纹捕获时的行为不等价）。

**允许的改动范围**：`src/mapper_rust_exec.*`（新增）· `src/mapper0_rust.*` · `src/mapper_latch_rust.*` ·
`src/rust/crates/fceux11-mapper/src/{ffi.rs, core/*, boards/*}` · `src/rust/build.rs`（常量块）·
`tests/f11qa/boards/golden_common.h`（新增）与两个 golden test。

**必须为空的检查**：`src/boards/*.cpp` **零改动**；`plan.rs` 的 13 个 kind 编号与语义**零改动**
（**扩容 `setchr8r` 属前置 A，不在 P1 内**）；`git diff --stat -- tests/fixtures/` **为空**。

**行为出口**：mapper 0 指纹与 latch 指纹 **236/0 逐字不变**；Rust 单测全绿；
`ctest -LE perf` 项数不减；生成头里能查到 op/handler 常量。

**框架要求（r4 修订）**：**只做单一拓扑**——不引入"注册 / 未注册"双拓扑与 close 分叉
（§2.8 第 6 条：那是今天的形态，不是目标态）；board profile 仍按 §2.3 扩展（写窗口 / init / wram），
`begin` / `resync` 两个相位在统一 ABI 里对 NROM 取空/幂等实现。

### P2 · 失败语义与覆盖洞（Q3 裁决：全局统一，含修 R23）—— ✅ **已收口（r6，两个提交）**

**收口读数（2026-12-12，本地提交、未 push）**：

| 提交 | 内容 |
|---|---|
| `d72786f` | ① 失败标志全局统一 + R23 修复 + 可触发探针 + 新 ctest 项 `mapper_init_failure_test` |
| `ff5fb3c` | ② `$6000` 写窗口用例 W1（指纹只增不改，+24/−0 行） |

**门禁（终态实测，单次串行全量构建后）**：构建 exit 0 · `ctest -LE perf` **59/59**（58 + 新项）·
mapper0 指纹 **64/0** · latch 指纹 **252/0**（16 用例）· `mapper0_phase_test` **8/0** ·
`mapper_load_test` **10/10** · `mapper_init_failure_test` **8/0** ·
CI 同款两条 cargo **全 0 failed**（mapper 115/0 · GBA 隔离 303/0/20 ignored）· 许可证头 EXIT=0 ·
`golden_mapper/*.bin` / `golden_savestate_hashes.json` / `tests.json` **零改动**。

**三条变异腿全部闭合**：
· **M3** `power()` 删掉 `InstallWrite(CART_BW, 0x6000, 0x7FFF)` ⇒ **250/2**，红点恰是 W1 的
  `$6000 window hash` 与 `savestate hash`，其余 15 例全绿（这正是 §8.8 说的「删了不会红」）；
· **M4** latch 桥接不再经共享标志上报 ⇒ **7/1**，红点恰是 mapper 2 的「注入失败必须让装载失败」；
· **M5** 去掉 loader 入口的清零 ⇒ **4/4**，红点恰是两个家族的「失败后的下一次装载必须成功」
  与「成功装载后标志为清」——即 R23 的毒化本体。

⚠️ **一处与本计划字面不同的实施（r6 更正）**：本节第 1 条写的是「**每个板级 init 开头清标志**」，
实际落地是**在两个 loader 的入口清**（`iNES_Init` / `InitializeBoard`）。理由：板级 init 清零
覆盖不了「下一次装载的是一块从不调 Rust init 的板」——那次装载仍会被上一轮的失败毒化，而 R23
的实测后果恰恰是「后续所有装载直接失败」。loader 入口是唯一能覆盖全部装载的位置；且**只做这一层**
（不做双层，避免 v2.0.4 V19 记下的「双层零化互相掩盖 ⇒ 单腿变异测不出」）。
副作用：`NROM_Init` 里原有的清零随之删除。板级 init 仍是**写**标志的一方，两个 loader 仍是**读**的一方。

1. init 失败接线（§2.5）+ **可红锁** + 双向变异验证。**范围是全局**：latch 与 mapper 0 两套
   Rust 路径都要满足"失败即装载失败"，且**每个板级 init 开头清标志**（修 R23 的连锁毒化）。
2. `$6000` 写窗口 op 断言：**新增**一个写 `$6000` 的用例（**只增不改**：既有 15 用例不动，
   新用例单列 ⇒ 指纹文件增用例、既有字段差异数必须为 0）。
3. R23 修复后**回归验证**：一次失败装载后，下一次装载必须成功（锁）。

**出口**：失败路径的锁可红；`$6000` op 误删可红；两份指纹仍全绿。

### P3-0 · 前置（**P3 暂停，直到两项都完成**）

| 前置 | 内容 | 为什么是硬前置 |
|---|---|---|
| **A** ✅ **已落地（r7）** | **扩 `setchr8r` op kind**（`plan.rs` 常量 `SetChr8r = 14` + 生成头常量块 + 执行器 + 守卫断言 + `MAX_PLAN_OPS` 余量复核）· **单独提交、单独评审**（跨家族契约） | mapper 29 不迁 ⇒ 达不到"整族清零"（r4 推翻 r2 的 Q2） |
| **B** ✅ **已落地（r8）** | **UNIF 装载器专项**（R21 标准 `PRG0`/`CHR0` chunk 被丢弃 · R22 UNIF 建 mapper-0 cart 并把 `Power` 换成 forwarder · ~~R23 失败标志毒化~~ **已由 P2 修掉**）+ **补 `.unf` 夹具**（仓内此前零个） | C 类两板（`A65AS` / `11160`）今天不工作、无 legacy 行为可对齐、无锚 ⇒ 不修 UNIF 就迁 = 迁一段永不执行的代码 |

**前置 B 收口（r8）** —— 按本计划 §七 **R10** 的要求**另立计划**并已收口归档：
`docs/history/plans/FCEUX11-UNIF装载器专项-构建计划-2026-12-12.md`（r1 取证 → r2 五项裁决 → r3 实施与收口），
三个提交 `26cf53c`（P1+P2）· `88d588a`（P3）· 本轮收口；**D5 = 先只入库、暂不发** ⇒
行为变更**尚未随任何版本发布**，见 `CHANGELOG.md` `[Unreleased]`。
- **R21**：chunk 下标改按 legacy 口径（`ID[3]-'0'`、域 0..15、越界硬失败）；C++ 魔数预检还原 legacy 的
  `Error reading UNIF ROM image.` + `LOADER_HANDLED_ERROR`
- **R22**：按**真实板**建 cart —— 经两边逐字相同的 **Init 函数指针**在注册表里解析
  （新增 `find_mapper_by_init`，**零手写映射表、不会漂移**）；注册表没有的板**不建 cart**、保留板级指针
- **N1**（`sboardname` 悬空 UB）· **N2**（CHR-RAM 不再无条件落在 chip 0 覆盖 `CHR0`）—— 两条必修项同批落地
- **新门禁**：仓内第一个 `.unf` 夹具 + `unif_load_test`（ctest 60 → **61**，14 条）+ 解析器 8 条单测
  （formats 160 → **168**）；变异腿 U1/U2/U3 闭合，**U4（N1）不红 ⇒ 如实登记 N1 无确定性锚**
- **N3–N10 登记不改**（含「iNES 全局量在 UNIF 路径缺失」这一条，它波及 8+ 个板文件，另立小项）

**前置 A 收口（r7，提交 `4c71ee2`，本地提交、未 push）**：

- `OpKind::SetChr8r = 14`（`setchr8r(aux /*chip*/, b /*bank*/)`，无地址参数）· 生成头常量 +1 ·
  执行器 case + `static_assert` · 编号锁扩到 14 · 新增「1..=14 连续无洞无重号」与
  「`MAX_PLAN_OPS` 余量复核」两条 Rust 锁
- ⚠️ **这个 kind 目前没有任何板在用**（mapper 29 要等 P3）⇒ 新增 ctest 项
  `mapper_op_setchr8r_test`（59 → **60**）直接驱动共享执行器：手工注册两个 CHR chip，
  用 hand-built plan 断言 bank 跟随 `b`（`$0000-$1FFF` 八个槽全部跟随）· chip 跟随 `aux` ·
  op 被施加而非拒绝 · 未知 kind 仍然硬错误并置共享失败标志
- **门禁（终态实测）**：构建 exit 0 · `ctest -LE perf` **60/60** · 指纹 64/0 与 252/0 ·
  phase 8/0 · `mapper_load_test` 10/10 · 新锁 8/0 · CI 同款两条 cargo 全 0 failed（mapper 117/0）·
  许可证头 EXIT=0 · 金标与 `src/boards/` 零改动
- **变异腿 M6**：执行器删掉 `SetChr8r` 的 case ⇒ **2/6**（所有「op 被施加」类断言全红，
  未知 kind 的两条仍绿）⇒ 还原后 8/0
- **登记**：mapper 29 的真实指纹要到 P3 才会有；本前置只保证这个 kind 的**契约与执行器**是对的

⚠️ 前置 B 属**行为变更**（改每个 UNIF ROM 的装载结果）⇒ 须另立计划文档 + 发版评审；本计划只登记依赖。

### P3 · datalatch 族**整族清零**（Q1 + 原则：26/26，不留 legacy 岛）

1. **26 处调用全部迁移**（含 mapper 29 与 C 类两板），且**全部注册为单一拓扑**
   （`MapperEntry` + Rust Cart）⇒ A1 的 75 号名单同步移出这 13 个号。
2. 每板指纹用例：至少覆盖 **power 后映射 / 一次 latch 写后映射 / 写窗口 / 镜像 / 状态体 / 存档**；
   维度按 §1.2 与 §十 A.1 的分布裁剪（9 种写窗口、5 板 `init=~0`、3 板 `wram=1`、`M78Sync` 的 `submapper`）。
3. 变异腿：按**能力**而非按板设腿（写窗口 / init / wram / handler 安装 / 状态体 / 存档标签），
   每条必须能变红且还原后全绿。
4. **删除整套 legacy 机制**：`Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore`
   与 8 个共享静态量（`latche` / `latcheinit` / `bus_conflict` / `addrreg0` / `addrreg1` / `WSync` /
   `WRAM` / `WRAM_owner` / `WRAMSIZE` / `submapper`）**全部删除**。
5. **显式记录两处语义变化**（§2.8 第 4 条）：Close 改为"下次 init 释放 WRAM"（非字节可见）；
   A1 名单与 `mapper_load_test` 的 S1/S2 同步更新。

**必须为空的检查**：`grep -c "Latch_Init(" src/boards/datalatch.cpp` == **0**；
`grep -rn "latche\b\|WSync\|WRAM_owner" src/boards/datalatch.cpp` **为空**；
`src/boards/addrlatch.cpp` **零改动**（它有自己独立的一套）；其余文件**零回归**。

**行为出口**：`mapper_byte_diff` **175 案全绿**（金标零改动）· `mapper_load_test` **全绿**（A1 名单已同步）·
两份既有指纹 + 新指纹全绿 · `ctest -LE perf` 不回归。

**收口（2026-12-13，r9–r13）—— 七个提交，全部本地提交、未 push**：

| 提交 | 内容 |
|---|---|
| `7e0b385` | ① 26 板收敛为**一张 profile 表**（`boards/latch/profiles.rs`；四个 per-board 模块删除，sync 函数按板保留） |
| `a439f7b` | ② A 类 11 板迁移（已注册、有金标）——寄存器 + 工作窗口 + `submapper` 全部走 profile |
| `3ea95ba` | ③ B 类 13 板注册 + **A1 名单 75 → 62**（单一拓扑；`mapper_load_test` 的 S1/S2 同步） |
| `2dc6b19` | ④ C 类 2 板（UNIF-only）入 Rust + **UNIF-only 注册通道**（`UnifMapperEntryRegister`：不进按号寻址的注册表，故 `find_mapper(300/301)` 仍返回 null） |
| `e5e6c59` | ⑤ 删除整套 legacy 机制（`Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` + 十个文件级静态量）+ **G6 / G10 两条 Rust 守卫** |
| `cba93e3` | ⑥ **26 板映射 op 级锁**（见 r11） |
| `d784291` | ⑦ **指纹 PRG 维度修复 + 重捕获**（见 r12） |

**终态门禁（2026-12-13，全量重建后实测）**：`ctest -LE perf` **61/61** · latch 指纹 **40 用例 / 615 断言 0 失败** ·
mapper0 指纹 64/0 · `mapper_load_test` 10/10 · `unif_load_test` 26/0 · `mapper_byte_diff` **175 案 169 pass / 6 skip / 0 fail** ·
mapper crate **104/0** · 许可证头 EXIT=0 · `tests/fixtures/golden_mapper/*.bin` 与 `golden_savestate_hashes.json` 零改动 ·
`src/boards/addrlatch.cpp` 零改动。

**两处语义变化（§2.8 第 4 条，已按 R8 显式记录）**：

1. **Close 不再释放 WRAM** —— legacy `LatchClose` 在关闭卡带时释放 WRAM；迁移后 `info->Close` 由
   `LatchRustClose` 承担，它**不**释放，WRAM 改为「下一次 `LatchRustInit` 先 `LatchRustReleaseContext`
   再新建」时释放。**非字节可见**（与已迁四板一致）；差别只是进程内驻留时机。
   ⚠️ `mapper_latch_rust.cpp` 里那句 "LatchClose never runs either" 指的是**UNIF 路径下的 Close 相位**，
   不要读成"Close 从不被调用"。
2. **A1 名单 75 → 62** —— 13 个号移出 `kUnregisteredBoardPowerMappers`；`mapper_load_test` 的 A1-S1
   （分类完备）与 A1-S2（条件断言 `Power` 是 forwarder）**随代码同提交**同步。

### P4 · 判据与收口

1. 产出**"下一家族是否值得迁"的判据表**：addrlatch 的三个前提（16 位 latch / 读处理器 op / Reset 相位）、
   MMC3/MMC5 的前提（定时与事件通道）——**只写判据，不动手**。
2. 计划移入 `docs/history/plans/`（内容冻结）· `CHANGELOG.md` 记一段 · `AGENTS.md` 治理表加一行。
3. **版本号不动**；push / tag / 发版须业主另行明示。

**收口（r14，2026-12-13）**：判据表见 **§十一**；计划移入 `docs/history/plans/`（内容冻结）；
`CHANGELOG.md` `[Unreleased]` 增 P3 段并修掉过期的「C 类两板仍未迁移」；`AGENTS.md` 治理表加一行、
门禁基线同步（mapper crate 117 → **104**，见 §十一 末条）。

---

## 五、门禁与验收总表

| 门禁 | 命令 | 通过标准 |
|---|---|---|
| NES 侧 | `ctest --test-dir build -LE perf --output-on-failure` | 全绿，**项数不减少** |
| Rust 侧 | CI 同款两条 `cargo test`（10 crate `--all-targets` + GBA 隔离） | **0 failed**（ignored 有既有基线，判据是"failed 不增"） |
| 两份冻结指纹 | `mapper0_golden_test` · `mapper_latch_golden_test` | 收敛前后**逐字不变**（P1/P2）；P3 只允许**新增**用例 |
| 状态体金标 | `mapper_byte_diff`（175 案） | 全绿，**金标零改动** |
| **A1 注册/板级 Power 门禁**（r4 新增） | `mapper_load_test`（A1-S1 分类完备 + A1-S2 75 号 sweep） | 全绿；**P3 迁移后 13 个号从 75 号名单移出**，S1/S2 语义同步更新且**单独说明**（R9） |
| 生成头 | 直接查 `src/rust/fceux11_rust.h` | op / handler 常量可见（不许只看构建日志） |
| 变异腿 | 每条独立跑 | 能变红（退出码非 0）+ 还原后全绿 + 无 `MUTATION-` 残留 |
| 许可证头 | `python scripts/license_headers/check.py` | EXIT=0（新增源文件必须带头或登记白名单） |

---

## 六、反向守卫（与代码同提交）

| 编号 | 守卫 | 形式 |
|---|---|---|
| **G1** | 执行器唯一 | `grep -rln "apply_plan" src/*.cpp` 只命中 `src/mapper_rust_exec.cpp` |
| **G2** | C ABI 调用点唯一 | `grep -rln "fceux11_mapper_" src/` 的 **.cpp** 只命中执行器与两个 trampoline 文件 |
| **G3** | op kind 编号冻结 **1..14**（**r7 前置 A 已落地**：`SetChr8r = 14`） | Rust 单测 `op_kinds_are_stable_numbers` + `the_op_kinds_are_contiguous_from_one`（1..=14 连续、无洞、无重号）+ 生成头常量块与 C++ 侧 14 条 `static_assert`；**编号只增不改** |
| **G4** | 常量进生成头 | 锁测试断言生成头含 op/handler 常量块（不许靠 C++ 字面量） |
| **G5** | 金标零改动 | `git diff --exit-code tests/fixtures/golden_mapper/ tests/fixtures/golden_savestate_hashes.json tests/tests.json` |
| **G6** | **legacy latch 机制清零**（r4 收紧） | P3 后 `grep -c "Latch_Init(" src/boards/datalatch.cpp` == **0**；`latche` / `WSync` / `WRAM_owner` 等 8 个共享静态量在 `datalatch.cpp` 内**零命中** |
| **G7** | addrlatch 不受影响 | `git diff --stat -- src/boards/addrlatch.cpp` 为空 |
| **G8** | 失败语义 | 锁：一次失败装载后，下一次装载必须成功；失败时 loader 必须判失败 |
| **G9** | **单一拓扑**（r4 新增） | 迁到 Rust 的板**必须**在 `MapperEntry` 注册表里；`kUnregisteredBoardPowerMappers`（75 号名单）**不得**再含本族已迁号；`mapper_load_test` 的 A1-S1/S2 同步更新后全绿 |
| **G10** | **不留 legacy 岛**（r4 新增） | 任一已迁板在 `src/` 下**不得**再有对应的 C++ sync / Cart 子类 / 板级 Power 实现 |
| **G11** | **映射决策有独立锚**（r11 新增） | Rust 锁 `the_p3_boards_map_exactly_as_the_legacy_sync_bodies_do`：26 板 × (power, 一次 0xA5 写) 的期望 op，**手抄自** legacy `*Sync`；外加 `the_conditional_sync_branches_follow_legacy` 覆盖 78 `submapper` / 97 镜像开关 / 241 `latche|8` / 300 bit 6 四条真分支。**这条是"迁对了"的证据，指纹只是"没变"的证据** |

---

## 七、风险与 kill criterion

| 编号 | 风险 | 缓解 | 触发即停的判据 |
|---|---|---|---|
| **R1** | 框架收敛引入回归（两套执行器合成一套） | P1 出口要求两份指纹**逐字不变** | 出现任何无法用"机械且可证明等价"解释的漂移 ⇒ **停**，回到 P0 |
| **R2** | 26 板里藏着 `Latch_Init` 之外的行为（自定义 Power/Close、读静态量） | P0 逐板清点（§十 A.1 已列全 26 行的参数与静态量读取）；P3 逐板指纹 | 某板的 parity 无法在不改 legacy 语义的前提下复现 ⇒ **停**，回到 P0 重新评估该板（**不允许"保留 legacy"作为出口** —— 违反原则） |
| **R3** | 状态体形状不一致（长度 / 字段序） | 复用既有 `golden_mapper` 金标（A 类 11 板全有）+ 逐板断言长度；B 类 13 板按 Q5 统一 17 字节体 | 金标对不上且判不出等价解释 ⇒ 停 |
| **R4** | 误删仍有使用者的 legacy 部件 | **P3 是 26/26 全迁后才删**（G6/G10）；`addrlatch.cpp` 有自己独立的一套（G7） | 任一非本族板行为变化 ⇒ 停 |
| **R5** | UNIF 侧仍然无锚 ⇒ "parity" 的适用范围被误读 | 每份文档与注释都写明**只覆盖 iNES 装载路径**；C 类两板依赖**前置 B** | 有人据本门禁声称 UNIF 已验证 ⇒ 纠正并登记 |
| **R5 补记（r8）** | **前置 B 已落地**：`unif_load_test`（14 条）+ 解析器 8 条单测是 UNIF 的**装载路径**锚 | ⚠️ 但它们**不是 mapper parity 锚** —— datalatch 族的指纹仍然 100% 是 iNES 用例，"parity 只覆盖 iNES"这句话**依然成立** | 有人据 `unif_load_test` 声称 UNIF 侧的 mapper 行为已与 legacy 对齐 ⇒ 纠正并登记 |
| **R6** | op 表被偷偷扩容 | G3 守卫；**扩容只允许前置 A 这一次**（`setchr8r`），且单独提交评审 | 需要第 15 个 kind 才能继续 ⇒ **停并单独裁决** |
| **R7** | 成本失控（框架没省下钱） | P1 记录夹具/执行器/ABI 的行数变化；P3 记录单板边际成本 | 若 P3 的单板边际成本**不低于** latch 四板的均值（每板指纹用例 + 腿），且框架复用收益不可测 ⇒ **停**，把结论写成"仅高耦合家族值得迁"，不再扩面 |
| **R8**（r4） | **注册带来的语义变化被忽略** | §2.8 第 4 条已列两处（Close 改为下次 init 释放 WRAM · A1 名单同步）；P3 须在 CHANGELOG 写明 | 有人把"注册"当成纯重构 ⇒ 停，补文档与门禁 |
| **R9**（r4） | **A1 门禁语义变更未评审** | `mapper_load_test` 的 S1（分类完备）与 S2（sweep 条件断言）需同步；属**门禁语义变更**，与代码同提交并单独说明 | 门禁被"顺手改绿"而无人复核 ⇒ 停 |
| **R10**（r4） | **前置 B（UNIF）范围膨胀** | 前置 B 另立计划文档 + 发版评审；本计划只登记依赖，不承接实现 | UNIF 专项被塞进本计划 ⇒ 停，拆出去 |

**总 kill criterion**：若 P1 的收敛无法做到"两份指纹逐字不变"，**停止本计划**，
把差异登记为独立缺陷，回到 P0 重新评估范围。

---

## 八、登记项（本计划不做，但不许忘）

1. **mapper 29（`setchr8r`）**：**r4 推翻 r2 —— 不再保留 legacy**；改由**前置 A** 扩 op kind 后随 P3 一并迁。
2. **addrlatch 家族**：需 16 位 latch + 自定义读处理器 op + Reset 相位 ⇒ 前提未具备，不排期。
3. **MMC3 / MMC5**：需定时/事件通道（Rust 不能读总线、不能调度 IRQ）⇒ **在迁之前必须先定模型**，
   否则会按现有 `Plan` 硬塞再返工。
4. ~~**UNIF 装载器三条缺陷**（R21–R23）与 **UNIF 无 parity 锚**~~ ⇒ **r8 已关闭**：前置 B 另立专项计划
   `docs/history/plans/FCEUX11-UNIF装载器专项-构建计划-2026-12-12.md`（已归档），R21/R22/N1/N2 已修，
   仓内已有 `.unf` 夹具与 `unif_load_test`。⚠️ **发版口径 D5 = 先只入库、暂不发** ⇒ 该行为变更尚未随任何
   版本发布，见 `CHANGELOG.md` `[Unreleased]`。
5. **C 类两板（UNIF-only `A65AS` / `11160`）**：**暂不迁**（Q4）；它们今天不工作（R22），
   迁完仍是"不工作"，且 UNIF 修好时行为会变 ⇒ 必须等前置 B 完成后**重新捕获**再迁。
   ⚠️ **r8 补记：前置 B 已完成 ⇒ "重新捕获"的前置条件已具备**（它们的 legacy C++ 实现仍在
   `datalatch.cpp:544-560`，尚未迁移）⇒ **P3 可直接按本条执行**。
5. **datalatch 计划已登记项**：R20（legacy 死代码复刻）· D1–D4（规范偏差不改）**继续有效**；
   ~~§8.8（`$6000` 写窗口）~~ · ~~§8.9（init 失败）~~ ⇒ **r6 已由 P2 关闭**。

---

## 九、变更记录

| r | 日期 | 内容 |
|---|---|---|
| **r1** | 2026-12-12 | 立项。业主认可"框架未收敛前不继续扩面"的判断，要求**划定收益最高的移植尺度 + 框架化 + 铺路**。实测事实底座（§一）：两套执行器 / 两套 ABI（7 + 9 符号）/ 常量到不了生成头 / 夹具 13 KB vs 45 KB / 失败标志只写不读且只由 `NROM_Init` 清零 / `$6000` 写窗口零覆盖 / datalatch 剩余 26 处调用（24 个 sync、9 种写窗口、5 板 `init=~0`、3 板 `wram=1`、busc 全 0、仅 `M78Sync` 读 `submapper`、**唯一超 op 表的是 `M29Sync` 的 `setchr8r`**）/ addrlatch 24 处调用且多出 uint16 latch + `defread` + `dipswitch` + Reset。裁决建议：试点规模 = datalatch 族收口（迁完即可删除整套共享机制）、mapper 29 保留 legacy、失败语义全局统一。**未写任何实现代码。** |
| **r2** | 2026-12-12 | **业主裁决 §2.7 三项，全部按建议执行**：**Q1 = datalatch 剩余 26 处一次迁完** · **Q2 = mapper 29 保留 legacy（不扩 op 表）** · **Q3 = 失败语义全局统一（含修 R23）**。⚠️ **Q2 连带修订了本计划的出口判据**（这是 r1 写错的地方）：既然 mapper 29 保留 legacy，**"删除整套共享机制"在本计划内不再成立** ⇒ §〇 G3 / 成功标准、§四 P3 的删除步骤与"必须为空的检查"、§六 G6、§七 R4、§八 登记项**全部改为"legacy 用户数从 26 收敛到 1（`Latch_Init(` 27 → 2），整套机制本阶段不删、留待 mapper 29 迁完"**。§四 P2 标题同步为"全局统一，含修 R23"。**仍无实现代码。** |
| **r3** | 2026-12-12 | **P0 完成**（清点与基线，不写业务）。产出 **§十 附录 A**：26 处调用**分三类形态**（A 类 11 板已注册有 Cart 有金标 · B 类 13 板在 v2.0.5 A1 名单内**按设计未注册**、无 Cart、状态体为空、无金标 · C 类 2 板 UNIF-only 且落在 R22 断裂路径）；op 缺口仍只有 `setchr8r`（mapper 29）；框架重复面与门禁基线留证。⚠️ **P0 推翻了 r1/r2 的一个隐含假设**：26 处**不是同一种迁移形态**，B/C 两类需要不同处理 ⇒ 新增两项待裁决 **Q4**（C 类是否剔除）与 **Q5**（B 类状态体口径）。**未改任何源码 / 金标**；分析脚本在 `Research_only/`（gitignored）。 |
| **r4** | 2026-12-12 | **业主原则：Rust 迁移尽量不保留 legacy 代码** ⇒ **P3 出口由"迁 N 板"改为"整族清零"**（26/26 迁完 + `Latch_Init` 与 8 个共享静态量删除 + 26 板**全部注册为单一拓扑**），**P3 暂停**至两个前置完成（**前置 A** 扩 `setchr8r` op kind ⇒ **推翻 r2 的 Q2**；**前置 B** UNIF 装载器专项 ⇒ C 类两板可迁）。**Q4 = C 类暂不迁**；**Q5 = B 类注册 + 统一 17 字节体**（状态体不进存档 ⇒ 零用户可见影响）。新增 **§2.8 框架设计工程合理性核查**（6 条实测：递归守卫已存在 / 统一 ABI 可行 / op 容量充裕 / 注册的两处语义变化 / 状态体安全 / **不需要双拓扑过渡设计**）；P1 增"单一拓扑"要求；§三 增拓扑不变式；§五 增 A1 门禁行；§六 G6 收紧为清零 + 新增 G9/G10；§七 新增 R8/R9/R10；§八 登记项更新；**P0 收口（附录 A.7）**。**仍无实现代码。** |
| **r5** | 2026-12-12 | **P1 完成（框架收敛，不迁新板）**，五个提交本地提交、**未 push**：① `2075a8e` 单一计划执行器（两套 `apply_op`/`apply_plan` 合一，Env 参数化；**失败标志故意保持每族各自存储** ⇒ 不提前引入 P2 的语义变更与 R23 毒化）· ② `a9fe6f1` 统一 C ABI（`fceux11_mapper_*` 8 符号，板在 create 时按 `spec.board` 解析一次）+ crate 按 §三 重组（`core/` + `boards/` + 删 `ffi_latch.rs`，`Mapper0Error`/`LatchError` 改别名 ⇒ 既有单测断言一字未改；NROM 的 `begin`/`resync` = **空 plan**，C++ 不调用）· ③ `2761202` 常量进生成头（build.rs 手工常量块 17 条 + 执行器 16 条 `static_assert` + Rust 头锁 ⇒ datalatch 计划 R18 根因消除）· ④ `df95b0a` board profile 扩展（`write_window()` / `latch_init()` + 测试板证明核心真读 profile）· ⑤ `7ad9697` `golden_common.h` 抽公共夹具 + G1/G2 源码扫描守卫。**终态门禁**：构建 exit 0 · `ctest -LE perf` 58/58 · 两份指纹 64/0 与 236/0（逐字不变）· phase 8/0 · `mapper_load_test` 10/10 · CI 同款两条 cargo 全 0 failed（mapper 115/0）· 许可证头 EXIT=0 · `tests/fixtures/` 与 `src/boards/` 零改动；**5 条变异腿全闭合**（G4 头锁 / 写窗口硬编码 / 初值硬编码 / G1+G2 双腿）。**三处口径更正与登记**：G1 字面写法应读作「只有一个文件**定义**执行器」（桥接是调用方）；新登记「改 build.rs 后首次构建撞生成头竞态 ⇒ 重跑即绿，根治属构建系统改动、不在 P1」；两条既有夹具诊断缺陷只登记不修。**版本号未动；P2 / P3-0 / P3 / P4 均未开始。** |
| **r6** | 2026-12-12 | **P2 完成（失败语义与覆盖洞）**，两个提交本地提交、**未 push**：① `d72786f` —— 失败标志由「mapper 0 私有 + latch 私有且无人读」收敛为 `mapper_rust_exec` 里的**唯一**标志（`init_failed` / `clear_init_failed` / `set_init_failed`，`mapper0_rust.h` 的两个访问器改为转发 ⇒ loader 与 phase lock 的调用点一字未改）；**R23 修复**把清零放在两个 loader 的**入口**（`iNES_Init` / `InitializeBoard`）而不是每个板级 init 开头（**与本计划字面不同，理由见 §四 P2 的收口块**）；失败路径做成**可触发**（`FCEUX11_TEST_MAPPER_INIT_FAIL` 探针，每板每进程只触发一次）；新增 ctest 项 `mapper_init_failure_test`（58 → **59**）· ② `ff5fb3c` —— datalatch 指纹新增第 16 个用例 **W1**（CNROM + 写 `$6000` 的程序变体），指纹文件 **+24/−0 行纯追加**，15 个既有用例逐字段比对 **0 处差异**，断言数 236 → **252**。**终态门禁**：构建 exit 0 · `ctest -LE perf` **59/59** · mapper0 指纹 64/0 · latch 指纹 252/0 · phase 8/0 · `mapper_load_test` 10/10 · `mapper_init_failure_test` 8/0 · CI 同款两条 cargo 全 0 failed（mapper 115/0 · GBA 隔离 303/0/20 ignored）· 许可证头 EXIT=0 · 金标零改动。**三条变异腿全闭合**（M3 删 CartBW op ⇒ 250/2 且红点恰是 W1 · M4 latch 不再上报 ⇒ 7/1 · M5 去掉 loader 清零 ⇒ 4/4）。⇒ datalatch 计划的 §8.8（`$6000` 写窗口零覆盖）与 §8.9（init 失败不让装载失败）**两条登记项就此关闭**。**版本号未动；P3-0 / P3 / P4 未开始。** |
| **r7** | 2026-12-12 | **P3-0 前置 A 落地（扩 `setchr8r` op kind）**，一个提交本地提交、**未 push**（`4c71ee2`，按计划要求**单独提交、单独评审**）：`OpKind::SetChr8r = 14`（`setchr8r(aux /*chip*/, b /*bank*/)`，无地址参数 —— 剩余 26 板里唯一超出原 13 kind 的引擎调用，即 mapper 29 的 `M29Sync`；「不留 legacy 岛」不允许把那块板留在 C++ 侧）· 生成头常量 +1 · 执行器 case + `static_assert` · 编号锁扩到 14 · 新增两条 Rust 锁（**1..=14 连续无洞无重号** · **`MAX_PLAN_OPS` 余量复核**：op 表变长不会让 plan 变长，8+1 op 仍装得下）。⚠️ **这个 kind 目前没有任何板在用**（mapper 29 要等 P3）⇒ 新增 ctest 项 `mapper_op_setchr8r_test`（59 → **60**）**直接驱动共享执行器**（手工注册两个 CHR chip + hand-built plan）：bank 跟随 `b`（`$0000-$1FFF` 八个槽全部跟随）· chip 跟随 `aux` · op 被施加而非拒绝 · 未知 kind 仍然硬错误并置共享失败标志（否则「被施加」可能只是「被忽略」）。**终态门禁**：构建 exit 0 · `ctest -LE perf` **60/60** · 指纹 64/0 与 252/0 · phase 8/0 · `mapper_load_test` 10/10 · 新锁 8/0 · CI 同款两条 cargo 全 0 failed（mapper 117/0 · GBA 隔离 303/0/20 ignored）· 许可证头 EXIT=0 · 金标与 `src/boards/` 零改动。**变异腿 M6**：执行器删掉该 case ⇒ **2/6**（所有「op 被施加」类断言全红，未知 kind 的两条仍绿）⇒ 还原后 8/0。**登记**：mapper 29 的真实指纹要到 P3 才会有，本前置只保证该 kind 的**契约与执行器**正确。**版本号未动；前置 B / P3 / P4 未开始（P3 仍被前置 B 卡住）。** |
| **r8** | 2026-12-12 | **P3-0 前置 B 落地（UNIF 装载器专项）**，按本计划 §七 R10 的要求**另立计划**并已收口归档 `docs/history/plans/FCEUX11-UNIF装载器专项-构建计划-2026-12-12.md`（r1 取证 → r2 五项裁决 → r3 实施与收口），三个提交：P1+P2 `26cf53c`（解析器 8 条单测 + R21 修复legacy 口径 + C++ 魔数预检 + 仓内首个 `.unf` 夹具与 `unif_load_test`；formats crate **163/4 → 168/0**）·P3 `88d588a`（R22 按**真实板**建 cart —— 经两边逐字相同的 **Init 函数指针**解析，新增 `find_mapper_by_init`，**零手写映射表、不会漂移**；无条目**不建 cart**、不回落 mapper 0 · N1 清 `sboardname` 悬空 · N2 CHR-RAM 不再覆盖 `CHR0`；`unif_load_test` 6 → **14**）· 本轮收口。**门禁**：构建 exit 0 · ctest **61/61** · 指纹 64/0 与 252/0 · phase 8/0 · mapper_load_test 10/10 · unif_load_test 14/0 · CI 同款两条 cargo 全 0 failed · 许可证头 EXIT=0 · **tests/fixtures/ 与板文件零改动**（只动 `boards/registry.{h,cpp}`）· src/ines*.cpp 零改动。**变异腿**：U1/U2/U3 闭合（U2 ⇒ **10/4** 且暴露「修复前是静默用陈旧 mapper-0 上下文上电，比报错更糟」）· **U4（N1 还原）⇒ 14/0 不红（读已释放内存是 UB）⇒ 如实登记 N1 无确定性锚**。**N3–N10 登记不改**（含「iNES 全局量在 UNIF 路径缺失」，波及 8+ 板文件，另立小项）。**业主裁决 D5 = 先只入库、暂不发** ⇒ 该行为变更**尚未随任何版本发布**，见 CHANGELOG `[Unreleased]`。**⇒ 两个前置都已完成，P3 的阻塞条件解除。版本号未动；未 push、未 tag、未发版。** |
| **r9** | 2026-12-13 | **P3 ①–④ 落地**（四个提交，本地、未 push）：① `7e0b385` 26 板收敛为**一张 profile 表**（`boards/latch/profiles.rs`，1010 行；四个 per-board 模块删除，sync 函数按板保留，窗口/初值/wram/状态体形状/总线冲突全部变成行数据）· ② `a439f7b` A 类 11 板迁移（已注册、有金标；38/93 的 16 字节 `StrategyA` 体逐字复刻）· ③ `3ea95ba` B 类 13 板注册 + **A1 名单 75 → 62**（单一拓扑；13 个号移出 `kUnregisteredBoardPowerMappers`）· ④ `2dc6b19` C 类 2 板入 Rust + **UNIF-only 注册通道**（新增 `UnifMapperEntryRegister`：独立列表，不进按号寻址的注册表 ⇒ `find_mapper(300/301)` 仍返回 null；`find_mapper_by_init` 扫两个列表）。⚠️ 本阶段**当时没有任何门禁读数与变异腿入档**（P3 的 ③⑤ 两项在文档层面为空），r10–r13 补齐。 |
| **r10** | 2026-12-13 | **P3 ⑤ 落地**（`e5e6c59`）：删除 `Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` 与十个文件级静态量（`latche` / `latcheinit` / `bus_conflict` / `addrreg0` / `addrreg1` / `WSync` / `WRAM` / `WRAM_owner` / `WRAMSIZE` / `submapper`）—— `datalatch.cpp` 从 806 行降到 505 行，26 板全是 `LatchRustInit` 蹦床。配两条 Rust 守卫：**G6**（`datalatch.cpp` 不再出现 `Latch_Init(` 与那批静态量，`latche`/`submapper`/`bus_conflict` 按词边界判）· **G10**（`src/` 下不再有任何已迁板的 `static void *Sync(` 定义或 Cart 子类定义，注释里的历史提及不算——判"定义"不判"提到"）。⚠️ G6 的字面量清单只覆盖静态量与 `Latch_Init`，**不覆盖** `LatchPower/LatchWrite/LatchClose/StateRestore`；后者由 G10 的 sync/Cart 清单与人工 grep 覆盖（当前实测四者在 `datalatch.cpp` 零命中）。 |
| **r11** | 2026-12-13 | **发现并实证指纹的 PRG 盲区，落 op 级锁**（`cba93e3`）。**盲区**：24 个 P3 用例走 `dup_program`，把同一段程序 + 同一套向量复制进**每一个** 16 KiB PRG bank，余下统一填 `0xEA` ⇒ 四个 bank **逐字节相同** ⇒ PRG 映射不可观测。**实证两条腿**：把 86 号 `latch_init` 0xFF → 0x00（power 期 PRG 从 bank1 变 bank0）⇒ **615/0 仍然全绿**（没红）；把 86 号写窗口改成 0x8000-0xFFFF ⇒ **612/3 变红**（红的是 latch 字节/状态体，不是映射）。**修法（改道，业主 2026-12-13 裁决）**：不重建 legacy（回退 16 文件 + 全量重编，代价与风险不成比例），改为**把参照降到映射决策层**——`the_p3_boards_map_exactly_as_the_legacy_sync_bodies_do`：26 板 × (power, 一次写 0xA5) 的期望 op **手抄自** `0908283:src/boards/datalatch.cpp` 的 `*Sync`，另加四条真分支锁。**写这张表当场抓出我三处手算错误**（78 的 `MI_0+1`、241 的 `0xA5&0x80 ⇒ |8`、300 的 bit6 判向），每次都是实现正确、legacy 源码印证 ⇒ 该锁可读、可评审、与实现无关。mapper crate 104/0。 |
| **r12** | 2026-12-13 | **修 PRG 可观测性并重捕获**（`d784291`）。夹具 `dup_program` 的填充由常量 `0xEA` 改为 `kBankFill[b & 7]`——程序以 `BEQ *-0` 在自己的 20 字节内自旋，填充区永不执行，故可安全承载 bank 身份。**重捕获口径（关键）**：24 个 P3 用例的期望值**改为 Rust 自基线**（无 legacy 二进制可捕获），文件头**如实分写两段溯源源**：`U1..W1` 仍是 2026-12-08 的 **legacy 锚**，`M11..B241` 是 **2026-12-13 Rust 自基线（回归护栏）**，"迁对了"由 r11 的 op 级锁承担。**重捕获读数**：只有 `prg_power` / `prg_window` / `roundtrip` 三个字段变化、只发生在 24 个 P3 用例上（共 72 处）；`chr_*` / `win6000` / `mirror_*` / `state_body` / `frame_stream` / `last_frame` **零变化**；**16 个 pre-P3 用例逐字段零差异**（`prg_power == prg_window` 的巧合也一并消失：如 M86 由 `1B591FB9` 变为 power `B18E33F9` / window `B037946B`）。指纹 615/0 全绿。 |
| **r13** | 2026-12-13 | **六条能力变异腿全部闭合**（每条独立改 → 重建 → 跑 → 还原；驱动脚本在 `Research_only/p3_backup/mutation_legs.py`，gitignored）：**L1 写窗口**（86 → 0x8000-0xFFFF）⇒ **611/4 红** · **L2 初值**（86 0xFF → 0x00，即 r11 那条盲区）⇒ **614/1 红**（盲区已关）· **L3 wram 默认**（240 true → false）⇒ **612/3 红** · **L4 写处理器安装**（power 期装 CartBW 而非 latch 处理器）⇒ **454/161 红** · **L5 状态体形状**（38 的 16 字节 → 17 字节）⇒ **612/3 红** · **L6 存档标签**（`LATC` → `LATX`）⇒ **575/40 红**。**还原后 615/0 全绿**，`git status` 干净、无 `MUTATION-` 残留。⚠️ 同期实测 **L4 的 161 条失败**说明写处理器是整族最敏感的相位——它不是"一个 op"的问题，装错就等于整族都不工作。 |
| **r14** | 2026-12-13 | **P4 收口**：§十一 判据表入档（总口径「迁完能整块删掉一套 C++ 机制」+ 五条闸门，含本轮新增的**证据闸门**：每个新家族必须有与实现无关的独立锚，只有自捕获指纹 = 不合格）· 计划移入 `docs/history/plans/`（内容冻结）· `CHANGELOG.md` `[Unreleased]` 增 P3 段并修掉过期句「C 类两板仍未迁移」· `AGENTS.md` 治理表加一行、mapper crate 基线 **117 → 104**（P3 ① 删掉四个 per-board 模块连同其单测）· ctest 基线仍 **61 项**（本轮无新增 ctest 项）。**版本号未动；未 push、未 tag、未发版。** |

---

## 十、附录 A · P0 清点结果（2026-12-12 实测）

### A.0 一句话结论

26 处 `Latch_Init` 调用**不是同一种东西**，分三类；**P3 的迁移形态与成本因此与 r1/r2 的假设不同**，
需要业主裁决两项（Q4 / Q5，见 A.5）。其余 P0 结论与 §1.2 一致（op 缺口仅 `setchr8r`、9 种写窗口、
5 板 `init=~0`、3 板 `wram=1`、busc 全 0、仅 `M78Sync` 读 `submapper`）。

### A.1 三类形态

**A 类 · 11 处（已注册：有 Cart、有状态体、有金标、在 175 案里）** —— 与已迁四板同形

| mapper | 名称 | Init | sync | 写窗口 | init | wram | 引擎调用 | Cart | 状态体 | 金标 |
|---|---|---|---|---|---|---|---|---|---|---|
| 11 | Color Dreams | `Mapper11_Init` | `M11Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg32 | `ColorDreamsCart` | 17（自定义） | `colordreams` |
| 38 | Bit Corp (Crime Busters) | `Mapper38_Init` | `M38Sync` | `7000-7FFF` | 0 | 0 | setchr8, setprg32 | `Mapper38Cart` | **16（`MapperStrategyA` 默认）** | `mapper38` |
| 66 | MHROM (GNROM) | `MHROM_Init` | `MHROMSync` | `8000-FFFF` | 0 | 0 | setchr8, setprg32 | `GnromCart` | 17 | `gnrom` |
| 70 | BA KAMEN DISCRETE | `Mapper70_Init` | `M70Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 | `Mapper70Cart` | 17 | `mapper70` |
| 78 | Irem 74HC161/32 | `Mapper78_Init` | `M78Sync` | `8000-FFFF` | 0 | 0 | setchr8, setmirror, setprg16（**读 `submapper`**） | `Mapper78Cart` | 17 | `mapper78` |
| 86 | JALECO JF-13 | `Mapper86_Init` | `M86Sync` | `6000-6FFF` | **~0** | 0 | setchr8, setprg32 | `Mapper86Cart` | 17 | `mapper86` |
| 87 | 74*139/74 DISCRETE | `Mapper87_Init` | `M87Sync` | `6000-FFFF` | **~0** | 0 | setchr8, setprg32 | `Mapper87Cart` | 17 | `mapper87` |
| 89 | SUNSOFT-3 | `Mapper89_Init` | `M89Sync` | `8000-FFFF` | 0 | 0 | setchr8, setmirror, setprg16 | `Mapper89Cart` | 17 | `mapper89` |
| 93 | SUNSOFT-3R | `SUNSOFT_UNROM_Init` | `SSUNROMSync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 | `Mapper93Cart` | **16（默认）** | `mapper93` |
| 94 | HVC-UN1ROM | `Mapper94_Init` | `M94Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 | `Mapper94Cart` | 17 | `mapper94` |
| 97 | IREM TAM-S1 | `Mapper97_Init` | `M97Sync` | `8000-FFFF` | **~0** | 0 | setchr8, setmirror, setprg16 | `Mapper97Cart` | 17 | `mapper97` |

**B 类 · 13 处（v2.0.5 A1 名单内、按设计未注册：无 Cart、状态体为空、无金标、不在 175 案）**

| mapper | bmap 名 | Init | sync | 写窗口 | init | wram | 引擎调用 |
|---|---|---|---|---|---|---|---|
| 8 | （空） | `Mapper8_Init` | `M8Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 |
| 29 | RET-CUFROM | `Mapper29_Init` | `M29Sync` | `8000-FFFF` | 0 | **1** | **setchr8r**, setprg16, setprg8r |
| 101 | （空） | `Mapper101_Init` | `M101Sync` | `6000-7FFF` | **~0** | 0 | setchr8, setprg32 |
| 107 | MAGIC CORP A | `Mapper107_Init` | `M107Sync` | `8000-FFFF` | **~0** | 0 | setchr8, setprg32 |
| 113 | HACKER/SACHEN BOARD | `Mapper113_Init` | `M113Sync` | `4100-7FFF` | 0 | 0 | setchr8, setmirror, setprg32 |
| 140 | JALECO JF-11/14 | `Mapper140_Init` | `MHROMSync` | `6000-7FFF` | 0 | 0 | setchr8, setprg32 |
| 144 | AGCI 50282 | `Mapper144_Init` | `M11Sync` | `8001-FFFF` | 0 | 0 | setchr8, setprg32 |
| 152 | （空） | `Mapper152_Init` | `M152Sync` | `8000-FFFF` | 0 | 0 | setchr8, setmirror, setprg16 |
| 180 | （空） | `Mapper180_Init` | `M180Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 |
| 184 | （空） | `Mapper184_Init` | `M184Sync` | `6000-7FFF` | 0 | 0 | setchr4, setprg32 |
| 203 | （空） | `Mapper203_Init` | `M203Sync` | `8000-FFFF` | 0 | 0 | setchr8, setprg16 |
| 240 | （空） | `Mapper240_Init` | `M240Sync` | `4020-5FFF` | 0 | **1** | setchr8, setprg32, setprg8r |
| 241 | （空） | `Mapper241_Init` | `M241Sync` | `8000-FFFF` | 0 | **1** | setchr8, setprg32, setprg8r |

**C 类 · 2 处（UNIF-only）**

| UNIF 名 | Init | sync | 写窗口 | 引擎调用 |
|---|---|---|---|---|
| `A65AS` | `BMCA65AS_Init` | `BMCA65ASSync` | `8000-FFFF` | setchr8, setmirror, setprg16, setprg32 |
| `11160` | `BMC11160_Init` | `BMC11160Sync` | `8000-FFFF` | setchr8, setmirror, setprg32 |

**全部 26 处的 `busc` 均为 0**（无 bus conflict）。

**B 类"未注册"是设计而非缺陷**：v2.0.5 的 A1-a 把 `src/ines.cpp` 的 forwarder 安装改成**条件化**
（注册命中 ⇒ forwarder；未命中 ⇒ **保留板级 `info->Power`**），并用
`tests/f11qa/boards/mapper_load_test.cpp` 的 `kUnregisteredBoardPowerMappers`（75 号）**钉死**这批号的
未注册状态（A1-S1 分类完备 + A1-S2 实装载 sweep）。B 类 13 个号全部在该名单内。

**B 类的运行期形态**：`create_cart_for_mapper()` 未命中 ⇒ `g_cart` 停在 `CartPlaceholder`
（`on_power()` 空实现）⇒ 板级 Power 走 `info->Power` 直连；状态体走
`Cart::save_mapper_state()` 的**默认空体**（`src/cart_class.cpp:259`），即**这 13 板今天没有 mapper 状态体**，
存档里只有 `Latch_Init` 注册的 ex-state（`"LATC"` / `"WRAM"`）。

### A.2 op 需求表

| 引擎调用 | op kind | 本族使用情况 |
|---|---|---|
| `setprg8` | 1 `SetPrg8` | 未用 |
| `setprg8r` | 2 `SetPrg8r` | 29 / 240 / 241 |
| `setprg16` | 3 `SetPrg16` | 12 处 |
| `setprg32` | 4 `SetPrg32` | 13 处 |
| `setchr1` | 5 `SetChr1` | 未用 |
| `setchr4` | 6 `SetChr4` | 仅 184 |
| `setchr8` | 7 `SetChr8` | 25 处 |
| `setmirror` | 8 `SetMirror` | 7 处 |
| `setmirrorw` | 9 `SetMirrorW` | 未用 |
| `setntamem` | 10 `SetNtaMem` | 未用 |
| `SetReadHandler` | 11 | power 期 |
| `SetWriteHandler` | 12 | power 期（`aux=0` → `CartBW`；`aux=1` → latch 写处理器） |
| `FCEU_CheatAddRAM` | 13 | power 期（有 WRAM 时） |
| **`setchr8r`** | **无（P0 时的现状）** | **缺口：仅 mapper 29（B 类）** ⇒ **r4 推翻 r2：扩为 `SetChr8r = 14`（前置 A）**，不再保留 legacy |

⇒ **25/26 处不需要扩 op 表**（与 §1.2 一致）；**r4 起为达成"整族清零"，前置 A 扩第 14 个 kind**
（跨家族契约，单独提交 + 单独评审）。

### A.3 框架重复面基线（度量口径固定，供 P1 前后对比）

| 度量 | 口径 | 基线读数 |
|---|---|---|
| 执行器文件数 | 含 `apply_op` / `apply_plan` 的 `src/*.cpp` | **2**（`mapper0_rust.cpp` **270** 行 / `mapper_latch_rust.cpp` **377** 行） |
| C ABI 符号数 | `#[unsafe(no_mangle)]` 计数 | **16**（`ffi.rs` **7** + `ffi_latch.rs` **9**） |
| op kind 数 | `plan.rs` 的 `pub enum OpKind` 成员 | **13** |
| 生成头常量 | `src/rust/fceux11_rust.h` 中 op/handler 的**常量定义**（注释不计） | **0**（只有文档注释提到 `HANDLER_CART_BR`）⇒ R18 属实 |
| 指纹夹具行数 | `tests/f11qa/boards/mapper*_test.cpp` | mapper0 **368** · latch **996** · mapper210 **485** |
| 指纹规模 | 断言 / 用例 | mapper0 **64 断言** · latch **15 用例 / 236 断言** |

### A.4 门禁基线读数（2026-12-12，本机实测）

| 门禁 | 读数 |
|---|---|
| `ctest --test-dir build -LE perf` | **58/58**（`ctest -N` Total 59，其中 1 项 perf 标签被排除） |
| `mapper0_golden_test` | **64 / 0** |
| `mapper_latch_golden_test` | **236 / 0** |
| `mapper_load_test` | **10 / 10**（含 A1-S1 分类完备 + A1-S2 75 号 sweep） |
| CI 同款 cargo STEP1（10 crate `--all-targets`） | 全 **0 failed**（mapper **109/0** · f11qa 184/0 · formats 160/0 · gba-core **249/0/2 ignored** · debug 94/0 · media 52/0 · lua 54/0 · utils 51/0 · core 33/0 · rom-tests 2/0） |
| CI 同款 cargo STEP2（GBA 隔离） | **303 / 0 / 20 ignored** |

### A.5 对 P3 的影响（**本节是 P0 最重要的产出**）

1. **A 类 11 板**：与已迁四板**同形**（注册表 factory + 状态体 + 金标 + 175 案）⇒ 迁移成本最低，
   指纹可直接复用现有范式。⚠️ 其中 **38 / 93 的状态体是 `MapperStrategyA` 的 16 字节默认体（不含 latch 字节）**
   ⇒ Rust 侧必须**逐字复刻 16 字节**。⚠️ 原因**不是**"存档布局"（状态体不进存档，见 A.7 第 3 条），
   而是 **G5 金标零改动**：`mapper38.bin` / `mapper93.bin` 已存在，改体会让 175 案门禁红。
2. **B 类 13 板**：迁移形态与 A 类**不同** ——
   ① **不得新增 `MapperEntry` 注册**（注册会让 `mapper_load_test` 的 A1-S1/S2 变红，且改变运行期路径）；
   ② Rust 侧只能提供 `info->Power` thunk（无 Cart ⇒ 无 `on_power` 转发）；
   ③ 指纹口径必须钉住"**状态体为空**"这一现状（今天就没有 mapper 状态体）；
   ④ 它们**没有金标、不在 175 案** ⇒ 状态体维度无既有锚，只能靠新指纹自证。
3. **C 类 2 板（UNIF-only）**：走 UNIF 装载路径 ⇒ 命中 datalatch 计划 **R22**（UNIF 建 mapper-0 cart 并把
   `Power` 换成 forwarder ⇒ 板自己的 Power 从不运行）与 **R16**（UNIF 无 parity 锚）
   ⇒ **本计划内不可迁、不可验**。

**新增待裁决（业主）** —— ⚠️ **本表是 P0 当时的记录；r4 已裁决并【修正】了其中一条**：

| 编号 | 问题 | P0 当时的建议 | **r4 终态裁决** |
|---|---|---|---|
| **Q4** | C 类两板（`A65AS` / `11160`）：剔除？先修 UNIF 再迁？ | 剔除 | ✅ **暂不迁**，等**前置 B**（UNIF 专项）完成后重新捕获再迁 |
| **Q5** | B 类 13 板状态体口径：空体+不注册 / 注册+统一体？ | 保持现状（空体 + 不注册） | 🔄 **修正为：注册 + 统一 17 字节体**（**仅 B 类**——它们无金标）。理由：整族清零要求**单一拓扑**（§2.8 第 6 条），且**状态体不进存档**（唯一消费者是 175 案 harness）⇒ 补体零用户可见影响，反而让这 13 板首次进入 byte-diff 覆盖。**A 类 11 板不受此裁决影响：必须逐字复刻既有金标（38/93 为 16 字节）** |

> ⚠️ **A.5 第 2 条的 ①②③ 已被 r4 推翻**：r4 的终态是 **26 板全部注册**（单一拓扑），
> "不得新增注册 / 只能给 `info->Power` thunk / 钉住空体"是**P0 当时按"半迁"设想给出的过渡建议**，
> 在"整族清零 + 不留 legacy 岛"的原则下不再适用。注册带来的两处语义变化见 §2.8 第 4 条
> （Close 改为下次 init 释放 WRAM · A1 名单同步），已分别登记为 R8 / R9。

### A.6 P0 的边界

- **未改任何源码 / 金标 / 版本号**；本附录是唯一入仓产物。
- 分析脚本（`Research_only/p0_inventory.py` 等）在 **gitignored** 目录，不入仓。
- 门禁基线为**现成二进制**的读数，未触发重建。

### A.7 P0 收口结论（r4）

1. **清单已完整**：26 处调用逐行入档（A.1），op 需求表（A.2）、框架基线（A.3）、门禁基线（A.4）齐备。
2. **P0 推翻的假设**：r1/r2 隐含"26 处是同一种迁移形态"——实测分三类（A 11 / B 13 / C 2），
   且 B 类的"未注册"是 v2.0.5 A1-a 的**设计**（75 号名单 + `mapper_load_test` 钉死），不是缺陷。
3. **P0 引出的两条硬事实**（r4 已据此改计划）：
   - **状态体不进存档**（全仓唯一消费者是 175 案 harness）⇒ B 类补 17 字节体**零用户可见影响**（Q5 裁决依据）。
   - **A1-S2 只断言"`iNESCart.Power` 是不是 forwarder"**（`mapper_load_test.cpp:386-437`）⇒ 注册与名单必须同步，否则门禁语义漂移（R9）。
4. **P0 期间发现、r4 已吸收的框架事实**（§2.8）：
   `MapperStrategyA` 构造时**显式排除 forwarder**（`mapper_strategy_a.h:56-66`）⇒ 单一拓扑**无递归风险**；
   mapper 0 的 ABI 缺 `begin` / `resync`（补空/幂等即可折进统一 ABI）；`MAX_PLAN_OPS = 16` 对 26 板充裕（实测单 plan 最大 8 op）。
5. **P0 的边界**：未改任何源码 / 金标 / 版本号；分析脚本在 `Research_only/`（gitignored）；
   门禁基线为**现成二进制**读数（`ctest -LE perf` 58/58 · mapper0 指纹 64/0 · latch 指纹 236/0 ·
   `mapper_load_test` 10/10 · CI 同款两条 cargo 全 0 failed）。
6. **P0 出口达成**：`git diff` 只含 `docs/plans/`。

---

## 十一、判据表 · 下一家族是否值得迁（P4 交付物，只写判据不动手）

**总口径**：值得迁 = **迁完之后能整块删除一套 C++ 机制**，且**映射决策能被独立锚钉住**。
只是把代码从 C++ 挪到 Rust、C++ 侧什么都删不掉 ⇒ 收益为零，不做。

| 家族 | 迁的前提 | 今天的本仓状态 | 判据 |
|---|---|---|---|
| **addrlatch**（24 处调用） | ① **16 位** latch（现 ABI 是 8 位）② **自定义读处理器** op（`defread`，空时回落 `CartBROB`；现表只有 `INSTALL_READ(aux=0 → CartBR)` 一种）③ **Reset 相位**（`info->Reset = LatchReset`）④ `dipswitch` 静态量 | 四条**一条都不具备** | 四条全部具备才开工；缺任一条都是**新 ABI 维度**，不是"再迁一族"（§1.3 实测） |
| **MMC3 / MMC5** | ① 定时通道（A12 边沿 / 扫描线 IRQ）② 事件相位（IRQ 调度）③ 扩展音频 | Rust **不读总线、不持函数指针、不调度 IRQ**（§三 不变式） | 必须先把"定时 / 事件"定义成新的 plan 语义；按现有 `Plan` 硬塞必返工（§八 登记项 3） |
| **一次性板**（无共享机制） | 无 | 每块板自成一摊 | 迁完删不掉任何共享代码 ⇒ **不迁** |
| **边际成本闸门**（R7 量化） | — | latch 四板均值 = 每板指纹用例 + 变异腿 | 新家族**单板边际成本不得高于**已迁家族均值，否则停并把结论写成"仅高耦合家族值得迁" |
| **证据闸门**（本轮新增） | — | 本轮的教训：指纹只证明"没变"，不证明"迁对了" | 每个新家族必须有**至少一条与实现无关的独立锚**：legacy 指纹（迁移前捕获）**或** op 级期望表（手抄自 legacy 源码）。**只有自捕获指纹 = 不合格** |

**配套读数更正**：P3 ① 删掉四个 per-board 模块（`axrom.rs` / `cnrom.rs` / `cprom.rs` / `uxrom.rs`）
连同它们自带的单测 ⇒ mapper crate 的门禁基数 **117 → 102**；本计划又加两条 op 级锁 ⇒ **104/0**。
`AGENTS.md` 的 mapper crate 基线已同步为 104，别再照 117 核对。
