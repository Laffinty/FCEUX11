# FCEUX11 — mapper Rust 移植：框架化与 datalatch 族收口 · 构建计划

> **STATUS: 在途（2026-12-12 立项，r1 → r2）** —— 业主已裁决 §2.7 的三项（r2：Q1 = datalatch 剩余
> 26 处一次迁完 · Q2 = mapper 29 保留 legacy 不扩 op 表 · Q3 = 失败语义全局统一含修 R23）。
> 本计划**尚未写任何实现代码**。
> **坐标口径**：`main` @ `4281c68`（v2.1.1 发布后）读码，2026-12-12 实测。
> **前置成果**：mapper 0（NROM）随 **v2.1.0** 发布、datalatch 族四板（2/3/7/13）随 **v2.1.1** 发布；
> 两次迁移的范式（零依赖叶子 crate + 冻结指纹 + 变异腿 + 唯一 C ABI 调用点）见
> `docs/history/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md` 与
> `docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md`（均已归档、内容冻结）。
> **本计划的定位**：不再按"数量"扩面，而是**先把两次成功的经验沉淀成一套框架**，
> 再用它一次性收掉**收益最高的那一个家族**（datalatch 剩余 26 处调用）。

---

## 〇、定位与范围

| 编号 | 目标 | 现状 |
|---|---|---|
| **G1** | **框架收敛**：单一计划执行器 · 统一 C ABI · op/handler 常量进生成头 · board profile 扩展 · 共享指纹夹具库 | 两套执行器、两套 ABI、常量到不了 C++、夹具各写一份 |
| **G2** | **失败语义与覆盖洞**：Rust 路径的 init 失败必须让装载失败（并修掉"失败标志只由 `NROM_Init` 清零"的连锁毒化）· `$6000` 写窗口 op 补断言 | 失败标志只写不读 / 只由一处清零；该 op 零覆盖 |
| **G3** | **试点规模 = datalatch 族收口**：把 `src/boards/datalatch.cpp` 剩余 **26 处 `Latch_Init` 调用**迁到 Rust —— **除 mapper 29 外全部迁走**（Q2 裁决：mapper 29 需 `setchr8r`，保留 legacy）⇒ legacy 机制的用户数从 **26 降到 1**；**整套共享机制本阶段不删除**（留待 mapper 29 迁完） | 26 处调用 / 24 个 sync 函数仍在 C++ |
| **G4** | **不扩到别的家族**：addrlatch（需新 ABI 维度）· MMC3/MMC5（需定时/事件通道）· 一次性板（无耦合收益）**一律不动** | — |

**成功长什么样**：
① `src/` 下**只有一份** plan 执行器与**一套** board 参数化的 C ABI；② op/handler 常量在生成头里可见
（C++ 不再写字面量）；③ 两套既有冻结指纹（mapper 0 与 latch 四板）在收敛后**逐字不变**；
④ Rust init 失败会让装载失败，且有一条**可红**的锁；⑤ datalatch 族 26 处调用里 **25 处迁完**，
`grep -c "Latch_Init(" src/boards/datalatch.cpp` 从 **27 降到 2**（1 定义 + mapper 29 的 1 处调用），
其余文件零回归。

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

### 2.4 op 表：**只允许一处扩容，且单独裁决**

`setchr8r`（mapper 29）不在 13 个 kind 内。**业主裁决（r2）：本轮不加** —— mapper 29 **保留 legacy**，
登记在 §八；理由是 op 表冻结是**跨家族契约**，为一块板破例的收益低于风险。
（本轮**不扩** `plan.rs` 常量、生成头常量块、执行器与守卫断言。）

### 2.5 失败语义契约

**init 失败必须让装载失败**（与 mapper 0 的契约一致）。落地要点：
① 每个 Rust 板级 init **开头清标志**（修掉 R23 的连锁毒化）；② loader 侧继续查 `mapper_init_failed()`；
③ **必须配一条可红的锁**（否则是哑弹）——本轮把"失败路径"做成**可触发**（例如注入式：
`#[cfg(test)]` 或环境变量探针，参照 GBA 线的 `INJECT_FRAME_PANIC` 范式），并做双向变异验证。

### 2.6 共享指纹夹具库

把三处重复的**ROM 合成 / 探针 / 捕获模式**抽成 `tests/f11qa/boards/` 下的公共头（header-only），
各 golden test 只写"用例矩阵 + 期望"。**验收**：抽库后两份既有指纹**逐字不变**，
且新家族的夹具代码量显著下降（给出实测行数对比）。

### 2.7 业主裁决（r2 已定；原为"待裁决"点选式问卷）

| 编号 | 问题 | **裁决（2026-12-12）** |
|---|---|---|
| **Q1** | 试点规模：datalatch 剩余 26 处一次迁完 / 只做框架不迁板 / 先迁 3–5 板小试点 | ✅ **26 处一次迁完**。它是唯一"迁完即可删除整套共享机制"的家族，且 25/26 不需要扩 op 表；小试点拿不到"删除 legacy"这个收益 |
| **Q2** | mapper 29（需 `setchr8r`）：保留 legacy / 扩一个 op kind | ✅ **保留 legacy**（不扩 op 表）+ 登记。op 表是跨家族契约，不为一块板破例 |
| **Q3** | 失败语义接线范围：只接 latch / 全局统一（含修 R23） | ✅ **全局统一（含修 R23）**。R23 的毒化面不限于本族，而"每个 init 开头清标志"是同一处改动 |

⇒ 三项裁决已写入 §2.4（op 表不扩）、§四 P3（26 处一次迁完、mapper 29 保留 legacy）、
§四 P2（失败语义全局统一）与 §八（mapper 29 登记项）。**本计划仍无未决项。**

---

## 三、目标架构

```
src/rust/crates/fceux11-mapper/        零依赖叶子 crate（不变）
  plan.rs            13 个冻结 op kind（本轮【零改动】，见 Q2）
  core/              【新增】板无关核心：spec / 状态体骨架 / 生命周期相位
  boards/
    nrom.rs          mapper 0
    latch/…          datalatch 族（现有四板 + 剩余 26 板的 profile 与 sync）
  ffi.rs             【收敛】唯一一套 C ABI（board 参数化）
src/mapper_rust_exec.{h,cpp}           【新增】唯一 plan 执行器 + 失败标志
src/mapper0_rust.{h,cpp}               只留 trampoline / 生命周期 / Cart
src/mapper_latch_rust.{h,cpp}          同上
tests/f11qa/boards/golden_common.h     【新增】ROM 合成 / 探针 / 捕获模式
```

**不变式**：Rust 不读总线、不回调 C++、不持函数指针；C++ 是唯一写 Bus 的地方；
"bank 号 → 页表指针"的掩码数学仍只有一份实现。

---

## 四、阶段编排

> ⚠️ **出口判据写法**（沿用 datalatch 计划的规矩）：先写"**允许的改动范围**"，再写"**必须为空的检查**"，
> 不写"零改动"这种绝对句。

### P0 · 清点与基线（不写业务）

1. **26 处调用的精确清单**：板号 / 名称 / Init / sync / 写窗口 / init / wram / busc / 状态体形状与长度 /
   是否已有 `golden_mapper` 金标 / Cart 子类是否自定义 `save_mapper_state()`。
2. **op 需求表**：逐板列出 sync 用到的引擎调用，标出落在 13 kind 内的与**不在**内的（预期仅 `setchr8r`）。
3. **框架重复面基线**：两套执行器 / 两套 ABI / 夹具体量 / 生成头常量缺失 —— 逐项留证。
4. **不动任何实现**；两份既有指纹与全部门禁保持绿（作为 P1 收敛的对照基线）。

**出口**：清单与需求表入档；`git diff` 只含 `docs/plans/`。

### P1 · 框架收敛（不迁新板）

**允许的改动范围**：`src/mapper_rust_exec.*`（新增）· `src/mapper0_rust.*` · `src/mapper_latch_rust.*` ·
`src/rust/crates/fceux11-mapper/src/{ffi.rs, core/*, boards/*}` · `src/rust/build.rs`（常量块）·
`tests/f11qa/boards/golden_common.h`（新增）与两个 golden test。

**必须为空的检查**：`src/boards/*.cpp` **零改动**；`plan.rs` 的 13 个 kind 编号与语义**零改动**；
`git diff --stat -- tests/fixtures/` **为空**。

**行为出口**：mapper 0 指纹与 latch 指纹 **236/0 逐字不变**；Rust 单测全绿；
`ctest -LE perf` 项数不减；生成头里能查到 op/handler 常量。

### P2 · 失败语义与覆盖洞（Q3 裁决：全局统一，含修 R23）

1. init 失败接线（§2.5）+ **可红锁** + 双向变异验证。**范围是全局**：latch 与 mapper 0 两套
   Rust 路径都要满足"失败即装载失败"，且**每个板级 init 开头清标志**（修 R23 的连锁毒化）。
2. `$6000` 写窗口 op 断言：**新增**一个写 `$6000` 的用例（**只增不改**：既有 15 用例不动，
   新用例单列 ⇒ 指纹文件增用例、既有字段差异数必须为 0）。
3. R23 修复后**回归验证**：一次失败装载后，下一次装载必须成功（锁）。

**出口**：失败路径的锁可红；`$6000` op 误删可红；两份指纹仍全绿。

### P3 · datalatch 族收口（试点规模，Q1 裁决：26 处一次迁完）

1. 26 处调用逐板迁移（**mapper 29 按 Q2 裁决保留 legacy** ⇒ 该文件里 `Latch_Init` 仍会有 1 处调用，
   出口判据相应改为"**除 mapper 29 外清零**"，见下）。
2. 每板指纹用例：至少覆盖 **power 后映射 / 一次 latch 写后映射 / 写窗口 / 镜像 / 状态体 / 存档**；
   维度按 §1.2 的分布裁剪（9 种写窗口、5 板 `init=~0`、3 板 `wram=1`、`M78Sync` 的 `submapper`）。
3. 变异腿：按**能力**而非按板设腿（写窗口 / init / wram / handler 安装 / 状态体 / 存档标签），
   每条必须能变红且还原后全绿。
4. **删除已无使用者的 legacy 部件**：25 块板迁走后，`UNROMSync`/`CNROMSync`/`ANROMSync`/`CPROMSync`
   之外的**已迁 sync 与对应 Cart 子类**可删。
   ⚠️ **`Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` 与全部共享静态量
   本阶段【不删】** —— mapper 29 仍要用（Q2）。整套机制的删除**留待 mapper 29 迁完**（需先裁决 op 表扩容）。

**必须为空的检查**：`grep -c "Latch_Init(" src/boards/datalatch.cpp` == **2**（1 定义 + mapper 29 的 1 处调用，
基线 27）；已迁 25 板的 sync 与 Cart 子类符号**清零**；`src/boards/addrlatch.cpp` **零改动**；
其余文件**零回归**。

**行为出口**：`mapper_byte_diff` **175 案全绿**（金标零改动）· 新指纹全绿 · `ctest -LE perf` 不回归。

### P4 · 判据与收口

1. 产出**"下一家族是否值得迁"的判据表**：addrlatch 的三个前提（16 位 latch / 读处理器 op / Reset 相位）、
   MMC3/MMC5 的前提（定时与事件通道）——**只写判据，不动手**。
2. 计划移入 `docs/history/plans/`（内容冻结）· `CHANGELOG.md` 记一段 · `AGENTS.md` 治理表加一行。
3. **版本号不动**；push / tag / 发版须业主另行明示。

---

## 五、门禁与验收总表

| 门禁 | 命令 | 通过标准 |
|---|---|---|
| NES 侧 | `ctest --test-dir build -LE perf --output-on-failure` | 全绿，**项数不减少** |
| Rust 侧 | CI 同款两条 `cargo test`（10 crate `--all-targets` + GBA 隔离） | **0 failed**（ignored 有既有基线，判据是"failed 不增"） |
| 两份冻结指纹 | `mapper0_golden_test` · `mapper_latch_golden_test` | 收敛前后**逐字不变**（P1/P2）；P3 只允许**新增**用例 |
| 状态体金标 | `mapper_byte_diff`（175 案） | 全绿，**金标零改动** |
| 生成头 | 直接查 `src/rust/fceux11_rust.h` | op / handler 常量可见（不许只看构建日志） |
| 变异腿 | 每条独立跑 | 能变红（退出码非 0）+ 还原后全绿 + 无 `MUTATION-` 残留 |
| 许可证头 | `python scripts/license_headers/check.py` | EXIT=0（新增源文件必须带头或登记白名单） |

---

## 六、反向守卫（与代码同提交）

| 编号 | 守卫 | 形式 |
|---|---|---|
| **G1** | 执行器唯一 | `grep -rln "apply_plan" src/*.cpp` 只命中 `src/mapper_rust_exec.cpp` |
| **G2** | C ABI 调用点唯一 | `grep -rln "fceux11_mapper_" src/` 的 **.cpp** 只命中执行器与两个 trampoline 文件 |
| **G3** | op kind 编号冻结 1..13 | Rust 单测（本轮不新增 kind，见 Q2） |
| **G4** | 常量进生成头 | 锁测试断言生成头含 op/handler 常量块（不许靠 C++ 字面量） |
| **G5** | 金标零改动 | `git diff --exit-code tests/fixtures/golden_mapper/ tests/fixtures/golden_savestate_hashes.json tests/tests.json` |
| **G6** | legacy latch 用户数收敛 | P3 后 `grep -c "Latch_Init(" src/boards/datalatch.cpp` == **2**（1 定义 + mapper 29 的 1 处调用；基线 27）—— **整套机制本阶段不删**（Q2） |
| **G7** | addrlatch 不受影响 | `git diff --stat -- src/boards/addrlatch.cpp` 为空 |
| **G8** | 失败语义 | 锁：一次失败装载后，下一次装载必须成功；失败时 loader 必须判失败 |

---

## 七、风险与 kill criterion

| 编号 | 风险 | 缓解 | 触发即停的判据 |
|---|---|---|---|
| **R1** | 框架收敛引入回归（两套执行器合成一套） | P1 出口要求两份指纹**逐字不变** | 出现任何无法用"机械且可证明等价"解释的漂移 ⇒ **停**，回到 P0 |
| **R2** | 26 板里藏着 `Latch_Init` 之外的行为（自定义 Power/Close、读静态量） | P0 逐板清点；P3 逐板指纹 | 某板的 parity 无法在不改 legacy 语义的前提下复现 ⇒ 该板**保留 legacy** 并登记，不硬迁 |
| **R3** | 状态体形状不一致（长度 / 字段序） | 复用既有 `golden_mapper` 金标 + 逐板断言长度 | 金标对不上且判不出等价解释 ⇒ 停 |
| **R4** | 误删仍有使用者的 legacy 部件 | mapper 29 保留 legacy（Q2）⇒ `Latch_Init` 与共享静态量**本阶段不删**；只删已无使用者的 sync / Cart 子类 | 任一非本族板行为变化 ⇒ 停 |
| **R5** | UNIF 侧仍然无锚 ⇒ "parity" 的适用范围被误读 | 每份文档与注释都写明**只覆盖 iNES 装载路径** | 有人据本门禁声称 UNIF 已验证 ⇒ 纠正并登记 |
| **R6** | op 表被偷偷扩容 | G3 守卫 + Q2 裁决 | 需要新 kind 才能继续 ⇒ **停并单独裁决** |
| **R7** | 成本失控（框架没省下钱） | P1 记录夹具/执行器/ABI 的行数变化；P3 记录单板边际成本 | 若 P3 的单板边际成本**不低于** latch 四板的均值（每板指纹用例 + 腿），且框架复用收益不可测 ⇒ **停**，把结论写成"仅高耦合家族值得迁"，不再扩面 |

**总 kill criterion**：若 P1 的收敛无法做到"两份指纹逐字不变"，**停止本计划**，
把差异登记为独立缺陷，回到 P0 重新评估范围。

---

## 八、登记项（本计划不做，但不许忘）

1. **mapper 29（`setchr8r`）**：**已裁决保留 legacy（r2，Q2）**；实施时须在板级注释写明原因。
   ⚠️ 连带后果：**legacy `Latch_Init` 与全部共享静态量在本计划内不会被删除**，整套机制的清理
   留待 mapper 29 迁完（那需要先裁决 op 表是否扩容）。
2. **addrlatch 家族**：需 16 位 latch + 自定义读处理器 op + Reset 相位 ⇒ 前提未具备，不排期。
3. **MMC3 / MMC5**：需定时/事件通道（Rust 不能读总线、不能调度 IRQ）⇒ **在迁之前必须先定模型**，
   否则会按现有 `Plan` 硬塞再返工。
4. **UNIF 装载器三条缺陷**（R21–R23）与 **UNIF 无 parity 锚**：另立专项。
5. **datalatch 计划已登记项**继续有效：R20（legacy 死代码复刻）· D1–D4（规范偏差不改）·
   §8.8（`$6000` 写窗口，本计划 P2 补）· §8.9（init 失败，本计划 P2 补）。

---

## 九、变更记录

| r | 日期 | 内容 |
|---|---|---|
| **r1** | 2026-12-12 | 立项。业主认可"框架未收敛前不继续扩面"的判断，要求**划定收益最高的移植尺度 + 框架化 + 铺路**。实测事实底座（§一）：两套执行器 / 两套 ABI（7 + 9 符号）/ 常量到不了生成头 / 夹具 13 KB vs 45 KB / 失败标志只写不读且只由 `NROM_Init` 清零 / `$6000` 写窗口零覆盖 / datalatch 剩余 26 处调用（24 个 sync、9 种写窗口、5 板 `init=~0`、3 板 `wram=1`、busc 全 0、仅 `M78Sync` 读 `submapper`、**唯一超 op 表的是 `M29Sync` 的 `setchr8r`**）/ addrlatch 24 处调用且多出 uint16 latch + `defread` + `dipswitch` + Reset。裁决建议：试点规模 = datalatch 族收口（迁完即可删除整套共享机制）、mapper 29 保留 legacy、失败语义全局统一。**未写任何实现代码。** |
| **r2** | 2026-12-12 | **业主裁决 §2.7 三项，全部按建议执行**：**Q1 = datalatch 剩余 26 处一次迁完** · **Q2 = mapper 29 保留 legacy（不扩 op 表）** · **Q3 = 失败语义全局统一（含修 R23）**。⚠️ **Q2 连带修订了本计划的出口判据**（这是 r1 写错的地方）：既然 mapper 29 保留 legacy，**"删除整套共享机制"在本计划内不再成立** ⇒ §〇 G3 / 成功标准、§四 P3 的删除步骤与"必须为空的检查"、§六 G6、§七 R4、§八 登记项**全部改为"legacy 用户数从 26 收敛到 1（`Latch_Init(` 27 → 2），整套机制本阶段不删、留待 mapper 29 迁完"**。§四 P2 标题同步为"全局统一，含修 R23"。**仍无实现代码。** |
