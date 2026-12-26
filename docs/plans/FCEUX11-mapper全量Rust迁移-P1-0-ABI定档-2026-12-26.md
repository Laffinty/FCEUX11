# FCEUX11 — mapper 全量 Rust 迁移 · P1-0 · ABI rev 6 定档（单独评审件）

> **状态：P1-0 完成（r1）· ABI rev 5 → 6 已定档 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r5，Q1–Q9 已裁决）
> 本文件是 Q3 要求的「**rev 6 单独提交、单独评审**」的**评审件**：被评审的对象是下面那张
> **rev 6 面表（符号表 + 签名 + 语义）**，评审通过后 P1-1 / P1-2 只能按表接线，**不得再改签名**。
> 基线：`main` @ `9f65730`（P0 提交）· 记录日期：2026-12-26
>
> **P1-0 允许改动**：Rust mapper crate · 生成头的 #define 清单 · 一个新门禁测试 · 两处旧版号断言。
> **P1-0 不做**：不迁板、不接线任何新入口、不改 `aux` / cells / plan 容量、不动版本号、不动 web。

---

## 〇、结论

1. **rev 6 是加性的**：新增 **7 个入口**（CPU tick + 6 个扩展音频）+ **2 个事件 kind**（全地址 PPU、第二扫描线 hook 槽），
   **没有任何布局变化** —— `aux` 仍 `u8`、handler id 仍止于 101、`MAX_CELLS` 仍 24、`MAX_PLAN_OPS` 仍 32。
   这正是 P0 容量需求表的结论落地：**`aux` 不扩宽**（单板需求上限 11，剩余空间 154）。
2. **签名在代码里被钉死**（不只是写在文档里）：C++ 侧用 `static_assert(std::is_same_v<decltype(&fn), …>)`
   编译期锁住 7 个签名 ⇒ **改签名 = 编不过**，而不是"行为变了才发现"。
3. **未接线的入口会硬报错**：rev 6 的入口在被接线前返回 `FCEUX11_MAPPER_ABI_REV6_NOT_WIRED`（**-1**），
   绝不返回"成功 / 无 IRQ" —— 后者会让第一块迁过来的 CPU-tick 板**静默失去 IRQ**，且任何一层都不报错。
4. **「声明了但没人调用」被变成断言**：C++ 侧还没有任何地方调用 rev 6 入口，这一点由**源码扫描**守住
   （扫描 `src/`，排除生成树）⇒ 纪律 10 的「门禁加了但不跑」在这条 ABI 上被闭合。
5. **既有四族零回归**：四族冻结指纹（mapper0 / latch / addrlatch / extmmc3）逐字不变，
   `mapper_byte_diff` 176 案零漂移，`ctest -LE perf` **72/72**（P0 基线 71 → 新增 1 项 rev-6 门禁）。

---

## 一、rev 6 的面（被评审的对象）

### 1.1 新增符号（7 个）

| # | 符号 | 签名 | 语义 | 接线批次 |
|---|---|---|---|---|
| 1 | `fceux11_mapper_tick` | `int32_t (MapperCtx*, uint32_t cycles)` | **每指令一次**的 CPU tick。Rust 拥有周期计数并**决定**何时拉高 IRQ 线；C++ 只执行断言（返回 `TICK_RESULT_IRQ_EXTERNAL = 1`）。**纯**：不分配、不回调、不碰总线、不产 Plan（守卫 G13） | P1-1 |
| 2 | `fceux11_mapper_audio_fill` | `int32_t (MapperCtx*, uint32_t count, int32_t* out)` | 扩展音频 **LQ** 混音。Rust 拥有芯片状态与合成，只**写** caller 提供的 `count` 个 `i32`（引擎 `Wave` 域，单声道） | P1-2 |
| 3 | `fceux11_mapper_audio_neo_fill` | 同上 | 扩展音频 **VRC7 式 LQ** 路径（`EXPSOUND::NeoFill`） | P1-2 |
| 4 | `fceux11_mapper_audio_hi_fill` | 同上 | 扩展音频 **HQ** 混音（`count` 个 `i32`，引擎 `WaveHi` 域） | P1-2 |
| 5 | `fceux11_mapper_audio_hi_sync` | `int32_t (MapperCtx*, int32_t ts)` | HQ 重采样对齐（`EXPSOUND::HiSync`） | P1-2 |
| 6 | `fceux11_mapper_audio_region_changed` | `int32_t (MapperCtx*)` | 区域 / 采样率变化（`EXPSOUND::RChange`） | P1-2 |
| 7 | `fceux11_mapper_audio_kill` | `int32_t (MapperCtx*)` | 清理（如 VRC7 的 `OPLL_free`，`EXPSOUND::Kill`） | P1-2 |

**音频面 1:1 镜像 `EXPSOUND` / `ExpansionAudio` 的六项**（`Fill` / `NeoFill` / `HiFill` / `HiSync` / `RChange` / `Kill`），
只给"有输出"的三项加了 `out` 指针 ⇒ 将来再加芯片不必再改 ABI。

### 1.2 新增事件 kind（2 个，走既有 `fceux11_mapper_event`，不新增函数）

| kind | 值 | 载荷 | 为什么需要 |
|---|---:|---|---|
| `EVENT_PPU_FULL` | **3** | `a = A`（**不截断**） | 既有 `EVENT_PPU_CHR_READ`(2) 的地址被截成 `A & 0x1FFF`（CHR 窗口）⇒ **nametable 域 0x2000–0x3FFF 对 Rust 板不可见**；6 块板（80 / 90 / 96 / coolgirl / dance2000 / mmc2and4）需要它。**新增 kind 而非改 kind 2 的含义** ⇒ 既有 MMC3 板读数逐字不变 |
| `EVENT_SCANLINE2` | **4** | `a = scanline`, `b = scanline_ref` | `GameHBIRQHook2` 是**另一个**每扫描线回调槽（只有 mapper 90 的 `SLWrap` 用），不能与 hblank 槽合并 |

### 1.3 明确不动的部分（P0 容量需求表的落地）

| 项 | rev 5 | rev 6 | 依据 |
|---|---:|---:|---|
| `aux`（handler id 载体） | `u8` ⇒ 硬上限 255 | **不变** | 单板 handler 需求上限 **11**（sachen）⇒ 101 + 11 = 112 ≤ 255 ⇒ **不扩宽** |
| handler id 空间 | 0..101 | **不变** | 剩下 ~563 次安装里没有一块板需要新 id |
| `MAX_CELLS` | 24 | **不变** | 单板 cell 需求上限 **23**（sachen 21 + 2 固定槽）⇒ 够用（但只剩 1 格余量，已登记） |
| `MAX_PLAN_OPS` | 32 | **不变** | 上电路径 op 需求上限 **6**（rt-01）⇒ 够用 |
| `PlanOp` / `MapperSpec` / `MapperInit` / `MapperCell` 布局 | — | **不变** | rev 6 不碰任何 `#[repr(C)]` 结构体 |

### 1.4 状态码约定（全部 rev 6 入口统一）

```
0        成功（tick：未请求 IRQ）
> 0      成功并带请求（tick：1 = 断言外部 IRQ 线）
< 0      硬错误（-1 = ABI_REV6_NOT_WIRED：入口已声明但尚未接线）
```

---

## 二、为什么这样定

1. **对着 Q2 裁决的落法**：C1 = 新增轻量 tick 入口（Q9 已接受不变式限定修订）· C2 = 新增采样入口对接
   `ExpansionAudio`，Rust 拥有芯片状态与合成、VRC7 例外走「状态迁 Rust、OPLL 合成留 C++」·
   C3 = 新增全地址 PPU 事件 + 第二 hook 槽。⇒ rev 6 面表是 Q2 的**代码化**。
2. **对着 Q3 裁决的落法**：「**一次性定档**」⇒ 签名在 P1-0 写死并被编译期锁住，
   P1-1 / P1-2 只填行为 ⇒ **不再出现 rev 7**。「`aux` 是否扩宽由 P0 需求表决定」⇒ **不扩宽**。
   「rev 6 单独提交、单独评审」⇒ 本文件 + 独立提交。
3. **对着 P0 锚盘点的落法**：C2 的音频板目前只有 `vrc6` 有音频金标 ⇒ rev 6 **只定形状**，
   音频锚的补齐属 P1-2 / P3 的工作（已登记在 P0 文档 §五.3）。
4. **对着不变式的落法**：tick 入口「只做纯计数与 IRQ 掩码，禁止分配 / 回调 / 总线访问 / 产 Plan」；
   音频入口「只写 caller 提供的 buffer，不得回调 C++」（G14）⇒ 两者的**形状**本身就把越界写进了类型。

---

## 三、守卫矩阵

| # | 守卫 | 位置 | 形态 | 杀什么 |
|---|---|---|---|---|
| G-R1 | **签名锁**（7 个 `static_assert`） | `tests/f11qa/boards/mapper_abi_v6_test.cpp` | **编译期** | 任何签名改动 ⇒ 编不过 |
| G-R2 | **常量锁**（rev 号 / 两个 kind / 三个状态码 / 容量三项） | 同上 | **编译期** | 版本号与 kind 漂移；容量被悄悄扩容 |
| G-R3 | **未接线哨兵**（7 个入口都返回 -1） | 同上 + Rust 侧 `the_rev6_entry_points_are_declared_but_not_wired` | 运行期 | 入口被悄悄改成"静默成功" |
| G-R4 | **buffer 不被写** | 同上 + Rust 侧 `the_rev6_audio_entry_points_do_not_touch_the_output_buffer` | 运行期 | 未接线的入口提前写 caller 的 buffer |
| G-R5 | **无 C++ 调用点**（扫描 `src/`，排除生成树） | 同上 | 源码扫描 | 未接线的入口被误接线（纪律 10 的"声明了但不跑"） |
| G-R6 | **手写 #define 清单 ↔ Rust 常量**交叉核对 | mapper crate 的 `the_mapper_constants_reach_the_generated_header`（既有守卫，已扩展到 rev 6 的 5 个新常量） | 生成头一致性 | `src/rust/build.rs` 里手写的清单与 Rust 常量不同步 |
| G-R7 | **四族零回归** | 既有冻结指纹 + `mapper_byte_diff` 176 案 | 回归 | rev 6 碰坏既有族的布局或行为 |
| G-R8 | **生成头原型文本锁**（rev 6 的 7 个 C 可见原型逐字比对） | mapper crate 的 `the_rev6_prototypes_reach_the_generated_header`（新增） | 文本一致性 | 签名改动在**增量构建**里逃过 C++ 静态断言（G-R1 只在 TU 重编时生效） |

> ⚠️ **G-R6 是本轮最容易被忽略的一处**：合并头 `src/rust/fceux11_rust.h` 里的 mapper `#define` 块
> **不是 cbindgen 生成的，而是 `src/rust/build.rs` 里手写的** ⇒ 只改 Rust 常量不会改生成头，
> 两边会静默不一致。本轮已在改 Rust 常量的**同一提交**里同步了手写清单，并用 G-R6 钉住。

---

## 四、变异体清单（mutation plan）

> 纪律：每条新断言至少一个变异体，**必须实跑**（注入 → 红 → 还原 → 绿）。
> 脚本：`build/mapper_audit/_mut_p1_0.py`（一次性产物，不入库；本表是入库存档）。

| # | 注入点 | 预期红点 | 覆盖的守卫 | 实跑 |
|---|---|---|---|---|
| **M-A1** | `fceux11_mapper_tick` 的 `cycles: u32` → `i32` | Rust `the_rev6_prototypes_reach_the_generated_header`（生成头里的原型文本对不上） | G-R8 / G-R1 | **RED-OK → GREEN-OK** |
| **M-A2** | `ABI_REV6_NOT_WIRED` −1 → 0 | Rust `the_rev6_status_values_are_frozen` + 生成头常量守卫 | G-R2 / G-R3 | **RED-OK → GREEN-OK** |
| **M-A3** | `EVENT_PPU_FULL` 3 → 5 | Rust `the_mapper_constants_reach_the_generated_header` | G-R6 | **RED-OK → GREEN-OK** |
| **M-A4** | tick 返回 `TICK_RESULT_NO_IRQ` 而非哨兵 | Rust `the_rev6_entry_points_are_declared_but_not_wired` | G-R3 | **RED-OK → GREEN-OK** |
| **M-A5** | `src/` 里出现一个 rev 6 入口的引用 | C++ 源码扫描断言 | G-R5 | **RED-OK → GREEN-OK** |
| **M-A6** | `build.rs` 手写清单的 `EVENT_SCANLINE2` 4 → 5 | Rust 生成头一致性守卫 | G-R6 | **RED-OK → GREEN-OK** |

> **实跑读数：6/6 变异体全部被杀且还原后全绿**（脚本 `build/mapper_audit/_mut_p1_0.py`，71.6 s）。
> ⚠️ **跑变异脚本的一条纪律（本轮真踩到）**：**中断一个正在跑的变异体脚本会把变异留在工作树里** ——
> 本轮曾手工停掉一个跑了一半的脚本，结果 `fceux11_mapper_tick` 的参数类型被留在 `i32`
> （后续所有变异体的 green 腿因此全红）。⇒ 脚本必须用 `atexit` / 信号处理**在被打断时也还原文件**，
> 并且**每次跑完必须核对工作树**（本轮的核对方式：`git diff` + 生成头里的原型文本）。
> ⚠️ **M-A1 的第一轮暴露了守卫本身的缺陷，已修**：C++ 侧的 `static_assert` 只在**该 TU 被重新编译**时才求值，
> 而生成头 `src/rust/fceux11_rust.h` **不被 ninja 跟踪**（仓内已知坑）⇒ 增量构建里改签名可以「编得过」，
> 静态断言根本没被求值。⇒ 追加 **G-R8**：**Rust 侧的生成头原型文本锁**
> （`the_rev6_prototypes_reach_the_generated_header`）——Rust 源码一改，crate 必重编，
> 于是锁必定看到最新原型。**两层锁**：Rust 文本锁（永远生效） + C++ 编译期锁（干净构建 / CI 生效）。

---

## 五、验证读数（实测）

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **72 / 72**（P0 基线 71 + 新增 `mapper_abi_v6_test`） |
| 许可证头 | **680 / 58** EXIT=0（`tests/` 不在扫描面内 ⇒ 新测试文件无需盖章） |
| `cargo test -p fceux11-mapper --lib` | **203 / 0**（P0 基线 197 + 6 条 rev 6 锁） |
| 四族冻结指纹 | mapper0 / latch / addrlatch / extmmc3 **全部逐字不变**（ctest 内） |
| `mapper_byte_diff` | 176 案 **零漂移**（`mapper_byte_diff_rust_smoke` 通过） |
| 变异体 | **6 / 6** 全部被杀且还原后全绿 |

### 连带的两处旧断言（合法的版本号连带）

rev 6 让两个既有门禁里的「版号 = 5」断言变红，**这是版本号变更的正常连带，不是行为回归**：

| 文件 | 原断言 | 现断言 |
|---|---|---|
| `tests/f11qa/boards/mapper_reset_phase_test.cpp:75` | `probe() == 5u` | `probe() == 6u` |
| `tests/f11qa/boards/mapper_p1_framework_test.cpp:165` | `ABI_REVISION == 5u` | `ABI_REVISION == 6u` |

> 这两条断言的**意义**是「版号仍是我以为的那个」，因此必须随版号同步；
> 而「布局没变」由 §1.3 的容量锁与四族指纹保证。

---

## 六、本轮未做 / 留给后续

| 项 | 留给谁 | 硬前置 |
|---|---|---|
| tick 入口**接线**（Rust 侧计数 + IRQ 掩码 + C++ 蹦床） | **P1-1** | 性能基线必须先接线（`x6502_exec_bench` 已有）；G13 纯净性守卫；≤ +2% 的判据在 P2 复核 |
| 音频入口**接线**（Rust 拥有芯片状态与合成；VRC7 走「状态迁 Rust、OPLL 留 C++」） | **P1-2** | 音频锚缺口（69 / mmc5 / n106 / vrc7 无金标）必须先补；补锚时须断言样本非静音（纪律 13） |
| 全地址 PPU 事件 + 第二 hook 槽的**接线** | **P1-3** | 既有 kind 2 的语义与 MMC3 读数必须逐字不变 |
| op 9 / op 10 实装（**显式推翻历史裁决**）+ op 22/23 + `CheatRam` 扩 cell | **P1-4** | 需业主确认「推翻历史裁决」的评审形式（本计划 §九 裁决项 3） |
| UNIF 板名表与 profile 下沉 | **P1-5** | — |
| 任何板的迁移 | **P3..Pn** | Q4：无锚板不得迁（141 个 legacy 板里 **64 个无锚**） |

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-26** | **P1-0 完成：ABI rev 5 → 6 定档。** ① Rust：`ABI_REVISION` 5→6 · 新增 **7 个 rev 6 入口**（tick + 6 个扩展音频，未接线返回硬错哨兵 -1）· 新增 **2 个事件 kind**（`EVENT_PPU_FULL`=3 / `EVENT_SCANLINE2`=4）· 5 条新锁测试；② 生成头：`src/rust/build.rs` 的**手写** `#define` 清单同步（rev 号 + 2 kind + 3 状态码）——这是 cbindgen 不覆盖、只有手写清单会漂移的地方；③ C++：新门禁 `mapper_abi_v6_test`（**7 条编译期签名锁 + 6 条常量锁 + 7 条哨兵断言 + buffer 未写断言 + 无调用点源码扫描 + 容量不扩容锁**）⇒ ctest **71 → 72**；④ 两处旧版号断言随 rev 6 同步（`mapper_reset_phase_test` / `mapper_p1_framework_test`）；⑤ **容量不扩容**：`aux` 不扩宽、handler id 仍止于 101、`MAX_CELLS` 24、`MAX_PLAN_OPS` 32（按 P0 需求表）；⑥ 变异体 **6/6** 实跑闭合（其中 M-A1 暴露了「C++ 静态断言在增量构建里不生效」的守卫缺陷 ⇒ 追加 **G-R8 Rust 侧原型文本锁**）；⑦ 验证：构建 EXIT=0 · `ctest -LE perf` **72/72** · license **680/58** · mapper crate **202/0** · 四族指纹逐字不变 · byte-diff 176 案零漂移。**未迁板、未接线、未改版本号、未 push / 未 tag。** |